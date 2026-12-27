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

const ITEM_WIDTH: i32 = 110;
const ITEM_HEIGHT: i32 = 42;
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
        [6, 3, 2, 1]
            .into_iter()
            .find(|n| px(ITEM_WIDTH * n + 4 * MENU_PAD, self.dpi) <= self.work.w)
            .unwrap_or(1)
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
    pub fn menu(&self) -> R {
        let d = self.dpi;
        let cols = self.columns();
        beside(
            self.area.unwrap_or_default(),
            self.work.inset(px(6, d)),
            px(ITEM_WIDTH * cols + 2 * MENU_PAD, d),
            px(
                ITEM_HEIGHT * (ACTIONS.len() as i32 / cols) + 2 * MENU_PAD,
                d,
            ),
            px(12, d),
        )
    }
    fn item(&self, id: usize) -> R {
        let bar = self.menu();
        let cols = self.columns();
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
        (0..ACTIONS.len()).find(|&i| self.item(i).has(x, y))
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
            c.brand(rel(12, 10, 30, 30), Brand::Symbol);
            c.text(
                rel(48, 0, 170, 50),
                "Drag to select an area",
                15,
                true,
                INK,
                DT_LEFT,
            );
            let esc = rel(218, 12, 40, 26);
            c.round(esc, 7, RAISED, Some(OUTLINE));
            c.text(esc, "Esc", 12, true, INK, DT_CENTER);
            c.text(rel(266, 0, 54, 50), "Cancel", 13, false, SUB, DT_LEFT);
        }
        RestoreDC(c.dc, -1);
        BitBlt(dest, x, y, w, h, c.dc, x, y, SRCCOPY);
    }

    fn toolbar(&self, c: &Canvas) {
        let bar = self.menu();
        c.shadow(bar, 15);
        c.round(bar, 15, BG, Some(OUTLINE));
        for (id, action) in ACTIONS.iter().enumerate() {
            let item = self.item(id);
            let active = Some(id) == self.selected;
            if active {
                c.round(item, 10, PRIMARY, None);
            }
            c.action(item, icon(*action), action.label(), INK);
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
    // Limit uploads and PNG encoding work while preserving text at normal sizes.
    let factor = (1800.0 / a.w.max(a.h) as f64).min(1.0);
    let dim = |n: i32| ((n as f64 * factor).round() as i32).max(1);
    let (w, h) = (dim(a.w), dim(a.h));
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
            for (width, columns) in [(900, 6), (620, 3), (280, 2), (200, 1)] {
                screen.work = r(0, 0, width, 540).scale(dpi);
                let bar = screen.menu();
                assert_eq!(bar.inside(screen.work), bar);
                assert_eq!(screen.columns(), columns);
                screen.selected = None;
                screen.step(true, false);
                assert_eq!(screen.selected, Some(5));
                for id in 0..ACTIONS.len() {
                    let a = screen.item(id);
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
