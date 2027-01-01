//! Use the Windows OCR language pack on a worker thread. The input is always
//! the in-memory crop; this module has no disk or network access.
mod equals;
mod table;
use crate::{
    capture::Crop,
    paint::{r, R},
};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::{OcrEngine, OcrLine},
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
    let (gray, w, h) = grayscale(crop, limit);
    let writer = DataWriter::new().ok()?;
    writer.WriteBytes(&gray).ok()?;
    let buffer = writer.DetachBuffer().ok()?;
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Gray8, w as _, h as _)
            .ok()?;
    let lines = engine
        .RecognizeAsync(&bitmap)
        .ok()?
        .join()
        .ok()?
        .Lines()
        .ok()?;
    let mut source = Vec::new();
    let mut cells = Some(Vec::new());
    for line in lines {
        let mut text = line.Text().ok()?.to_string_lossy();
        if let Some(items) = &mut cells {
            if let Some(mut words) = word_boxes(&line) {
                equals::recover(&gray, w, &mut text, &mut words);
                table::split_line(items, source.len(), &text, words);
            } else {
                // Partial coordinates must never cause a line to disappear.
                cells = None;
            }
        }
        source.push(text);
    }
    if let Some(cells) = cells {
        table::arrange(&mut source, cells);
    }
    let text = source.join("\n");
    (!text.trim().is_empty()).then_some(text)
}

fn grayscale(crop: &Crop, limit: u32) -> (Vec<u8>, u32, u32) {
    let pixels = crop
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| ((77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8) as u8)
        .collect::<Vec<_>>();
    // At 1.5× the recognizer retained both small headers and larger equation
    // terms. Keep the expanded bitmap within the previous 1920 px limit.
    if crop.width.max(crop.height) > 1280.min(limit * 2 / 3) {
        return (pixels, crop.width, crop.height);
    }
    let w = crop.width * 3 / 2;
    let h = crop.height * 3 / 2;
    let mut dst = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let start = (y * 2 / 3 * crop.width) as usize;
        let row = &pixels[start..start + crop.width as usize];
        dst.extend((0..w).map(|x| row[(x * 2 / 3) as usize]));
    }
    (dst, w, h)
}

fn word_boxes(line: &OcrLine) -> Option<Vec<(R, String)>> {
    let mut words = Vec::new();
    for word in line.Words().ok()? {
        let b = word.BoundingRect().ok()?;
        let area = r(b.X as _, b.Y as _, b.Width as _, b.Height as _);
        words.push((area, word.Text().ok()?.to_string_lossy()));
    }
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grayscale_keeps_odd_edges_and_respects_the_engine_limit() {
        let crop = Crop {
            width: 3,
            height: 3,
            rgb: (1..=9).flat_map(|v| [v; 3]).collect(),
        };
        let (gray, w, h) = grayscale(&crop, 1920);
        assert_eq!((w, h), (4, 4));
        assert_eq!(gray, [1, 1, 2, 3, 1, 1, 2, 3, 4, 4, 5, 6, 7, 7, 8, 9]);
        assert_eq!(grayscale(&crop, 3), ((1..=9).collect(), 3, 3));
    }

    #[test]
    #[ignore = "Requires a Windows OCR language pack"]
    fn installed_recognizer_reads_table() {
        let text = read(&crate::capture::table_fixture()).expect("Missing OCR result");
        println!("Synthetic table: {text:?}");
        assert!(text.contains("Adet 2025\tAdet 2026"));
        assert!(text
            .contains("Mart\t28\t26\t4\t12,50\nNisan\t26\t28\t6\t12,50\nMayıs\t38\t24\t3\t15,25"));
        assert!(text.contains("Net gelir ="));
    }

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
        println!("Synthetic fixture: {result:?}");
        assert!(result.to_lowercase().contains("5x + 7 = 32"));
    }
}
