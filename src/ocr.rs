//! Use the Windows OCR language pack on a worker thread. The input is always
//! the in-memory crop; this module has no disk or network access.
use crate::capture::Crop;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}

pub fn read(crop: &Crop) -> Option<String> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).ok()?;
    }
    let _runtime = Runtime;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
    let limit = OcrEngine::MaxImageDimension().ok()?;
    if crop.width.max(crop.height) > limit {
        return None;
    }
    let pixels = crop
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| ((77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8) as u8)
        .collect::<Vec<_>>();
    // Give small glyphs enough pixels for the Windows recognizer. Cap the
    // expanded bitmap so the OCR path stays lightweight on high-DPI displays.
    let scale = if crop.width.max(crop.height) <= 960.min(limit / 2) {
        2
    } else {
        1
    };
    let gray = if scale == 2 {
        let mut dst = Vec::with_capacity(pixels.len() * 4);
        for row in pixels.chunks_exact(crop.width as usize) {
            let start = dst.len();
            for &value in row {
                dst.extend([value, value]);
            }
            dst.extend_from_within(start..);
        }
        dst
    } else {
        pixels
    };
    let writer = DataWriter::new().ok()?;
    writer.WriteBytes(&gray).ok()?;
    let buffer = writer.DetachBuffer().ok()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Gray8,
        (crop.width * scale) as _,
        (crop.height * scale) as _,
    )
    .ok()?;
    let lines = engine
        .RecognizeAsync(&bitmap)
        .ok()?
        .join()
        .ok()?
        .Lines()
        .ok()?;
    let mut text = String::new();
    for line in lines {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&line.Text().ok()?.to_string_lossy());
    }
    (!text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires a Windows OCR language pack"]
    fn installed_recognizer_reads_synthetic_crop() {
        use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
        let crop = unsafe {
            let dc = GetDC(std::ptr::null_mut());
            let mut sample = crate::capture::Screen::fixture(dc);
            ReleaseDC(std::ptr::null_mut(), dc);
            sample.begin(142, 47);
            sample.release(478, 147);
            sample.crop().unwrap()
        };
        let result = read(&crop).expect("Windows OCR did not return text");
        println!("Synthetic fixture: {result}");
        assert!(result.contains("32"));
    }
}
