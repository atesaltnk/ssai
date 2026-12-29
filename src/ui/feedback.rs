//! Short-lived feedback for the native panel. No timer runs in the idle tray.
use super::*;
use windows_sys::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT};

pub(super) const COPY: usize = 1;
pub(super) const ACTIVITY: usize = 2;

// Multiline Windows EDIT controls don't support EM_SETCUEBANNER. Paint a cue
// with the edit's own font and margins, without putting it in the text buffer.
pub(super) unsafe extern "system" fn cue(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    label: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(cue), id);
    }
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if matches!(msg, WM_PAINT | WM_PRINTCLIENT) && GetWindowTextLengthW(hwnd) == 0 {
        let dc = if msg == WM_PRINTCLIENT {
            wp as HDC
        } else {
            GetDC(hwnd)
        };
        if !dc.is_null() {
            let mut area = RECT::default();
            SendMessageW(hwnd, EM_GETRECT, 0, (&mut area as *mut RECT) as _);
            SaveDC(dc);
            SelectObject(dc, SendMessageW(hwnd, WM_GETFONT, 0, 0) as _);
            SetTextColor(dc, bgr(MUTED));
            SetBkMode(dc, TRANSPARENT as _);
            area.left += 2;
            DrawTextW(
                dc,
                label as _,
                -1,
                &mut area,
                DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            RestoreDC(dc, -1);
            if msg == WM_PAINT {
                ReleaseDC(hwnd, dc);
            }
        }
    }
    result
}

fn clipboard_text(answer: &str) -> Vec<u16> {
    wide(&answer.replace(['\r', '\0'], "").replace('\n', "\r\n"))
}

// WM_COPY has no success result. Write only the latest plain answer, leaving
// the reader's current selection, scroll position and focus untouched.
pub(super) unsafe fn copy_answer(panel: HWND, answer: &str) -> bool {
    let text = clipboard_text(answer);
    let bytes = std::mem::size_of_val(text.as_slice());
    let block = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if block.is_null() {
        return false;
    }
    let dest = GlobalLock(block).cast::<u16>();
    if dest.is_null() {
        GlobalFree(block);
        return false;
    }
    dest.copy_from_nonoverlapping(text.as_ptr(), text.len());
    GlobalUnlock(block);
    if OpenClipboard(panel) != 0 {
        let ok = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT.into(), block).is_null();
        CloseClipboard();
        if ok {
            // Ownership passed to Windows.
            return true;
        }
    }
    GlobalFree(block);
    false
}

impl App {
    unsafe fn animating(&self) -> bool {
        self.view.busy
            && !self.view.editing
            && self.screen.is_none()
            && IsWindowVisible(self.panel) != 0
            && IsIconic(self.panel) == 0
    }

    pub(super) unsafe fn start_activity(&self) {
        let mut enabled = 0i32;
        if self.animating()
            && SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            ) != 0
            && enabled != 0
        {
            SetTimer(self.panel, ACTIVITY, 40, None);
        } else {
            self.stop_activity();
        }
    }

    pub(super) unsafe fn stop_activity(&self) {
        KillTimer(self.panel, ACTIVITY);
    }

    pub(super) unsafe fn tick_activity(&mut self) {
        if !self.animating() {
            self.stop_activity();
            return;
        }
        self.view.activity_angle = (self.view.activity_angle + 16) % 360;
        InvalidateRect(self.panel, &self.view.action_mark().rect(), 0);
    }

    // Avoid redrawing the transcript or allocating a maximized back buffer
    // for a 32-pixel progress indicator.
    pub(super) unsafe fn paint_activity(&self, dc: HDC, dirty: RECT) -> bool {
        let a = self.view.action_mark();
        if !self.view.busy
            || self.view.editing
            || dirty.left != a.x
            || dirty.top != a.y
            || dirty.right != a.right()
            || dirty.bottom != a.bottom()
        {
            return false;
        }
        let Some(buf) = Buffer::new(dc, a.w, a.h) else {
            return false;
        };
        let c = Canvas {
            dc: buf.dc,
            dpi: self.view.dpi,
        };
        let tile = r(0, 0, a.w, a.h);
        c.fill(tile, BG);
        self.view.draw_mark(&c, tile);
        BitBlt(dc, a.x, a.y, a.w, a.h, buf.dc, 0, 0, SRCCOPY);
        true
    }
}

fn hint(view: &Panel, b: Button) -> Option<*const u16> {
    use Button::*;
    Some(match b {
        Settings => w!("Settings"),
        Clear if view.has_key => w!("Clear typed key"),
        Clear => w!("Remove key when you save"),
        Send => w!("Send follow-up  ·  Enter"),
        Run if view.busy => w!("Stop this response"),
        Run if view.preview => w!("Retry with the original image  ·  Ctrl+R"),
        Run => w!("Retry  ·  Ctrl+R"),
        Copy if view.copy_result == Some(false) => w!("Couldn’t access the clipboard. Try again."),
        Copy if view.copy_result.is_none() => w!("Copy as plain text  ·  Ctrl+C"),
        MathMode if view.pretty => w!("Switch to selectable text"),
        MathMode => w!("Show formatted equations"),
        Record if !view.recording => w!("Change capture shortcut"),
        Minimize => w!("Minimize"),
        Maximize if view.maximized.is_some() => w!("Restore"),
        Maximize => w!("Maximize"),
        Close => w!("Close to tray"),
        _ => return None,
    })
}

// The tooltip window is owned by the panel. Register only the live hit target;
// all text comes from static labels, never the user's controls or conversation.
#[derive(Default)]
pub(super) struct Tips {
    window: HWND,
    current: Option<(R, *const u16)>,
}

impl Tips {
    unsafe fn create(panel: HWND) -> HWND {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
            dwICC: ICC_BAR_CLASSES,
        });
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_NOPREFIX,
            0,
            0,
            0,
            0,
            panel,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if !window.is_null() {
            SetWindowTheme(window, w!(""), w!(""));
            SendMessageW(window, TTM_SETTIPBKCOLOR, bgr(RAISED) as _, 0);
            SendMessageW(window, TTM_SETTIPTEXTCOLOR, bgr(INK) as _, 0);
            SendMessageW(window, TTM_SETDELAYTIME, TTDT_INITIAL as _, 550);
        }
        window
    }

    fn tool(panel: HWND) -> TTTOOLINFOW {
        TTTOOLINFOW {
            // V2 size works with both the stock and themed common controls.
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as _,
            hwnd: panel,
            uId: 1,
            uFlags: TTF_TRANSPARENT,
            ..Default::default()
        }
    }

    pub(super) unsafe fn clear(&mut self, panel: HWND) {
        if self.current.take().is_some() {
            SendMessageW(self.window, TTM_POP, 0, 0);
            SendMessageW(
                self.window,
                TTM_DELTOOLW,
                0,
                (&Self::tool(panel) as *const _) as _,
            );
        }
    }

    pub(super) unsafe fn hover(
        &mut self,
        panel: HWND,
        view: &Panel,
        hit: Option<Button>,
        wp: WPARAM,
        lp: LPARAM,
    ) {
        let next = hit
            .filter(|_| view.pressed.is_none())
            .and_then(|b| Some((view.rect(b), hint(view, b)?)));
        if self.current != next {
            self.clear(panel);
            let Some((rect, text)) = next else { return };
            if self.window.is_null() {
                self.window = Self::create(panel);
            }
            if self.window.is_null() {
                return;
            }
            let margin = RECT {
                left: px(6, view.dpi),
                top: px(3, view.dpi),
                right: px(6, view.dpi),
                bottom: px(3, view.dpi),
            };
            SendMessageW(self.window, TTM_SETMARGIN, 0, (&margin as *const _) as _);
            let tool = TTTOOLINFOW {
                rect: rect.rect(),
                lpszText: text.cast_mut(),
                ..Self::tool(panel)
            };
            if SendMessageW(self.window, TTM_ADDTOOLW, 0, (&tool as *const _) as _) == 0 {
                return;
            }
            self.current = next;
        }
        if self.current.is_some() {
            let msg = MSG {
                hwnd: panel,
                message: WM_MOUSEMOVE,
                wParam: wp,
                lParam: lp,
                time: GetMessageTime() as _,
                pt: mouse(),
            };
            SendMessageW(self.window, TTM_RELAYEVENT, 0, (&msg as *const _) as _);
        }
    }

    #[cfg(test)]
    pub(super) unsafe fn count(&self) -> isize {
        assert_ne!(IsWindow(self.window), 0, "tooltip window missing");
        SendMessageW(self.window, TTM_GETTOOLCOUNT, 0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_clipboard_text_preserves_unicode_and_windows_line_endings() {
        assert_eq!(clipboard_text("x²\r\n= 5\0\n✓"), wide("x²\r\n= 5\r\n✓"));
    }
}
