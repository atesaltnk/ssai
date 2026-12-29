//! A narrow thumb beside the native text control. It still owns wrapping,
//! selection, caret movement and the actual scroll position.
use super::*;
use crate::answer::LEADING;

#[derive(Default)]
pub(super) struct Scrollbar {
    pub(super) page: i32,
    line_height: i32,
    wheel: i32,
    hot: bool,
    grab: Option<i32>,
}

struct Thumb {
    top: i32,
    height: i32,
    travel: i32,
    first: i32,
    page: i32,
    last: i32,
}

impl Thumb {
    fn new(track: R, dpi: u32, page: i32, total: i32, first: i32) -> Option<Self> {
        if page < 1 || total <= page || track.h < 2 {
            return None;
        }
        let last = total - page;
        let height = ((track.h as i64 * page as i64 / total as i64) as i32)
            .max(px(28, dpi))
            .min(track.h - 1);
        let travel = track.h - height;
        let first = first.clamp(0, last);
        let top = track.y + scale(first, travel, last);
        Some(Self {
            top,
            height,
            travel,
            first,
            page,
            last,
        })
    }

    fn line(&self, offset: i32) -> i32 {
        scale(offset.clamp(0, self.travel), self.last, self.travel)
    }
}

fn scale(position: i32, length: i32, range: i32) -> i32 {
    ((position as i64 * length as i64 + range as i64 / 2) / range as i64) as i32
}

// Wheel messages can target either the parent or the focused EDIT. Route
// both to the same handler and follow native keyboard/selection scrolling.
pub(super) unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEWHEEL {
        return SendMessageW(GetParent(hwnd), msg, wp, lp);
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(edit_proc), id);
    }
    // The plain EDIT creates a caret on focus and when its font changes.
    // HideCaret is cumulative. Balance it when switching to editable OCR.
    let read_only = || GetWindowLongW(hwnd, GWL_STYLE) & ES_READONLY != 0;
    let was_read_only = msg == EM_SETREADONLY && read_only();
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if matches!(msg, WM_SETFOCUS | WM_SETFONT | EM_SETREADONLY) && GetFocus() == hwnd {
        match (was_read_only, read_only()) {
            (false, true) => {
                HideCaret(hwnd);
            }
            (true, false) => {
                ShowCaret(hwnd);
            }
            _ => {}
        }
    }
    if matches!(msg, WM_PAINT | WM_KEYDOWN | WM_VSCROLL) {
        state(|app| app.invalidate_scroll());
    }
    result
}

impl App {
    pub(super) unsafe fn measure_scroll_page(&mut self) {
        if self.styled() {
            self.scroll.page = (self.view.answer_rect().h / px(LEADING, self.view.dpi)).max(1);
        } else {
            let mut area = RECT::default();
            SendMessageW(self.text, EM_GETRECT, 0, (&mut area as *mut RECT) as _);
            let dc = GetDC(self.text);
            let font = SendMessageW(self.text, WM_GETFONT, 0, 0);
            let old = SelectObject(dc, font as _);
            let mut metrics = TEXTMETRICW::default();
            GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, old);
            ReleaseDC(self.text, dc);
            self.scroll.line_height = metrics.tmHeight.max(1);
            self.scroll.page = ((area.bottom - area.top) / self.scroll.line_height).max(1);
        }
        if self.view.editing || !self.view.has_output() {
            self.scroll.hot = false;
            self.scroll.grab = None;
            self.scroll.wheel = 0;
        }
    }

    pub(super) unsafe fn plain_height(&self) -> i32 {
        let lines = SendMessageW(self.text, EM_GETLINECOUNT, 0, 0);
        lines as i32 * self.scroll.line_height
    }

    fn has_output(&self) -> bool {
        !self.view.editing && self.view.has_output()
    }

    unsafe fn first_line(&self) -> i32 {
        SendMessageW(self.text, EM_GETFIRSTVISIBLELINE, 0, 0) as i32
    }

    unsafe fn thumb(&self) -> Option<Thumb> {
        if !self.has_output() {
            return None;
        }
        // The plain EDIT scrolls by line. Both variable-height views use pixels.
        let track = self.view.scroll_gutter();
        let (page, total, first) = if self.view.pretty {
            (track.h, self.math.height(), self.math.offset)
        } else if self.styled() {
            (
                track.h,
                reader::height(self.panel),
                reader::offset(self.text),
            )
        } else {
            (
                self.scroll.page,
                SendMessageW(self.text, EM_GETLINECOUNT, 0, 0) as i32,
                self.first_line(),
            )
        };
        Thumb::new(track, self.view.dpi, page, total, first)
    }

    pub(super) unsafe fn draw_scroll(&self, c: &Canvas) {
        let Some(thumb) = self.thumb() else { return };
        let track = self.view.scroll_gutter();
        let (width, color) = if self.scroll.grab.is_some() {
            (6, BLUE)
        } else if self.scroll.hot {
            (6, SUB)
        } else {
            (4, SCROLL_THUMB)
        };
        let w = c.p(width);
        let a = r(track.x + (track.w - w) / 2, thumb.top, w, thumb.height);
        c.round(a, width / 2, color, None);
    }

    pub(super) unsafe fn invalidate_scroll(&self) {
        if self.has_output() {
            InvalidateRect(self.panel, &self.view.scroll_gutter().rect(), 0);
        }
    }

    pub(super) fn scroll_dirty_only(&self, dirty: RECT) -> bool {
        let a = self.view.scroll_gutter();
        self.has_output()
            && dirty.left >= a.x
            && dirty.right <= a.right()
            && dirty.top >= a.y
            && dirty.bottom <= a.bottom()
    }

    pub(super) unsafe fn scroll_math(&mut self, top: i32) {
        let area = self.view.answer_rect();
        self.math.offset = top.clamp(0, (self.math.height() - area.h).max(0));
        redraw(self.panel);
    }

    unsafe fn scroll_to(&mut self, first: i32, last: i32) {
        if self.view.pretty {
            self.scroll_math(first);
            return;
        }
        if self.styled() {
            reader::scroll(self.text, first.clamp(0, last));
            self.invalidate_scroll();
            return;
        }
        let change = first.clamp(0, last) - self.first_line();
        if change != 0 {
            SendMessageW(self.text, EM_LINESCROLL, 0, change as _);
            self.invalidate_scroll();
        }
    }

    pub(super) unsafe fn scroll_message(&mut self, msg: u32, wp: WPARAM, x: i32, y: i32) -> bool {
        if !self.has_output() {
            return false;
        }
        let track = self.view.scroll_gutter();
        match msg {
            WM_MOUSEWHEEL => {
                let Some(thumb) = self.thumb() else {
                    return false;
                };
                let mut lines = 3u32;
                SystemParametersInfoW(
                    SPI_GETWHEELSCROLLLINES,
                    0,
                    (&mut lines as *mut u32).cast(),
                    0,
                );
                // UINT_MAX means one page. Retain fractional touchpad deltas.
                let delta = (wp >> 16) as i16 as i32;
                self.scroll.wheel -= delta * lines.min(self.scroll.page as u32) as i32;
                let by = self.scroll.wheel / WHEEL_DELTA as i32;
                self.scroll.wheel %= WHEEL_DELTA as i32;
                let step = if self.view.pretty {
                    px(24, self.view.dpi)
                } else if self.styled() {
                    px(LEADING, self.view.dpi)
                } else {
                    1
                };
                self.scroll_to(thumb.first + by * step, thumb.last);
                return true;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if track.has(x, y) => {
                let Some(thumb) = self.thumb() else {
                    return false;
                };
                if (thumb.top..thumb.top + thumb.height).contains(&y) {
                    self.scroll.grab = Some(y - thumb.top);
                    SetCapture(self.panel);
                    self.invalidate_scroll();
                } else {
                    let direction = if y < thumb.top { -1 } else { 1 };
                    self.scroll_to(thumb.first + direction * thumb.page, thumb.last);
                }
                return true;
            }
            WM_MOUSEMOVE if self.scroll.grab.is_some() => {
                if let (Some(thumb), Some(grab)) = (self.thumb(), self.scroll.grab) {
                    self.scroll_to(thumb.line(y - track.y - grab), thumb.last);
                }
                return true;
            }
            WM_LBUTTONUP if self.scroll.grab.take().is_some() => {
                ReleaseCapture();
                self.scroll.hot = track.has(x, y);
                self.invalidate_scroll();
                return true;
            }
            WM_CAPTURECHANGED | WM_CANCELMODE if self.scroll.grab.take().is_some() => {
                self.invalidate_scroll();
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let hot = msg == WM_MOUSEMOVE && track.has(x, y);
                if hot != self.scroll.hot {
                    self.scroll.hot = hot;
                    if hot {
                        let mut t = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.panel,
                            ..Default::default()
                        };
                        TrackMouseEvent(&mut t);
                    }
                    self.invalidate_scroll();
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_hides_if_text_fits_and_reaches_both_ends() {
        for dpi in [96, 120, 144, 192] {
            let track = r(468, 149, 18, 240).scale(dpi);
            assert!(Thumb::new(track, dpi, 9, 9, 0).is_none());
            for total in [10, 30, 1_048_576] {
                let top = Thumb::new(track, dpi, 9, total, 0).unwrap();
                let end = Thumb::new(track, dpi, 9, total, total - 9).unwrap();
                assert_eq!(top.top, track.y);
                assert!(top.height >= px(28, dpi));
                assert_eq!(end.top + end.height, track.bottom());
                assert_eq!(top.line(-20), 0);
                assert_eq!(top.line(track.h), total - 9);
            }
        }
    }
}
