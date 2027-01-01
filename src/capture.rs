use crate::{
    ai::{Action, ACTIONS},
    paint::*,
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

pub struct Crop {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Crop {
    // Keep decimal points and thin fraction bars sharp in small selections.
    pub fn doubled(&self) -> Self {
        let mut rgb = Vec::with_capacity(self.rgb.len() * 4);
        for row in self.rgb.chunks_exact(self.width as usize * 3) {
            let start = rgb.len();
            for pixel in row.as_chunks::<3>().0 {
                rgb.extend_from_slice(pixel);
                rgb.extend_from_slice(pixel);
            }
            rgb.extend_from_within(start..);
        }
        Self {
            width: self.width * 2,
            height: self.height * 2,
            rgb,
        }
    }
}

// Synthetic selections only. No desktop pixels enter the live vision tests.
#[cfg(test)]
fn synthetic(width: i32, height: i32, draw: impl FnOnce(&Canvas)) -> Crop {
    let buf = unsafe {
        let dc = GetDC(null_mut());
        let buf = Buffer::new(dc, width, height).unwrap();
        ReleaseDC(null_mut(), dc);
        buf
    };
    let c = Canvas {
        dc: buf.dc,
        dpi: 96,
    };
    c.fill(r(0, 0, width, height), 0xffffff);
    draw(&c);
    Crop {
        width: width as _,
        height: height as _,
        rgb: unsafe { buf.rgb().unwrap() },
    }
}

#[cfg(test)]
pub fn table_fixture() -> Crop {
    synthetic(480, 166, |c| {
        for (i, row) in [
            ["Ay", "Adet 2025", "Adet 2026", "İade", "Fiyat (TL)"],
            ["Mart", "28", "26", "4", "12,50"],
            ["Nisan", "26", "28", "6", "12,50"],
            ["Mayıs", "38", "24", "3", "15,25"],
        ]
        .iter()
        .enumerate()
        {
            for (j, text) in row.iter().enumerate() {
                let cell = r(10 + 92 * j as i32, 8 + 24 * i as i32, 92, 24);
                if i == 0 {
                    c.fill(cell, 0xe8edf3);
                }
                c.text(cell, text, 14, i == 0, 0x161922, DT_CENTER);
            }
        }
        c.text(
            r(12, 112, 456, 24),
            "Nisan 2026 için net gelir kaç TL'dir?",
            15,
            true,
            0x161922,
            DT_LEFT,
        );
        c.text(
            r(12, 136, 456, 22),
            "Net gelir = (Adet − İade) × Fiyat",
            14,
            false,
            0x161922,
            DT_LEFT,
        );
    })
}

#[cfg(test)]
pub fn fraction_fixture() -> Crop {
    synthetic(360, 142, |c| {
        let ink = 0x151922;
        c.text(
            r(10, 6, 340, 27),
            "Denklemi sağlayan x kaçtır?",
            16,
            true,
            ink,
            DT_LEFT,
        );
        for (x, num, den) in [(32, "3x − 2", "4"), (148, "x + 1", "6")] {
            c.text(r(x, 40, 78, 24), num, 18, false, ink, DT_CENTER);
            c.fill(r(x, 65, 78, 1), ink);
            c.text(r(x, 67, 78, 24), den, 18, false, ink, DT_CENTER);
        }
        c.text(r(110, 50, 38, 30), "−", 20, false, ink, DT_CENTER);
        c.text(r(240, 50, 90, 30), "= −3", 20, false, ink, DT_LEFT);
        c.text(
            r(10, 104, 340, 26),
            "A) −2       B) −4       C) 4       D) 6",
            16,
            false,
            ink,
            DT_CENTER,
        );
    })
}

#[cfg(test)]
pub fn chart_fixture() -> Crop {
    synthetic(430, 226, |c| {
        // The vertical axis starts at 20, so comparing bar heights alone
        // gives the wrong percentage. The middle month is a distractor.
        let ink = 0x171922;
        c.text(
            r(8, 6, 414, 30),
            "Ocak ayından Mart ayına satış artışı yüzde kaçtır?",
            15,
            true,
            ink,
            DT_CENTER,
        );
        for tick in (20..=80).step_by(10) {
            let y = 192 - (tick - 20) * 2;
            c.fill(r(54, y, 350, 1), 0xb2b8c1);
            c.text(
                r(8, y - 10, 40, 20),
                &tick.to_string(),
                14,
                false,
                ink,
                DT_RIGHT,
            );
        }
        for (x, month, n) in [(88, "Ocak", 40), (198, "Şubat", 70), (308, "Mart", 60)] {
            let h = 2 * (n - 20);
            c.fill(r(x, 192 - h, 60, h), 0x2574af);
            c.text(r(x, 195, 60, 22), month, 14, false, ink, DT_CENTER);
        }
    })
}

const ITEM_WIDTH: i32 = 116;
const ITEM_HEIGHT: i32 = 44;
const MENU_PAD: i32 = 6;
const SELECTION_ALPHA: u8 = 48;

pub fn monitor(x: i32, y: i32) -> (R, u32) {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        GetMonitorInfoW(m, &mut info);
        let b = info.rcWork;
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (
            r(b.left, b.top, b.right - b.left, b.bottom - b.top),
            dx.max(96),
        )
    }
}

pub fn beside(area: R, work: R, w: i32, h: i32, gap: i32) -> R {
    let below = area.bottom() + gap;
    let above = area.y - gap - h;
    let mut result = r(area.x + (area.w - w) / 2, below, w, h);
    if below + h > work.bottom() {
        if above >= work.y {
            result.y = above;
        } else if area.right() + gap + w <= work.right() {
            result.x = area.right() + gap;
            result.y = area.y;
        } else if area.x - gap - w >= work.x {
            result.x = area.x - gap - w;
            result.y = area.y;
        }
    }
    result.inside(work)
}

fn selection(a: (i32, i32), b: (i32, i32)) -> R {
    r(
        a.0.min(b.0),
        a.1.min(b.1),
        (b.0 - a.0).abs(),
        (b.1 - a.1).abs(),
    )
}

pub struct Screen {
    pub bounds: R,
    pub work: R,
    pub dpi: u32,
    original: Buffer,
    frame: Buffer,
    start: Option<(i32, i32)>,
    pub area: Option<R>,
    pub selected: Option<usize>,
    pub pressed: Option<usize>,
}

impl Screen {
    #[cfg(test)]
    pub unsafe fn fixture(dc: HDC) -> Self {
        let bounds = r(0, 0, 620, 288);
        let buffer = || Buffer::new(dc, bounds.w, bounds.h).unwrap();
        let original = buffer();
        let c = Canvas {
            dc: original.dc,
            dpi: 96,
        };
        c.fill(bounds, 0xfafafa);
        c.text(
            r(100, 65, 420, 64),
            "Solve for x:   5x + 7 = 32",
            25,
            true,
            0x192131,
            DT_CENTER,
        );
        Self {
            bounds,
            work: bounds,
            dpi: 96,
            original,
            frame: buffer(),
            start: None,
            area: None,
            selected: None,
            pressed: None,
        }
    }
    pub unsafe fn grab() -> Option<Self> {
        let bounds = r(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let shot = (|| {
            let (w, h) = (bounds.w, bounds.h);
            let original = Buffer::new(dc, w, h)?;
            if BitBlt(
                original.dc,
                0,
                0,
                w,
                h,
                dc,
                bounds.x,
                bounds.y,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            {
                return None;
            }
            let frame = Buffer::new(dc, w, h)?;
            let mut mouse = POINT::default();
            GetCursorPos(&mut mouse);
            let (work, dpi) = monitor(mouse.x, mouse.y);
            Some(Self {
                bounds,
                work: work.shift(-bounds.x, -bounds.y),
                dpi,
                original,
                frame,
                start: None,
                area: None,
                selected: None,
                pressed: None,
            })
        })();
        ReleaseDC(null_mut(), dc);
        shot
    }

    pub fn dragging(&self) -> bool {
        self.start.is_some()
    }
    pub fn ready(&self) -> bool {
        self.area.is_some() && !self.dragging()
    }

    pub fn begin(&mut self, x: i32, y: i32) {
        self.area = None;
        self.start = Some((x, y));
        self.selected = None;
        self.pressed = None;
        let (work, dpi) = monitor(x + self.bounds.x, y + self.bounds.y);
        self.work = work.shift(-self.bounds.x, -self.bounds.y);
        self.dpi = dpi;
    }

    pub fn motion(&mut self, x: i32, y: i32) -> bool {
        if let Some(a) = self.start {
            let next = selection(a, (x.clamp(0, self.bounds.w), y.clamp(0, self.bounds.h)));
            if self.area == Some(next) {
                return false;
            }
            self.area = Some(next);
            true
        } else {
            let next = self.hit(x, y);
            let changed = next != self.selected;
            self.selected = next;
            changed
        }
    }

    pub fn release(&mut self, x: i32, y: i32) {
        if self.dragging() {
            self.motion(x, y);
            self.start = None;
            self.area = self.area.filter(|a| a.w >= 5 && a.h >= 5);
            if let Some(a) = self.area {
                let (work, dpi) =
                    monitor(self.bounds.x + a.x + a.w / 2, self.bounds.y + a.y + a.h / 2);
                self.work = work.shift(-self.bounds.x, -self.bounds.y);
                self.dpi = dpi;
            }
        }
    }
    fn columns(&self) -> i32 {
        // A tall selection can leave enough space beside it for two rows,
        // even on a monitor wide enough for the full strip.
        let area = self.area.unwrap_or_default();
        let work = self.work.inset(px(MENU_PAD, self.dpi));
        let mut fallback = None;
        for n in [6, 3, 2, 1] {
            let size = self.menu_size(n);
            if size.w > work.w || size.h > work.h {
                continue;
            }
            fallback.get_or_insert(n);
            let gap = px(12, self.dpi);
            if area.y - work.y >= size.h + gap
                || work.bottom() - area.bottom() >= size.h + gap
                || area.x - work.x >= size.w + gap
                || work.right() - area.right() >= size.w + gap
            {
                return n;
            }
        }
        fallback.unwrap_or(1)
    }
    fn menu_size(&self, columns: i32) -> R {
        r(
            0,
            0,
            ITEM_WIDTH * columns + 2 * MENU_PAD,
            ITEM_HEIGHT * (ACTIONS.len() as i32 / columns) + 2 * MENU_PAD,
        )
        .scale(self.dpi)
    }
    pub fn step(&mut self, back: bool, vertical: bool) {
        let count = ACTIONS.len();
        let stride = if vertical {
            self.columns() as usize % count
        } else {
            1
        };
        self.selected = Some(match self.selected {
            None if back => count - 1,
            None => 0,
            Some(i) if back => (i + count - stride) % count,
            Some(i) => (i + stride) % count,
        });
    }
    fn menu_for(&self, columns: i32) -> R {
        let d = self.dpi;
        let size = self.menu_size(columns);
        beside(
            self.area.unwrap_or_default(),
            self.work.inset(px(MENU_PAD, d)),
            size.w,
            size.h,
            px(12, d),
        )
    }
    pub fn menu(&self) -> R {
        self.menu_for(self.columns())
    }
    fn item(&self, bar: R, cols: i32, id: usize) -> R {
        r(
            MENU_PAD + id as i32 % cols * ITEM_WIDTH,
            MENU_PAD + id as i32 / cols * ITEM_HEIGHT,
            ITEM_WIDTH,
            ITEM_HEIGHT,
        )
        .scale(self.dpi)
        .shift(bar.x, bar.y)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if !self.ready() {
            return None;
        }
        let cols = self.columns();
        let bar = self.menu_for(cols);
        (0..ACTIONS.len()).find(|&i| self.item(bar, cols, i).has(x, y))
    }

    pub unsafe fn crop(&self) -> Option<Crop> {
        self.area.and_then(|area| crop_pixels(&self.original, area))
    }

    // The outline is inside the selected pixels, so only the old and new
    // rectangles need repainting while dragging.
    pub unsafe fn invalidate_selection(&self, hwnd: windows_sys::Win32::Foundation::HWND) {
        if let Some(a) = self.area {
            InvalidateRect(hwnd, &a.rect(), 0);
        }
    }

    pub unsafe fn draw(&self, dest: HDC, dirty: RECT) {
        let c = Canvas {
            dc: self.frame.dc,
            dpi: self.dpi,
        };
        let (x, y, w, h) = (
            dirty.left,
            dirty.top,
            dirty.right - dirty.left,
            dirty.bottom - dirty.top,
        );
        SaveDC(c.dc);
        IntersectClipRect(c.dc, x, y, x + w, y + h);
        // Rebuild from the frozen desktop before blending. The original
        // stays untouched for both upload and OCR, even after repeated paints.
        BitBlt(c.dc, x, y, w, h, self.original.dc, x, y, SRCCOPY);
        if let Some(a) = self.area {
            if a.w > 0 && a.h > 0 && a.x < x + w && a.right() > x && a.y < y + h && a.bottom() > y {
                c.tint(a, SELECT_TINT, SELECTION_ALPHA);
                c.frame(a, SELECT_EDGE);
            }
            if self.ready() {
                self.toolbar(&c);
            }
        } else if !self.dragging() {
            let d = self.dpi;
            let bar = r(
                self.work.x + (self.work.w - c.p(332)) / 2,
                self.work.y + c.p(32),
                c.p(332),
                c.p(50),
            );
            c.shadow(bar, 14);
            c.round(bar, 14, BG, Some(OUTLINE));
            let rel = |x, y, w, h| r(x, y, w, h).scale(d).shift(bar.x, bar.y);
            let side = bar.h - 2 * c.p(10);
            c.brand(
                r(bar.x + c.p(12), bar.y + c.p(10), side, side),
                Brand::Symbol,
            );
            c.text(
                rel(50, 0, 170, 50),
                "Drag to select an area",
                15,
                false,
                INK,
                DT_LEFT,
            );
            c.fill(rel(212, 16, 1, 18), OUTLINE);
            c.keycap(rel(226, 13, 36, 24), "Esc", false);
            c.note(rel(270, 0, 54, 50), "Cancel", 13, SUB, DT_LEFT);
        }
        RestoreDC(c.dc, -1);
        BitBlt(dest, x, y, w, h, c.dc, x, y, SRCCOPY);
    }

    pub(crate) fn toolbar(&self, c: &Canvas) {
        let cols = self.columns();
        let bar = self.menu_for(cols);
        c.shadow(bar, 15);
        c.surface(bar, 15, GROUP, BG, OUTLINE);
        for (id, action) in ACTIONS.iter().enumerate() {
            let item = self.item(bar, cols, id);
            let active = Some(id) == self.selected;
            let down = active && self.pressed == Some(id);
            if active {
                c.button_face(item, 10, true, false, down);
            } else if !id.is_multiple_of(cols as usize) && self.selected != Some(id - 1) {
                c.fill(r(item.x, item.y + c.p(12), 1, c.p(20)), LINE);
            }
            c.action_group(
                item,
                (icon(*action), c.p(20), if active { INK } else { BLUE }),
                action.label(),
                if active { INK } else { PROSE },
            );
        }
    }
}

pub fn icon(action: Action) -> Icon {
    match action {
        Action::Solve => Icon::Solve,
        Action::Explain => Icon::Explain,
        Action::Brief => Icon::Brief,
        Action::Read => Icon::Read,
        Action::Translate => Icon::Globe,
        Action::Custom => Icon::Pencil,
    }
}

fn crop_dimensions(w: i32, h: i32) -> (i32, i32) {
    // Preserve small text in wide spreadsheets and long problems within
    // the previous 1800 × 1800 pixel budget.
    let scale = (3200.0 / f64::from(w.max(h)))
        .min(1800.0 / (f64::from(w) * f64::from(h)).sqrt())
        .min(1.0);
    let dim = |n| (f64::from(n) * scale).floor().max(1.) as i32;
    (dim(w), dim(h))
}

unsafe fn crop_pixels(original: &Buffer, a: R) -> Option<Crop> {
    if a.w <= 0
        || a.h <= 0
        || a.x < 0
        || a.y < 0
        || a.right() > original.width
        || a.bottom() > original.height
    {
        return None;
    }
    let (w, h) = crop_dimensions(a.w, a.h);
    let dst = Buffer::new(original.dc, w, h)?;
    if w == a.w && h == a.h {
        if BitBlt(dst.dc, 0, 0, w, h, original.dc, a.x, a.y, SRCCOPY) == 0 {
            return None;
        }
    } else {
        SetStretchBltMode(dst.dc, HALFTONE);
        SetBrushOrgEx(dst.dc, 0, 0, null_mut());
        if StretchBlt(dst.dc, 0, 0, w, h, original.dc, a.x, a.y, a.w, a.h, SRCCOPY) == 0 {
            return None;
        }
    }
    Some(Crop {
        width: w as _,
        height: h as _,
        rgb: dst.rgb()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_tables_and_long_problems_keep_detail_within_the_pixel_budget() {
        assert_eq!(crop_dimensions(2560, 900), (2560, 900));
        assert_eq!(crop_dimensions(840, 3000), (840, 3000));
        assert_eq!(crop_dimensions(4800, 600), (3200, 400));
        assert_eq!(crop_dimensions(3600, 3600), (1800, 1800));
        for (w, h) in [(3840, 2160), (1440, 2560), (16384, 1)] {
            let (a, b) = crop_dimensions(w, h);
            assert!(a * b <= 1800 * 1800 && a.max(b) <= 3200 && a.min(b) >= 1);
            assert!((a * h - b * w).abs() <= w.max(h));
        }
    }

    #[test]
    fn selection_in_any_direction() {
        assert_eq!(selection((120, 30), (50, 70)), r(50, 30, 70, 40));
        assert_eq!(selection((50, 70), (120, 30)), r(50, 30, 70, 40));
    }
    #[test]
    fn menu_stays_on_monitor() {
        let work = r(-1920, 0, 1920, 1040);
        assert_eq!(beside(r(-540, 100, 200, 200), work, 452, 54, 12).y, 312);
        assert_eq!(
            beside(r(-250, 900, 200, 100), work, 452, 54, 12),
            r(-452, 834, 452, 54)
        );
    }
    #[test]
    fn toolbar_wraps_into_the_space_beside_a_tall_capture() {
        let mut screen = unsafe {
            let dc = GetDC(null_mut());
            let sample = Screen::fixture(dc);
            ReleaseDC(null_mut(), dc);
            sample
        };
        for dpi in [96, 120, 144, 192] {
            screen.dpi = dpi;
            screen.work = r(0, 0, 1200, 850).scale(dpi);
            for (width, columns) in [(490, 3), (810, 2), (950, 1)] {
                let area = r(20, 10, width, 830).scale(dpi);
                screen.area = Some(area);
                let menu = screen.menu();
                assert_eq!(screen.columns(), columns);
                assert_eq!(menu.x, area.right() + px(12, dpi));
                assert_eq!(menu.inside(screen.work), menu);
            }
        }
    }
    #[test]
    fn six_actions_wrap_and_remain_reachable() {
        let mut screen = unsafe {
            let dc = GetDC(null_mut());
            let sample = Screen::fixture(dc);
            ReleaseDC(null_mut(), dc);
            sample
        };
        screen.area = Some(r(10, 10, 120, 30));
        for dpi in [96, 120, 144, 192] {
            screen.dpi = dpi;
            for (width, columns) in [(900, 6), (620, 3), (320, 2), (200, 1)] {
                screen.work = r(0, 0, width, 540).scale(dpi);
                let bar = screen.menu();
                assert_eq!(bar.inside(screen.work), bar);
                assert_eq!(screen.columns(), columns);
                screen.selected = None;
                screen.step(true, false);
                assert_eq!(screen.selected, Some(5));
                for id in 0..ACTIONS.len() {
                    let a = screen.item(bar, columns, id);
                    assert_eq!(a.inside(bar), a);
                    assert_eq!(screen.hit(a.x + a.w / 2, a.y + a.h / 2), Some(id));
                    screen.step(false, false);
                    assert_eq!(screen.selected, Some(id));
                }
                screen.step(false, true);
                assert_eq!(screen.selected, Some((5 + columns as usize) % 6));
                screen.step(true, true);
                assert_eq!(screen.selected, Some(5));
            }
        }
    }
    #[test]
    fn crop_includes_only_the_selected_pixels() {
        unsafe {
            let dc = GetDC(null_mut());
            let b = Buffer::new(dc, 64, 48).unwrap();
            ReleaseDC(null_mut(), dc);
            let c = Canvas { dc: b.dc, dpi: 96 };
            c.fill(r(0, 0, 64, 48), BG);
            c.fill(r(10, 10, 5, 3), 0x123456);
            let crop = crop_pixels(&b, r(10, 10, 5, 3)).unwrap();
            assert_eq!(crop.rgb, [0x12, 0x34, 0x56].repeat(15));
            assert!(crop_pixels(&b, r(-1, 0, 20, 25)).is_none());
        }
    }
}
