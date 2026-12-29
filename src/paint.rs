//! Native painting shared by the panel and the capture toolbar. Rectangles are
//! physical pixels after layout so hit testing and captured pixels agree.
use std::{cell::RefCell, io::Cursor, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::RECT,
        Graphics::{Gdi::*, GdiPlus as gp},
    },
};

pub const BG: u32 = 0x0e1015;
pub const INPUT: u32 = 0x101319;
pub const GROUP: u32 = 0x181b22;
pub const RAISED: u32 = 0x242932;
pub const HOVER: u32 = 0x303744;
pub const LINE: u32 = 0x2a303a;
pub const OUTLINE: u32 = 0x3c4554;
pub const INK: u32 = 0xffffff;
pub const PROSE: u32 = 0xe0e5ed;
pub const SUB: u32 = 0xb3bdcb;
pub const MUTED: u32 = 0x98a5ba;
pub const SCROLL_THUMB: u32 = 0x70809b;
pub const BLUE: u32 = 0x8abbff;
pub const PRIMARY: u32 = 0x2263db;
pub const PRIMARY_HOVER: u32 = 0x286ce2;
pub const PRIMARY_DOWN: u32 = 0x164eb3;
pub const ACTIVE: u32 = 0x1c3458;
pub const ACTIVE_EDGE: u32 = 0x335583;
pub const SUCCESS: u32 = 0x7ce2b2;
pub const WARNING: u32 = 0xffc486;
pub const SELECT_EDGE: u32 = 0x3396ff;
pub const SELECT_TINT: u32 = 0x63baff;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn bgr(color: u32) -> u32 {
    color.swap_bytes() >> 8
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const fn r(x: i32, y: i32, w: i32, h: i32) -> R {
    R { x, y, w, h }
}
pub fn px(n: i32, dpi: u32) -> i32 {
    (n as f32 * dpi as f32 / 96.).round() as i32
}

impl R {
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn rect(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(self, d: i32) -> Self {
        r(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }
    pub fn centered(self, w: i32, h: i32) -> Self {
        r(self.x + (self.w - w) / 2, self.y + (self.h - h) / 2, w, h)
    }
    pub fn shift(self, dx: i32, dy: i32) -> Self {
        r(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn scale(self, dpi: u32) -> Self {
        let (x, y) = (px(self.x, dpi), px(self.y, dpi));
        r(x, y, px(self.right(), dpi) - x, px(self.bottom(), dpi) - y)
    }
    pub fn inside(self, bounds: Self) -> Self {
        r(
            self.x
                .clamp(bounds.x, (bounds.right() - self.w).max(bounds.x)),
            self.y
                .clamp(bounds.y, (bounds.bottom() - self.h).max(bounds.y)),
            self.w,
            self.h,
        )
    }
}

pub struct Buffer {
    pub dc: HDC,
    pub bitmap: HBITMAP,
    old: HGDIOBJ,
    pub width: i32,
    pub height: i32,
}
impl Buffer {
    pub unsafe fn new(source: HDC, width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(source);
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(source, width, height);
        let old = SelectObject(dc, bitmap);
        if bitmap.is_null() || old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            old,
            width,
            height,
        })
    }

    pub unsafe fn rgb(&self) -> Option<Vec<u8>> {
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let count = self.width as usize * self.height as usize;
        let mut bytes = vec![0u8; count * 4];
        SelectObject(self.dc, self.old);
        let lines = GetDIBits(
            self.dc,
            self.bitmap,
            0,
            self.height as u32,
            bytes.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(self.dc, self.bitmap);
        if lines != self.height {
            return None;
        }
        for i in 0..count {
            let (b, g, r) = (bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2]);
            bytes[i * 3..i * 3 + 3].copy_from_slice(&[r, g, b]);
        }
        bytes.truncate(count * 3);
        Some(bytes)
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub struct Font(pub HFONT);
impl Font {
    pub fn prose(dpi: u32) -> Self {
        Self::regular(17, dpi)
    }
    pub fn regular(size: i32, dpi: u32) -> Self {
        Self::create(size, w!("Segoe UI"), 400, dpi)
    }
    pub fn new(size: i32, bold: bool, dpi: u32) -> Self {
        let (face, weight) = if bold {
            (w!("Segoe UI"), 700)
        } else {
            (w!("Segoe UI Semibold"), 600)
        };
        Self::create(size, face, weight, dpi)
    }
    fn create(size: i32, face: *const u16, weight: i32, dpi: u32) -> Self {
        unsafe {
            Self(CreateFontW(
                -px(size, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                face,
            ))
        }
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

#[derive(Clone, Copy)]
pub enum Brand {
    Symbol,
    Logo,
}

#[derive(Clone, Copy)]
pub enum Icon {
    Close,
    Settings,
    Copy,
    Retry,
    Capture,
    Solve,
    Explain,
    Brief,
    Read,
    Key,
    Arrow,
    Send,
    Pencil,
    Chevron,
    Check,
    Stop,
    Back,
    Keyboard,
    Globe,
    Layers,
    Info,
    Alert,
    Cloud,
    Shield,
    Length,
}

pub struct Canvas {
    pub dc: HDC,
    pub dpi: u32,
}
impl Canvas {
    pub fn p(&self, n: i32) -> i32 {
        px(n, self.dpi)
    }
    pub fn fill(&self, rect: R, color: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            FillRect(self.dc, &rect.rect(), GetStockObject(DC_BRUSH) as _);
        }
    }
    pub fn frame(&self, rect: R, color: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            FrameRect(self.dc, &rect.rect(), GetStockObject(DC_BRUSH) as _);
        }
    }
    pub fn tint(&self, rect: R, color: u32, alpha: u8) {
        unsafe {
            let g = Graphic::new(self.dc);
            // The selection is aligned to whole pixels. Antialiasing here
            // would blend the tint into the first row outside its bounds.
            gp::GdipSetSmoothingMode(g.0, gp::SmoothingModeNone);
            let mut brush = null_mut();
            gp::GdipCreateSolidFill((u32::from(alpha) << 24) | color, &mut brush);
            gp::GdipFillRectangleI(g.0, brush.cast(), rect.x, rect.y, rect.w, rect.h);
            gp::GdipDeleteBrush(brush.cast());
        }
    }
    pub fn text_width(&self, text: &str, size: i32) -> i32 {
        self.measure(text, Font::new(size, true, self.dpi))
    }
    pub fn label_width(&self, text: &str, size: i32) -> i32 {
        self.measure(text, Font::new(size, false, self.dpi))
    }
    pub fn note_width(&self, text: &str, size: i32) -> i32 {
        self.measure(text, Font::regular(size, self.dpi))
    }
    fn measure(&self, text: &str, font: Font) -> i32 {
        if text.is_empty() {
            return 0;
        }
        unsafe {
            let old = SelectObject(self.dc, font.0);
            let label = wide(text);
            let mut extent = windows_sys::Win32::Foundation::SIZE::default();
            GetTextExtentPoint32W(
                self.dc,
                label.as_ptr(),
                (label.len() - 1) as i32,
                &mut extent,
            );
            SelectObject(self.dc, old);
            extent.cx
        }
    }
    pub fn note(&self, rect: R, text: &str, size: i32, color: u32, align: u32) {
        self.draw_text(
            rect.shift(0, -self.p(1)),
            text,
            Font::regular(size, self.dpi),
            color,
            align,
        );
    }
    pub fn text(&self, rect: R, text: &str, size: i32, bold: bool, color: u32, align: u32) {
        if text.is_empty() {
            return;
        }
        // Segoe UI's line box places single-line labels slightly below the
        // optical center of the adjacent symbols. Leave wrapped text alone.
        let rect = if align & DT_WORDBREAK == 0 {
            rect.shift(0, -self.p(1))
        } else {
            rect
        };
        self.draw_text(rect, text, Font::new(size, bold, self.dpi), color, align);
    }
    // Place the symbol and its measured label as a single group. Round only
    // after scaling so all buttons share the same center at fractional DPI.
    pub fn action(&self, bounds: R, icon: Icon, label: &str, color: u32) {
        let compact = bounds.h <= self.p(34);
        let size = self.p(if compact { 17 } else { 18 });
        let gap = self.p(if compact { 6 } else { 8 });
        let font = 14;
        let width = self.label_width(label, font);
        let group = bounds.centered(size + gap + width, bounds.h);
        let symbol = r(group.x, group.y, size, group.h);
        self.icon(symbol.centered(size, size), icon, color);
        let text = r(symbol.right() + gap, group.y, width + 1, group.h);
        self.text(text, label, font, false, color, DT_LEFT);
        #[cfg(test)]
        {
            assert!(
                group.x >= bounds.x + self.p(4),
                "Insufficient space for {label}"
            );
            assert!((group.x - bounds.x - (bounds.right() - group.right())).abs() <= 1);
        }
    }
    pub fn draw_text(&self, rect: R, text: &str, font: Font, color: u32, align: u32) {
        unsafe {
            let old = SelectObject(self.dc, font.0);
            SetBkMode(self.dc, TRANSPARENT as _);
            SetTextColor(self.dc, bgr(color));
            let text = wide(text);
            let format = if align & DT_WORDBREAK != 0 {
                DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL
            } else {
                DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align
            };
            DrawTextW(self.dc, text.as_ptr(), -1, &mut rect.rect(), format);
            SelectObject(self.dc, old);
        }
    }
    pub fn round(&self, rect: R, radius: i32, color: u32, border: Option<u32>) {
        let fill = 0xff000000 | color;
        self.round_path(rect, radius, Some((fill, fill)), border);
    }
    pub fn surface(&self, rect: R, radius: i32, top: u32, bottom: u32, edge: u32) {
        self.round_path(
            rect,
            radius,
            Some((0xff000000 | top, 0xff000000 | bottom)),
            Some(edge),
        );
    }
    pub fn keycap(&self, rect: R, label: &str, active: bool) {
        let (top, bottom, edge, ink) = if active {
            (0x326fde, 0x225cc2, 0x6397f2, INK)
        } else {
            (0x292f3a, 0x20252e, OUTLINE, PROSE)
        };
        self.surface(rect, 5, top, bottom, edge);
        self.text(rect, label, 12, false, ink, DT_CENTER);
    }
    pub fn button_face(&self, a: R, radius: i32, primary: bool, hot: bool, down: bool) {
        if down {
            self.round(
                a,
                radius,
                if primary { PRIMARY_DOWN } else { GROUP },
                Some(OUTLINE),
            );
        } else {
            let (top, bottom, edge) = match (primary, hot) {
                (true, true) => (PRIMARY_HOVER, PRIMARY, 0x5897ff),
                (true, false) => (0x296be1, 0x1d59c9, 0x417ded),
                (false, true) => (0x384151, HOVER, 0x535f70),
                (false, false) => (0x292e39, 0x20242d, OUTLINE),
            };
            self.surface(a, radius, top, bottom, edge);
        }
    }
    pub fn ring(&self, rect: R, radius: i32, color: u32) {
        self.round_path(rect, radius, None, Some(color));
    }
    // Only the two small floating menus need a shadow. Drawing into the
    // existing back buffer keeps the desktop and source crop unchanged.
    pub fn shadow(&self, rect: R, radius: i32) {
        for (spread, alpha) in [(6, 5), (4, 8), (3, 12), (2, 16), (1, 24), (0, 34)] {
            self.round_path(
                rect.shift(0, self.p(3)).inset(-self.p(spread)),
                radius + spread,
                Some((alpha << 24, alpha << 24)),
                None,
            );
        }
    }
    fn round_path(&self, rect: R, radius: i32, fill: Option<(u32, u32)>, border: Option<u32>) {
        unsafe {
            let g = Graphic::new(self.dc);
            let mut path = null_mut();
            gp::GdipCreatePath(gp::FillModeWinding, &mut path);
            let d = (2 * self.p(radius)).min(rect.w - 1).min(rect.h - 1) as f32;
            let (x, y) = (rect.x as f32, rect.y as f32);
            let (right, bottom) = (
                (rect.right() - 1) as f32 - d,
                (rect.bottom() - 1) as f32 - d,
            );
            for (cx, cy, start) in [
                (x, y, 180.),
                (right, y, 270.),
                (right, bottom, 0.),
                (x, bottom, 90.),
            ] {
                gp::GdipAddPathArc(path, cx, cy, d, d, start, 90.);
            }
            gp::GdipClosePathFigure(path);
            if let Some((top, bottom)) = fill {
                let mut gradient = null_mut();
                let brush = if top != bottom
                    && gp::GdipCreateLineBrush(
                        &gp::PointF { X: x, Y: y },
                        &gp::PointF {
                            X: x,
                            Y: y + rect.h as f32,
                        },
                        top,
                        bottom,
                        gp::WrapModeTileFlipY,
                        &mut gradient,
                    ) == gp::Ok
                {
                    gradient.cast()
                } else {
                    let mut solid = null_mut();
                    gp::GdipCreateSolidFill(top, &mut solid);
                    solid.cast()
                };
                gp::GdipFillPath(g.0, brush, path);
                gp::GdipDeleteBrush(brush);
            }
            if let Some(col) = border {
                let pen = g.pen(col, 1.);
                gp::GdipDrawPath(g.0, pen, path);
                gp::GdipDeletePen(pen);
            }
            gp::GdipDeletePath(path);
        }
    }

    // Both placements sit on BG. Keep only their small, screen-sized bitmaps
    // on the UI thread, so streaming an answer never resamples the artwork.
    pub fn brand(&self, rect: R, brand: Brand) {
        thread_local! {
            static LOGO: RefCell<Option<Buffer>> = const { RefCell::new(None) };
            static SYMBOL: RefCell<Option<Buffer>> = const { RefCell::new(None) };
        }
        let cache = match brand {
            Brand::Logo => &LOGO,
            Brand::Symbol => &SYMBOL,
        };
        cache.with_borrow_mut(|slot| {
            if slot
                .as_ref()
                .is_none_or(|b| (b.width, b.height) != (rect.w, rect.h))
            {
                *slot = self.render_brand(rect.w, rect.h, brand);
            }
            if let Some(b) = slot {
                unsafe {
                    BitBlt(self.dc, rect.x, rect.y, rect.w, rect.h, b.dc, 0, 0, SRCCOPY);
                }
            }
        });
    }

    fn render_brand(&self, w: i32, h: i32, brand: Brand) -> Option<Buffer> {
        let data = include_bytes!("../assets/ssai-logo.png");
        let mut reader = png::Decoder::new(Cursor::new(data)).read_info().ok()?;
        let mut bytes = vec![0; reader.output_buffer_size()?];
        let image = reader.next_frame(&mut bytes).ok()?;
        if image.color_type != png::ColorType::Rgba || image.bit_depth != png::BitDepth::Eight {
            return None;
        }
        for pixel in bytes.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2); // GDI+ stores ARGB in little-endian order.
        }
        let (width, height) = (image.width as i32, image.height as i32);
        let source_width = match brand {
            Brand::Symbol => height, // The first square contains only the symbol.
            Brand::Logo => width,
        };
        unsafe {
            let buffer = Buffer::new(self.dc, w, h)?;
            Canvas {
                dc: buffer.dc,
                dpi: self.dpi,
            }
            .fill(r(0, 0, w, h), BG);
            let g = Graphic::new(buffer.dc);
            let mut bitmap = null_mut();
            const ARGB32: i32 = 0x26200a; // GDI+ PixelFormat32bppARGB
            if gp::GdipCreateBitmapFromScan0(
                width,
                height,
                width * 4,
                ARGB32,
                bytes.as_ptr(),
                &mut bitmap,
            ) != gp::Ok
            {
                return None;
            }
            gp::GdipSetPixelOffsetMode(g.0, gp::PixelOffsetModeHalf);
            gp::GdipSetInterpolationMode(g.0, gp::InterpolationModeHighQualityBicubic);
            let status = gp::GdipDrawImageRectRectI(
                g.0,
                bitmap.cast(),
                0,
                0,
                w,
                h,
                0,
                0,
                source_width,
                height,
                gp::UnitPixel,
                null_mut(),
                0,
                null_mut(),
            );
            gp::GdipDisposeImage(bitmap.cast());
            drop(g);
            (status == gp::Ok).then_some(buffer)
        }
    }

    pub fn activity(&self, rect: R, angle: i32) {
        unsafe {
            let g = Graphic::new(self.dc);
            let a = rect.inset(self.p(3));
            for (color, sweep) in [(ACTIVE_EDGE, 360.), (BLUE, 108.)] {
                let pen = g.pen(color, self.p(2) as f32);
                gp::GdipDrawArc(
                    g.0,
                    pen,
                    a.x as _,
                    a.y as _,
                    (a.w - 1) as _,
                    (a.h - 1) as _,
                    angle as f32,
                    sweep,
                );
                gp::GdipDeletePen(pen);
            }
        }
    }
    pub fn icon(&self, rect: R, icon: Icon, color: u32) {
        use Icon::*;
        let s = rect.w.min(rect.h) as f32 / 24.;
        // GDI+ strokes are centered on pixel coordinates, unlike RECT edges.
        let x = rect.x as f32 + (rect.w as f32 - 1. - 24. * s) / 2.;
        let y = rect.y as f32 + (rect.h as f32 - 1. - 24. * s) / 2.;
        unsafe {
            let g = Graphic::new(self.dc);
            let width = match icon {
                Check => (s * 3.1).max(1.8),
                _ => (s * 2.).max(1.5),
            };
            let pen = g.pen(color, width);
            let points = |a: &[(i32, i32)]| {
                a.iter()
                    .map(|&(u, v)| gp::PointF {
                        X: x + u as f32 * s,
                        Y: y + v as f32 * s,
                    })
                    .collect::<Vec<_>>()
            };
            let line =
                |a: &[(i32, i32)]| gp::GdipDrawLines(g.0, pen, points(a).as_ptr(), a.len() as _);
            let circle = |u: f32, v: f32, w: f32, h: f32| {
                gp::GdipDrawEllipse(g.0, pen, x + u * s, y + v * s, w * s, h * s)
            };
            let fill = |a: &[(i32, i32)]| {
                let mut brush = null_mut();
                gp::GdipCreateSolidFill(0xff000000 | color, &mut brush);
                gp::GdipFillPolygon(
                    g.0,
                    brush.cast(),
                    points(a).as_ptr(),
                    a.len() as _,
                    gp::FillModeWinding,
                );
                gp::GdipDeleteBrush(brush.cast());
            };
            match icon {
                Length => {
                    for (v, end) in [(5, 21), (12, 17), (19, 12)] {
                        line(&[(3, v), (end, v)]);
                    }
                }
                Shield => {
                    line(&[
                        (12, 2),
                        (21, 6),
                        (20, 14),
                        (17, 19),
                        (12, 22),
                        (7, 19),
                        (4, 14),
                        (3, 6),
                        (12, 2),
                    ]);
                    line(&[(8, 12), (11, 15), (16, 9)]);
                }
                Cloud => {
                    let arc = points(&[
                        (7, 19),
                        (0, 19),
                        (0, 10),
                        (5, 9),
                        (7, 1),
                        (17, 2),
                        (18, 10),
                        (24, 10),
                        (24, 19),
                        (18, 19),
                    ]);
                    gp::GdipDrawBeziers(g.0, pen, arc.as_ptr(), arc.len() as _);
                    line(&[(7, 19), (18, 19)]);
                }
                Capture | Read => {
                    line(&[(3, 8), (3, 3), (8, 3)]);
                    line(&[(16, 3), (21, 3), (21, 8)]);
                    line(&[(3, 16), (3, 21), (8, 21)]);
                    line(&[(16, 21), (21, 21), (21, 16)]);
                    match icon {
                        Read => {
                            line(&[(8, 9), (16, 9)]);
                            line(&[(12, 9), (12, 16)]);
                            line(&[(10, 16), (14, 16)]);
                        }
                        _ => {
                            line(&[(9, 12), (15, 12)]);
                            line(&[(12, 9), (12, 15)]);
                        }
                    }
                }
                Close => {
                    line(&[(5, 5), (19, 19)]);
                    line(&[(19, 5), (5, 19)]);
                }
                Settings => {
                    for (a, b, y) in [(3, 7, 6), (13, 21, 6), (3, 13, 17), (19, 21, 17)] {
                        line(&[(a, y), (b, y)]);
                    }
                    circle(7., 3., 6., 6.);
                    circle(13., 14., 6., 6.);
                }
                Copy => {
                    line(&[(8, 8), (20, 8), (20, 21), (8, 21), (8, 8)]);
                    line(&[(4, 16), (3, 16), (3, 3), (15, 3), (15, 4)]);
                }
                Retry => {
                    gp::GdipDrawArc(
                        g.0,
                        pen,
                        x + 4. * s,
                        y + 4. * s,
                        16. * s,
                        16. * s,
                        25.,
                        300.,
                    );
                    line(&[(20, 3), (20, 9), (14, 9)]);
                }
                Solve => {
                    line(&[(2, 13), (6, 13), (9, 20), (14, 5), (22, 5)]);
                    line(&[(15, 12), (21, 18)]);
                    line(&[(21, 12), (15, 18)]);
                }
                Explain => {
                    line(&[
                        (12, 6),
                        (9, 4),
                        (2, 4),
                        (2, 18),
                        (9, 18),
                        (12, 20),
                        (15, 18),
                        (22, 18),
                        (22, 4),
                        (15, 4),
                        (12, 6),
                        (12, 20),
                    ]);
                }
                Brief => {
                    for (w, y) in [(21, 5), (21, 12), (14, 19)] {
                        line(&[(4, y), (w, y)]);
                    }
                }
                Key => {
                    circle(2., 12., 10., 10.);
                    line(&[(11, 13), (21, 3), (22, 4)]);
                    line(&[(17, 7), (20, 10)]);
                }
                Arrow => {
                    line(&[(5, 19), (19, 5), (19, 16)]);
                    line(&[(19, 5), (8, 5)]);
                }
                Send => {
                    line(&[(5, 11), (12, 4), (19, 11)]);
                    line(&[(12, 4), (12, 20)]);
                }
                Pencil => {
                    line(&[(3, 21), (5, 15), (17, 3), (21, 7), (9, 19), (3, 21)]);
                    line(&[(14, 6), (18, 10)]);
                }
                Chevron => {
                    line(&[(5, 9), (12, 16), (19, 9)]);
                }
                Check => {
                    line(&[(4, 12), (9, 17), (20, 6)]);
                }
                Stop => fill(&[(5, 5), (19, 5), (19, 19), (5, 19)]),
                Back => {
                    line(&[(11, 5), (4, 12), (11, 19)]);
                    line(&[(4, 12), (21, 12)]);
                }
                Keyboard => {
                    line(&[(2, 5), (22, 5), (22, 19), (2, 19), (2, 5)]);
                    for a in [6, 10, 14, 18] {
                        line(&[(a, 10), (a, 10 + 1)]);
                    }
                    line(&[(8, 15), (16, 15)]);
                }
                Globe => {
                    circle(2., 2., 20., 20.);
                    circle(8., 2., 8., 20.);
                    line(&[(2, 12), (22, 12)]);
                }
                Layers => {
                    line(&[(2, 7), (12, 2), (22, 7), (12, 12), (2, 7)]);
                    line(&[(2, 12), (12, 17), (22, 12)]);
                    line(&[(2, 17), (12, 22), (22, 17)]);
                }
                Info | Alert => {
                    circle(2., 2., 20., 20.);
                    let (top, bottom, dot) = match icon {
                        Info => (11, 17, 7),
                        _ => (7, 13, 17),
                    };
                    line(&[(12, top), (12, bottom)]);
                    line(&[(12, dot), (12, dot + 1)]);
                }
            }
            gp::GdipDeletePen(pen);
        }
    }
}

struct Graphic(*mut gp::GpGraphics);
impl Graphic {
    unsafe fn new(dc: HDC) -> Self {
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        Self(g)
    }
    unsafe fn pen(&self, color: u32, width: f32) -> *mut gp::GpPen {
        let mut pen = null_mut();
        gp::GdipCreatePen1(0xff000000 | color, width, gp::UnitPixel, &mut pen);
        gp::GdipSetPenLineCap197819(pen, gp::LineCapRound, gp::LineCapRound, gp::DashCapRound);
        gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
        pen
    }
}
impl Drop for Graphic {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDeleteGraphics(self.0);
        }
    }
}
