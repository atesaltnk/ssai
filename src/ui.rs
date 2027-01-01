//! The UI thread sleeps in GetMessage. Native callbacks are reentrant; the
//! thread-local borrow ends before default processing or window dragging.
#[cfg(test)]
mod benchmark;
mod feedback;
mod placement;
mod reader;
mod scroll;

use crate::{
    ai::{self, Action, Event, Job, ACTIONS},
    capture::{self, Crop, Screen},
    paint::*,
    panel::{Button, Panel, KEY_FIELD, PANEL, TITLE_HEIGHT},
    settings::{self, Provider, Settings, Shortcut, LANGUAGES},
};
use placement::Placement;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::*,
            Gdi::*,
            GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput},
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub const REPLY: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const SHOW_SETTINGS: u32 = WM_APP + 3;
const CAPTURE: u32 = WM_APP + 4;
const CLASS: *const u16 = w!("SSAI.Panel.1");
const TITLE: *const u16 = w!("SSAI");
const KEY_CONFLICT: &str = "Shortcut unavailable. Choose another combination.";
thread_local! {
    static APP:RefCell<Option<App>>=const { RefCell::new(None) };
}

struct App {
    panel: HWND,
    overlay: HWND,
    key: HWND,
    text: HWND,
    plain: HWND,
    reader: HWND,
    template: HWND,
    prompt: HWND,
    query: HWND,
    conversation: ai::Conversation,
    emphasis: crate::answer::Emphasis,
    answer_start: usize,
    math: crate::answer::layout::Page,
    scroll: scroll::Scrollbar,
    icons: ShellIcons,
    tips: feedback::Tips,
    taskbar: u32,
    fonts: Option<(u32, [Font; 3])>,
    view: Panel,
    settings: Settings,
    registered: Option<i32>,
    screen: Option<Screen>,
    placement: Option<Placement>,
    previous: bool,
    crop: Option<Arc<Crop>>,
    job: Option<Job>,
}

fn state<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

fn alert(msg: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(msg).as_ptr(), TITLE, MB_ICONERROR | MB_OK);
    }
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mutex = CreateMutexW(null(), 0, w!("Local\\SSAI.tray.1"));
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(CLASS, TITLE);
            if !existing.is_null() {
                SetForegroundWindow(existing);
                PostMessageW(existing, SHOW_SETTINGS, 0, 0);
            }
            CloseHandle(mutex);
            return;
        }
        let mut token = 0;
        let startup = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        if GdiplusStartup(&mut token, &startup, null_mut()) != 0 {
            alert("Could not start Windows graphics.");
            return;
        }
        match App::create() {
            Ok(app) => {
                APP.with(|v| *v.borrow_mut() = Some(app));
                state(|a| a.initialize());
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
                        && state(|a| a.keyboard(msg.wParam as u16)).unwrap_or(false)
                    {
                        continue;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                APP.with(|v| {
                    v.borrow_mut().take();
                });
            }
            Err(error) => alert(error),
        }
        GdiplusShutdown(token);
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // EM_REQUESTRESIZE replies synchronously while the App is borrowed.
        WM_NOTIFY if wp == reader::ID && lp != 0 => {
            reader::resized(hwnd, lp);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            let color = if msg == WM_CTLCOLOREDIT { INPUT } else { BG };
            SetTextColor(dc, bgr(INK));
            SetBkColor(dc, bgr(color));
            SetDCBrushColor(dc, bgr(color));
            return GetStockObject(DC_BRUSH) as _;
        }
        // Retain the system sizing loop, but let our client occupy the frame.
        WM_NCCALCSIZE | WM_NCPAINT
            if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 =>
        {
            return 0
        }
        // DefWindowProc can paint a thick system frame directly on activation
        // even when WM_NCPAINT is suppressed. -1 keeps activation semantics
        // but leaves the non-client pixels to the application.
        WM_NCACTIVATE if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 => {
            return DefWindowProcW(hwnd, msg, wp, -1);
        }
        // ShowWindow can ask for these bounds while the main state is
        // borrowed. A borderless popup would otherwise cover the taskbar.
        WM_GETMINMAXINFO if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_MAXIMIZEBOX != 0 => {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                let limits = &mut *(lp as *mut MINMAXINFO);
                let work = info.rcWork;
                limits.ptMaxPosition.x = work.left - info.rcMonitor.left;
                limits.ptMaxPosition.y = work.top - info.rcMonitor.top;
                limits.ptMaxSize.x = work.right - work.left;
                limits.ptMaxSize.y = work.bottom - work.top;
                // The native sizing loop can borrow App. During our own
                // SetWindowPos the target already includes the view's minimum.
                if let Some(min) = state(|a| a.view.minimum()) {
                    limits.ptMinTrackSize = POINT { x: min.w, y: min.h };
                }
                return 0;
            }
        }
        _ => {}
    }
    if let Some(Some(out)) = state(|a| a.message(hwnd, msg, wp, lp)) {
        return out;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn redraw(hwnd: HWND) {
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn field_text(hwnd: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as _);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn selection_range(hwnd: HWND) -> (usize, isize) {
    // EM_GETSEL's packed return value is limited to 16-bit positions.
    let (mut start, mut end) = (0u32, 0u32);
    SendMessageW(
        hwnd,
        EM_GETSEL,
        (&mut start as *mut u32) as _,
        (&mut end as *mut u32) as _,
    );
    (start as _, end as _)
}
unsafe fn register(hwnd: HWND, id: i32, key: Shortcut) -> bool {
    RegisterHotKey(hwnd, id, key.modifiers | MOD_NOREPEAT, key.key) != 0
}
unsafe fn mouse() -> POINT {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    p
}

fn panel_dpi(dpi: u32, work: R) -> u32 {
    dpi.min((work.w * 96 / PANEL.w).min(work.h * 96 / PANEL.h).max(72) as u32)
}

fn resize_hit(a: R, p: POINT, dpi: u32) -> Option<u32> {
    if !a.has(p.x, p.y) {
        return None;
    }
    let edge = px(6, dpi);
    let corner = px(16, dpi);
    let x = (p.x - a.x).min(a.right() - 1 - p.x);
    let y = (p.y - a.y).min(a.bottom() - 1 - p.y);
    let left = p.x < a.x + a.w / 2;
    let top = p.y < a.y + a.h / 2;
    if x < corner && y < corner && x.min(y) < px(10, dpi) {
        Some(match (left, top) {
            (true, true) => HTTOPLEFT,
            (false, true) => HTTOPRIGHT,
            (true, false) => HTBOTTOMLEFT,
            (false, false) => HTBOTTOMRIGHT,
        })
    } else if x < edge {
        Some(if left { HTLEFT } else { HTRIGHT })
    } else if y < edge {
        Some(if top { HTTOP } else { HTBOTTOM })
    } else {
        None
    }
}

struct ShellIcons {
    tray: HICON,
    taskbar: HICON,
    dpi: u32,
}

impl ShellIcons {
    unsafe fn install(hwnd: HWND, dpi: u32) -> Option<Self> {
        let instance = GetModuleHandleW(null());
        let load = |size| {
            LoadImageW(
                instance,
                1usize as _,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
        };
        // The standard taskbar uses 24 logical pixels, the notification
        // area uses the system small icon. Give each its own native bitmap.
        let icons = Self {
            tray: load(GetSystemMetrics(SM_CXSMICON)),
            taskbar: load(px(24, dpi)),
            dpi,
        };
        if icons.tray.is_null() || icons.taskbar.is_null() {
            return None;
        }
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as _, icons.taskbar as _);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as _, icons.tray as _);
        Some(icons)
    }
}

impl Drop for ShellIcons {
    fn drop(&mut self) {
        for icon in [self.tray, self.taskbar] {
            if !icon.is_null() {
                unsafe {
                    DestroyIcon(icon);
                }
            }
        }
    }
}

impl App {
    unsafe fn create() -> Result<Self, &'static str> {
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW | CS_DBLCLKS,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1usize as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err("Could not register the SSAI window.");
        }
        let window = |exstyle, title, style| {
            CreateWindowExW(
                exstyle,
                CLASS,
                title,
                style,
                0,
                0,
                520,
                485,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        let panel = window(
            WS_EX_APPWINDOW,
            TITLE,
            WS_POPUP | WS_CLIPCHILDREN | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME,
        );
        let overlay = window(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("SSAI · Capture"),
            WS_POPUP,
        );
        if panel.is_null() || overlay.is_null() {
            return Err("Could not create the SSAI windows.");
        }
        // Windows 10 already gives these popups rectangular bounds.
        // Opt out of the compositor's default rounding on Windows 11.
        let corners = DWMWCP_DONOTROUND;
        for hwnd in [panel, overlay] {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                (&corners as *const i32).cast(),
                size_of::<i32>() as _,
            );
        }
        let edit = |style: i32, id: usize| {
            CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_TABSTOP | style as u32,
                0,
                0,
                1,
                1,
                panel,
                id as _,
                instance,
                null(),
            )
        };
        let key = edit(ES_PASSWORD | ES_AUTOHSCROLL, 10);
        let text = edit(ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY, 11);
        let template = edit(ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN, 12);
        let prompt = edit(ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN, 13);
        let query = edit(ES_AUTOHSCROLL, 14);
        if [key, text, template, prompt, query]
            .iter()
            .any(|h| h.is_null())
        {
            return Err("Could not create Windows text controls.");
        }
        let icons = ShellIcons::install(panel, GetDpiForWindow(panel))
            .ok_or("Could not load the SSAI icons.")?;
        SendMessageW(key, EM_SETLIMITTEXT, 512, 0);
        SendMessageW(text, EM_SETLIMITTEXT, 1_048_576, 0);
        for hwnd in [template, prompt, query] {
            SendMessageW(hwnd, EM_SETLIMITTEXT, settings::PROMPT_LIMIT, 0);
        }
        for (hwnd, label) in [
            (key, w!("Paste an API key")),
            (
                template,
                w!("Example: Turn this selection into a checklist."),
            ),
            (prompt, w!("What should SSAI do with this?")),
            (query, w!("Ask a follow-up…")),
        ] {
            SetWindowSubclass(hwnd, Some(feedback::cue), 1, label as _);
        }
        if SetWindowSubclass(text, Some(scroll::edit_proc), 1, 0) == 0 {
            return Err("Could not initialize text scrolling.");
        }
        let settings = Settings::load();
        Ok(Self {
            panel,
            overlay,
            key,
            text,
            plain: text,
            reader: null_mut(),
            template,
            prompt,
            query,
            conversation: Default::default(),
            emphasis: Default::default(),
            answer_start: 0,
            math: Default::default(),
            scroll: scroll::Scrollbar::default(),
            icons,
            tips: Default::default(),
            taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
            fonts: None,
            view: Panel::new(settings.clone()),
            settings,
            registered: None,
            screen: None,
            placement: None,
            previous: false,
            crop: None,
            job: None,
        })
    }

    unsafe fn initialize(&mut self) {
        if register(self.panel, 1, self.settings.shortcut) {
            self.registered = Some(1);
        }
        let tray = self.tray(NIM_ADD);
        if self.registered.is_none()
            || settings::key(self.settings.provider)
                .unwrap_or_default()
                .is_empty()
            || !tray
        {
            self.show_settings();
            if !tray {
                self.view.error = "Tray unavailable. Reopen SSAI to show settings.".into();
            }
            redraw(self.panel);
        }
    }

    unsafe fn tray(&self, op: u32) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.panel,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: self.icons.tray,
            ..Default::default()
        };
        let label = if self.registered.is_some() {
            self.settings.shortcut.label()
        } else {
            "Set shortcut".into()
        };
        let tip = wide(&format!("SSAI  ·  {label}"));
        data.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(op, &data) != 0
    }

    unsafe fn tray_menu(&mut self) {
        let menu = CreatePopupMenu();
        let capture = wide(&format!("Capture area\t{}", self.settings.shortcut.label()));
        AppendMenuW(menu, MF_STRING, 1, capture.as_ptr());
        AppendMenuW(menu, MF_STRING, 2, w!("Settings"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 3, w!("Quit SSAI"));
        let p = mouse();
        SetForegroundWindow(self.panel);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            self.panel,
            null(),
        );
        DestroyMenu(menu);
        // TrackPopupMenu runs a nested message loop; collect any tokens it
        // received while the main application state was borrowed.
        self.replies();
        PostMessageW(self.panel, WM_NULL, 0, 0);
        match choice {
            1 => {
                PostMessageW(self.panel, CAPTURE, 0, 0);
            }
            2 => self.show_settings(),
            3 => PostQuitMessage(0),
            _ => {}
        }
    }

    unsafe fn move_controls(&mut self) {
        let window_dpi = GetDpiForWindow(self.panel);
        if window_dpi != 0 && window_dpi != self.icons.dpi {
            if let Some(icons) = ShellIcons::install(self.panel, window_dpi) {
                self.icons = icons;
                self.tray(NIM_MODIFY);
            }
        }
        let dpi = self.view.dpi;
        if self.fonts.as_ref().is_none_or(|(old, _)| *old != dpi) {
            let fonts = [
                Font::regular(16, dpi),
                Font::prose(dpi),
                Font::regular(15, dpi),
            ];
            for (hwnd, font) in [
                (self.key, &fonts[0]),
                (self.plain, &fonts[1]),
                (self.prompt, &fonts[0]),
                (self.template, &fonts[2]),
                (self.query, &fonts[2]),
            ] {
                SendMessageW(hwnd, WM_SETFONT, font.0 as usize, 0);
                SendMessageW(
                    hwnd,
                    EM_SETMARGINS,
                    (EC_LEFTMARGIN | EC_RIGHTMARGIN) as _,
                    0,
                );
            }
            self.fonts = Some((dpi, fonts));
            if self.view.preview || self.view.action == Some(Action::Read) {
                reader::table_tabs(self.plain, &self.view.answer, dpi);
            }
        }
        let output = self.view.answer_rect();
        if self.styled() {
            reader::scale(self.text, dpi);
        }
        let query = self.view.rect(Button::Query);
        let query = r(
            query.x + px(12, dpi),
            query.y + px(11, dpi),
            query.w - px(18, dpi),
            px(21, dpi),
        );
        for (hwnd, a) in [
            (self.key, self.view.place(KEY_FIELD)),
            (self.text, output),
            (
                self.template,
                self.view.rect(Button::Template).inset(px(10, dpi)),
            ),
            (
                self.prompt,
                self.view.rect(Button::Prompt).inset(px(10, dpi)),
            ),
            (self.query, query),
        ] {
            SetWindowPos(
                hwnd,
                null_mut(),
                a.x,
                a.y,
                a.w,
                a.h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        self.measure_scroll_page();
        if self.styled() {
            reader::measure(self.text);
        }
        if self.view.pretty && !self.view.editing {
            let dc = GetDC(self.panel);
            self.math.prepare(
                &Canvas { dc, dpi },
                output,
                || self.conversation.transcript(),
                &self.view.answer,
                self.reader,
            );
            ReleaseDC(self.panel, dc);
            self.math.offset = self.math.offset.min((self.math.height() - output.h).max(0));
        }
        self.visibility();
    }
    unsafe fn key_visibility(&self) {
        // The panel draws the empty or saved-key hint. The native edit
        // control never contains a stored credential.
        let show = self.view.editing
            && !self.view.answers
            && self.view.language_cursor.is_none()
            && (self.view.has_key || self.view.focus == Some(Button::Key));
        ShowWindow(self.key, if show { SW_SHOWNA } else { SW_HIDE });
        let template =
            self.view.editing && self.view.answers && self.view.language_cursor.is_none();
        ShowWindow(self.template, if template { SW_SHOWNA } else { SW_HIDE });
        ShowWindow(
            self.prompt,
            if !self.view.editing && self.view.composing {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
        let query =
            self.view.can_ask() && (self.view.focus == Some(Button::Query) || self.view.has_query);
        ShowWindow(self.query, if query { SW_SHOWNA } else { SW_HIDE });
    }
    unsafe fn visibility(&self) {
        let edit = self.view.editing;
        self.key_visibility();
        ShowWindow(
            self.text,
            if !edit && !self.view.pretty && self.view.has_output() {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
        redraw(self.panel);
    }
    unsafe fn show_panel(&mut self, anchor: Option<R>) {
        if IsIconic(self.panel) != 0 {
            ShowWindow(self.panel, SW_RESTORE);
        }
        if IsZoomed(self.panel) != 0 {
            ShowWindow(self.panel, SW_RESTORE);
        }
        self.view.maximized = None;
        self.view.resized = None;
        let p = mouse();
        let (x, y) = if let Some(a) = anchor {
            (a.x + a.w / 2, a.y + a.h / 2)
        } else {
            (p.x, p.y)
        };
        let (work, dpi) = capture::monitor(x, y);
        self.view.dpi = panel_dpi(dpi, work);
        let size = PANEL.scale(self.view.dpi);
        self.placement = anchor.map(|a| Placement::new(a, work));
        let rect = if let Some(place) = self.placement {
            let answer = place.initial(&self.view);
            self.view.resized = Some(r(0, 0, answer.w, answer.h));
            answer
        } else {
            size.shift(
                work.x + (work.w - size.w) / 2,
                work.y + (work.h - size.h) / 2,
            )
        };
        self.move_controls();
        SetWindowPos(
            self.panel,
            HWND_NOTOPMOST,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            SWP_SHOWWINDOW,
        );
        if GetDpiForWindow(self.panel) != self.icons.dpi {
            self.move_controls();
        }
        SetForegroundWindow(self.panel);
        SetFocus(self.panel);
        redraw(self.panel);
    }
    unsafe fn toggle_maximize(&mut self) {
        let command = if IsZoomed(self.panel) != 0 {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        ShowWindow(self.panel, command);
        // WM_SIZE is synchronous and may arrive during this state borrow.
        self.sync_size();
    }
    unsafe fn sync_size(&mut self) {
        self.tips.clear(self.panel);
        if IsIconic(self.panel) != 0 {
            return;
        }
        self.start_activity();
        let mut client = RECT::default();
        if GetClientRect(self.panel, &mut client) == 0 || client.right <= 0 || client.bottom <= 0 {
            return;
        }
        let size = r(0, 0, client.right, client.bottom);
        if IsZoomed(self.panel) != 0 {
            self.view.maximized = Some(size);
        } else {
            if self.view.maximized.is_none() && !self.view.editing && size != self.view.bounds() {
                // Windows can snap the window without a mouse sizing loop.
                self.placement = None;
            }
            self.view.maximized = None;
            if self.view.editing {
                self.fit_view();
            } else {
                self.view.resized = Some(size);
            }
        }
        self.view.hover = None;
        self.layout_answer();
    }

    // Settings retain their fixed form. Remember the answer size while the
    // user visits Settings, and start each new selection at the default size.
    unsafe fn fit_view(&self) {
        if self.view.maximized.is_some() || IsIconic(self.panel) != 0 {
            return;
        }
        let mut current = RECT::default();
        GetWindowRect(self.panel, &mut current);
        let size = self.view.bounds();
        if current.right - current.left != size.w || current.bottom - current.top != size.h {
            let (work, _) = capture::monitor(
                (current.left + current.right) / 2,
                (current.top + current.bottom) / 2,
            );
            let dest = size.shift(current.left, current.top).inside(work);
            SetWindowPos(
                self.panel,
                null_mut(),
                dest.x,
                dest.y,
                dest.w,
                dest.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    unsafe fn show_settings(&mut self) {
        self.tips.clear(self.panel);
        if self.screen.is_some() {
            self.end_overlay();
        }
        if IsIconic(self.panel) != 0 {
            ShowWindow(self.panel, SW_RESTORE);
            self.sync_size();
        }
        if self.view.editing && IsWindowVisible(self.panel) != 0 {
            SetForegroundWindow(self.panel);
            return;
        }
        self.view.reset_focus();
        self.view.editing = true;
        self.view.answers = false;
        self.view.draft = self.settings.clone();
        SetWindowTextW(self.template, wide(&self.settings.custom_prompt).as_ptr());
        self.load_provider(self.settings.provider);
        if self.registered.is_none() {
            self.view.error = KEY_CONFLICT.into();
        }
        if IsWindowVisible(self.panel) == 0 {
            self.show_panel(None);
        } else {
            self.fit_view();
            self.move_controls();
            SetFocus(self.panel);
        }
        if !self.view.saved_key {
            self.focus(Some(Button::Key));
        }
        redraw(self.panel);
    }
    unsafe fn load_provider(&mut self, provider: Provider) {
        let saved = match settings::key(provider) {
            Ok(key) => !key.is_empty(),
            Err(e) => {
                self.view.error = e.into();
                false
            }
        };
        self.view.draft.provider = provider;
        self.view.saved_key = saved;
        self.view.has_key = false;
        self.view.remove_key = false;
        self.view.groq_confirmed = provider == Provider::Groq && saved;
        SetWindowTextW(self.key, w!(""));
    }
    unsafe fn key_changed(&mut self) {
        let input = field_text(self.key);
        let value = input.trim();
        if let Some(provider) = Provider::detect(value) {
            if provider != self.view.draft.provider {
                // Only the newly pasted key can change on Save. Leave the
                // other credential untouched, including after Clear + paste.
                self.view.draft.provider = provider;
                self.view.saved_key = false;
                self.view.remove_key = false;
            }
        }
        self.view.has_key = !input.is_empty();
        self.view.groq_confirmed =
            self.view.draft.provider == Provider::Groq && self.view.saved_key && !self.view.has_key;
        self.view.error.clear();
        redraw(self.panel);
    }
    fn validate_key(&self, value: &str) -> Result<(), &'static str> {
        let provider = self.view.draft.provider;
        if (!value.is_empty() && Provider::detect(value) != Some(provider))
            || (value.is_empty() && self.view.has_key)
        {
            return Err(provider.key_hint());
        }
        if value.is_empty() && !self.view.saved_key {
            if self.view.needs_key {
                return Err("Enter a key to send this selection.");
            }
            return Ok(());
        }
        if provider == Provider::Groq && !self.view.groq_confirmed {
            return Err("Confirm the Groq Free plan to save.");
        }
        Ok(())
    }
    unsafe fn return_to_answer(&mut self) {
        let switching = self.view.editing;
        self.view.editing = false;
        self.view.draft = self.settings.clone();
        self.view.reset_focus();
        self.view.needs_key = false;
        SetWindowTextW(self.key, w!(""));
        if switching && self.placement.is_none() {
            self.fit_view();
        }
        SetFocus(self.panel);
        self.layout_answer();
        self.start_activity();
    }
    unsafe fn save(&mut self) -> Result<(), &'static str> {
        let key = field_text(self.key);
        let value = key.trim();
        self.validate_key(value)?;
        let draft = self.view.draft.clone();
        let replace = self.registered.is_none() || self.settings.shortcut != draft.shortcut;
        let new_id = if self.registered == Some(1) { 2 } else { 1 };
        if replace && !register(self.panel, new_id, draft.shortcut) {
            return Err(KEY_CONFLICT);
        }
        let result = draft.save().and_then(|_| {
            if !value.is_empty() || self.view.remove_key {
                settings::store_key(draft.provider, value)?;
            }
            Ok(())
        });
        if let Err(e) = result {
            if replace {
                UnregisterHotKey(self.panel, new_id);
            }
            let _ = self.settings.save();
            return Err(e);
        }
        if replace {
            if let Some(old) = self.registered.replace(new_id) {
                UnregisterHotKey(self.panel, old);
            }
        }
        self.settings = draft;
        self.view.saved_key = !value.is_empty() || self.view.saved_key;
        self.view.has_key = false;
        self.view.remove_key = false;
        SetWindowTextW(self.key, w!(""));
        self.tray(NIM_MODIFY);
        Ok(())
    }
    unsafe fn hide(&mut self) {
        self.tips.clear(self.panel);
        self.stop_activity();
        KillTimer(self.panel, feedback::COPY);
        ShowWindow(self.panel, SW_HIDE);
        SetWindowTextW(self.key, w!(""));
        SetWindowTextW(self.text, w!(""));
        self.job = None;
        self.crop = None;
        self.placement = None;
        self.clear_conversation();
        self.view = Panel::new(self.settings.clone());
        self.scroll = scroll::Scrollbar::default();
    }
    unsafe fn clear_conversation(&mut self) {
        self.conversation = Default::default();
        self.emphasis = Default::default();
        self.answer_start = 0;
        self.view.has_history = false;
        self.math = Default::default();
        self.view.has_query = false;
        self.view.composing = false;
        self.view.math_available = false;
        self.view.pretty = false;
        for hwnd in [self.prompt, self.query, self.template] {
            SetWindowTextW(hwnd, w!(""));
        }
    }
    unsafe fn start_capture(&mut self) {
        if self.screen.is_some() {
            self.cancel();
            return;
        }
        if self.view.language_cursor.is_some() {
            self.dismiss_languages();
        }
        self.previous = IsWindowVisible(self.panel) != 0;
        // Cover tray captures as well as the shortcut. A visible unsaved
        // provider selection must never send a new crop to the old provider.
        if self.previous && self.view.editing && self.pending_settings() {
            if IsIconic(self.panel) != 0 {
                ShowWindow(self.panel, SW_RESTORE);
            }
            self.view.error = "Save changes before capturing.".into();
            redraw(self.panel);
            return;
        }
        if self.previous {
            self.tips.clear(self.panel);
            ShowWindow(self.panel, SW_HIDE);
            DwmFlush();
        }
        self.view.recording = false;
        self.screen = Screen::grab();
        let Some(s) = &self.screen else {
            self.show_settings();
            self.view.error = "Capture failed. Try again on the normal desktop.".into();
            return;
        };
        let a = s.bounds;
        SetWindowPos(
            self.overlay,
            HWND_TOPMOST,
            a.x,
            a.y,
            a.w,
            a.h,
            SWP_SHOWWINDOW,
        );
        SetForegroundWindow(self.overlay);
        SetFocus(self.overlay);
        SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
        redraw(self.overlay);
    }
    fn pending_settings(&self) -> bool {
        self.view.draft != self.settings
            || self.view.has_key
            || self.view.remove_key
            || (self.view.saved_key
                && self.view.draft.provider == Provider::Groq
                && !self.view.groq_confirmed)
    }
    unsafe fn end_overlay(&mut self) {
        self.screen = None;
        ReleaseCapture();
        ShowWindow(self.overlay, SW_HIDE);
    }
    unsafe fn cancel(&mut self) {
        self.end_overlay();
        if self.previous {
            ShowWindow(self.panel, SW_SHOW);
            self.start_activity();
            SetForegroundWindow(self.panel);
            SetFocus(self.panel);
            redraw(self.panel);
        }
    }
    unsafe fn select_action(&mut self, action: Action) {
        let Some(s) = &self.screen else { return };
        let Some(a) = s.area.filter(|_| s.ready()) else {
            return;
        };
        let anchor = a.shift(s.bounds.x, s.bounds.y);
        let crop = s.crop();
        self.end_overlay();
        let Some(crop) = crop else {
            self.show_settings();
            self.view.error = "Could not prepare the image. Try a smaller area.".into();
            return;
        };
        self.job = None;
        self.clear_conversation();
        self.crop = Some(Arc::new(crop));
        self.view.action = Some(action);
        self.view.needs_key = false;
        self.view.result_provider = self.settings.provider;
        self.view.preview = false;
        self.view.text_only = None;
        self.view.answer.clear();
        self.view.failure.clear();
        self.view.busy = false;
        self.view.copy_result = None;
        self.view.editing = false;
        self.view.composing = action == Action::Custom;
        SetWindowTextW(self.text, w!(""));
        self.view.reset_focus();
        self.show_panel(Some(anchor));
        if self.view.composing {
            SetWindowTextW(self.prompt, wide(&self.settings.custom_prompt).as_ptr());
            self.focus(Some(Button::Prompt));
            SendMessageW(self.prompt, EM_SETSEL, 0, -1);
        } else {
            self.request();
        }
    }
    unsafe fn confirm_destination(&mut self, action: Action, provider: Provider) -> bool {
        if self.view.result_provider != provider {
            // A provider change can retry the selection, never export a conversation.
            let prompt = field_text(self.prompt);
            self.clear_conversation();
            self.view.answer.clear();
            self.view.failure.clear();
            self.view.preview = false;
            SetWindowTextW(self.text, w!(""));
            self.view.result_provider = provider;
            if action == Action::Custom {
                SetWindowTextW(self.prompt, wide(&prompt).as_ptr());
                self.view.composing = true;
                self.return_to_answer();
                self.focus(Some(Button::Prompt));
                return false;
            }
        }
        true
    }
    unsafe fn request(&mut self) {
        let (Some(action), Some(crop)) = (self.view.action, self.crop.clone()) else {
            return;
        };
        let provider = self.settings.provider;
        if !self.confirm_destination(action, provider) {
            return;
        }
        let key = if action == Action::Read {
            String::new()
        } else {
            settings::key(provider).unwrap_or_default()
        };
        if key.is_empty() && action != Action::Read {
            self.view.needs_key = true;
            self.view.failure =
                format!("Add your {} key in Settings, then retry.", provider.name());
            self.show_settings();
            return;
        }
        self.return_to_answer();
        self.view.result_provider = provider;
        self.view.failure.clear();
        self.view.answer.clear();
        self.view.busy = true;
        self.view.copy_result = None;
        self.view.preview = false;
        self.view.math_available = false;
        self.view.pretty = false;
        self.math = Default::default();
        self.prepare_transcript();
        self.job = match ai::start(
            self.panel as _,
            crop,
            ai::Task::new(action, &self.settings, &self.conversation),
            provider,
            key,
            self.view.text_only.clone(),
        ) {
            Ok(job) => Some(job),
            Err(e) => {
                self.view.failure = e;
                self.view.busy = false;
                None
            }
        };
        self.start_activity();
        self.layout_answer();
    }
    unsafe fn prepare_transcript(&mut self) {
        self.choose_output();
        SendMessageW(self.text, EM_SETREADONLY, 1, 0);
        let history = self.conversation.transcript();
        self.emphasis.begin(&history);
        self.answer_start = if self.styled() {
            SetWindowTextW(self.text, w!(""));
            if history.is_empty() {
                0
            } else {
                reader::append(
                    self.text,
                    &history,
                    0,
                    self.view.action == Some(Action::Solve),
                    &self.emphasis,
                    0,
                )
            }
        } else {
            SendMessageW(self.plain, EM_SETTABSTOPS, 0, 0);
            let history = history.replace('\r', "").replace('\n', "\r\n");
            SetWindowTextW(self.text, wide(&history).as_ptr());
            GetWindowTextLengthW(self.text) as usize
        };
        self.view.has_history = self.answer_start > 0;
        if self.answer_start > 0 {
            SendMessageW(
                self.text,
                EM_SETSEL,
                self.answer_start,
                self.answer_start as _,
            );
            SendMessageW(self.text, EM_SCROLLCARET, 0, 0);
        }
    }
    unsafe fn show_latest_answer(&self) {
        if self.answer_start == 0 || self.view.editing || self.view.pretty {
            return;
        }
        // Include the question above the reply only if the reply still fits.
        let line = SendMessageW(self.text, EM_LINEFROMCHAR, self.answer_start, 0);
        let first = SendMessageW(self.text, EM_GETFIRSTVISIBLELINE, 0, 0);
        let context = if self.scroll.page >= 4 { 2 } else { 0 };
        SendMessageW(self.text, EM_LINESCROLL, 0, (line - context).max(0) - first);
    }
    unsafe fn replies(&mut self) {
        let format = self.formats_answers();
        let Some(job) = &mut self.job else { return };
        let mut complete = false;
        let mut update = String::new();
        for event in job.events.try_iter() {
            match event {
                Event::Token(text) => update.push_str(&text),
                Event::Preview { text, reason } => {
                    self.view.preview = true;
                    self.view.failure = reason;
                    self.view.answer.clear();
                    update = text;
                    complete = true;
                }
                Event::Done => complete = true,
                Event::Error(e) => {
                    self.view.failure = e;
                    if let Some(text) = self
                        .view
                        .text_only
                        .as_ref()
                        .filter(|_| self.conversation.question.is_empty())
                    {
                        if self.view.answer.is_empty()
                            && update.is_empty()
                            && !job.display.pending()
                        {
                            update = text.clone();
                            self.view.preview = true;
                        }
                    }
                    complete = true;
                }
            }
        }
        if format && !self.view.preview {
            update = job.display.push(&update, complete);
            self.emphasis.extend(&mut job.display);
        }
        if update.is_empty() && !complete {
            return;
        }
        let first = self.view.answer.is_empty();
        let formulas = if complete && self.view.failure.is_empty() {
            std::mem::take(&mut job.display.formulas)
        } else {
            Vec::new()
        };
        if self.view.preview {
            self.choose_output();
            SetWindowTextW(self.text, w!(""));
            SendMessageW(self.text, EM_SETREADONLY, 0, 0);
        }
        if !update.is_empty() {
            if self.view.preview || self.view.action == Some(Action::Read) {
                reader::table_tabs(self.plain, &update, self.view.dpi);
            }
            self.append(&update);
        }
        if !formulas.is_empty() {
            self.math = Default::default();
            self.math.formulas = formulas;
            self.math
                .formulas
                .retain_mut(|f| f.standalone(&self.view.answer));
            self.view.math_available = !self.math.formulas.is_empty();
            // Avoid taking a selection or scroll position away from an active reader.
            let (from, to) = selection_range(self.text);
            self.view.pretty = self.view.math_available
                && from == to as usize
                && (self.answer_start > 0
                    || SendMessageW(self.text, EM_GETFIRSTVISIBLELINE, 0, 0) == 0);
        }
        if complete {
            self.view.busy = false;
            self.tips.clear(self.panel);
            self.stop_activity();
            self.job = None;
        }
        if complete || first {
            self.layout_answer();
            if self.view.has_history
                && selection_range(self.text) == (self.answer_start, self.answer_start as _)
            {
                self.show_latest_answer();
            }
            redraw(self.panel);
        } else {
            self.fit_answer();
        }
    }
    unsafe fn append(&mut self, update: &str) {
        // Append just the new characters. Preserve selection and scroll even
        // when the reader is already partway through a long response.
        let old_len = self.view.answer.len();
        self.view.answer.push_str(update);
        if self.view.copy_result == Some(true) {
            self.view.copy_result = None;
            redraw(self.panel);
        }
        if self.styled() {
            reader::append(
                self.text,
                &self.view.answer,
                old_len,
                self.view.action == Some(Action::Solve),
                &self.emphasis,
                self.emphasis.answer_byte,
            );
        } else {
            self.append_plain(update);
        }
        if self.view.editing || self.view.pretty {
            ShowWindow(self.text, SW_HIDE);
        }
        redraw(self.text);
        self.invalidate_scroll();
    }
    unsafe fn append_plain(&self, update: &str) {
        let (start, end) = selection_range(self.text);
        let first_line = SendMessageW(self.text, EM_GETFIRSTVISIBLELINE, 0, 0);
        let out = update.replace(['\r', '\0'], "").replace('\n', "\r\n");
        SendMessageW(self.text, WM_SETREDRAW, 0, 0);
        SendMessageW(
            self.text,
            EM_SETSEL,
            GetWindowTextLengthW(self.text) as usize,
            -1,
        );
        SendMessageW(self.text, EM_REPLACESEL, 0, wide(&out).as_ptr() as _);
        SendMessageW(self.text, EM_SETSEL, start, end);
        let now = SendMessageW(self.text, EM_GETFIRSTVISIBLELINE, 0, 0);
        SendMessageW(self.text, EM_LINESCROLL, 0, first_line - now);
        SendMessageW(self.text, WM_SETREDRAW, 1, 0);
    }
}

impl App {
    unsafe fn focus(&mut self, b: Option<Button>) {
        self.view.focus = b;
        self.key_visibility();
        let target = match b {
            Some(Button::Key) => self.key,
            Some(Button::Text) => self.text,
            Some(Button::Template) => self.template,
            Some(Button::Prompt) => self.prompt,
            Some(Button::Query) => self.query,
            _ => self.panel,
        };
        SetFocus(target);
        redraw(self.panel);
    }
    unsafe fn dismiss_languages(&mut self) {
        self.view.language_cursor = None;
        self.view.pressed = None;
        self.view.hover = None;
        self.key_visibility();
        redraw(self.panel);
    }
    unsafe fn action(&mut self, b: Button) {
        use Button::*;
        self.tips.clear(self.panel);
        self.view.recording = false;
        self.view.error.clear();
        match b {
            General | Answers => {
                self.view.answers = b == Answers;
                self.focus(Some(b));
            }
            ChooseLength(length) => {
                self.view.draft.length = length;
                self.focus(Some(b));
            }
            MathMode => {
                self.view.pretty = !self.view.pretty;
                self.focus(Some(MathMode));
                self.layout_answer();
                self.show_latest_answer();
            }
            SendPrompt => {
                if self.view.composing {
                    let prompt = field_text(self.prompt);
                    if prompt.trim().is_empty() {
                        self.view.error = "Enter a prompt.".into();
                        self.focus(Some(Prompt));
                    } else {
                        self.conversation.custom = prompt.trim().into();
                        self.view.composing = false;
                        self.view.result_provider = self.settings.provider;
                        self.request();
                    }
                }
            }
            Send => {
                if self.view.can_ask() && !self.view.busy && self.job.is_none() {
                    let question = field_text(self.query);
                    if !question.trim().is_empty() {
                        // Keep this window fixed for the entire conversation.
                        self.placement = None;
                        self.conversation
                            .ask(question.trim().into(), &self.view.answer);
                        self.view.has_query = false;
                        SetWindowTextW(self.query, w!(""));
                        self.request();
                    }
                }
            }
            Close => self.hide(),
            Minimize => {
                ShowWindow(self.panel, SW_MINIMIZE);
            }
            Maximize => self.toggle_maximize(),
            Return => self.return_to_answer(),
            Record => {
                self.view.recording = true;
                self.focus(Some(Record));
            }
            Language => {
                self.view.language_cursor = Some(self.view.language_index());
                self.focus(Some(Language));
            }
            LanguageItem(index) => {
                if self.view.answers {
                    self.view.draft.translate_to = index;
                } else {
                    self.view.draft.language = index;
                }
                self.dismiss_languages();
                self.focus(Some(Language));
            }
            SelectProvider(provider) => {
                if self.view.draft.provider != provider {
                    self.load_provider(provider);
                }
                self.focus(Some(if self.view.keyboard_focus || self.view.saved_key {
                    b
                } else {
                    Key
                }));
            }
            FreePlan => self.view.groq_confirmed = !self.view.groq_confirmed,
            Privacy => {
                if ShellExecuteW(
                    self.panel,
                    w!("open"),
                    w!("https://openrouter.ai/settings/privacy"),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
                    <= 32
                {
                    self.view.failure =
                        "Visit openrouter.ai/settings/privacy in your browser.".into();
                }
            }
            SendText => {
                if self.view.preview && self.job.is_none() {
                    let text = field_text(self.text);
                    if text.trim().is_empty() {
                        self.view.failure = "Enter some text first, or retry the image.".into();
                    } else {
                        self.view.text_only = Some(text);
                        self.request();
                    }
                }
            }
            GetKey => {
                let (url, fallback) = match self.view.draft.provider {
                    Provider::OpenRouter => (
                        w!("https://openrouter.ai/settings/keys"),
                        "Visit openrouter.ai/settings/keys in your browser.",
                    ),
                    Provider::Groq => (
                        w!("https://console.groq.com/keys"),
                        "Visit console.groq.com/keys in your browser.",
                    ),
                };
                if ShellExecuteW(self.panel, w!("open"), url, null(), null(), SW_SHOWNORMAL)
                    as isize
                    <= 32
                {
                    self.view.error = fallback.into();
                }
            }
            Key | Text | Template | Prompt | Query => self.focus(Some(b)),
            Clear => {
                SetWindowTextW(self.key, w!(""));
                if self.view.has_key {
                    // Discarding a typed replacement keeps the saved key.
                    self.view.has_key = false;
                } else if self.view.saved_key {
                    self.view.remove_key = true;
                    self.view.saved_key = false;
                }
                self.view.groq_confirmed =
                    self.view.saved_key && self.view.draft.provider == Provider::Groq;
                self.focus(if self.view.remove_key {
                    Some(UndoKey)
                } else if self.view.saved_key {
                    None
                } else {
                    Some(Key)
                });
            }
            UndoKey => {
                if self.view.remove_key && !self.view.has_key {
                    self.view.remove_key = false;
                    self.view.saved_key = true;
                    self.view.groq_confirmed = self.view.draft.provider == Provider::Groq;
                    self.focus(Some(Clear));
                }
            }
            Save => match self.save() {
                Ok(()) if self.view.needs_key => self.request(),
                Ok(()) if self.view.action.is_some() => self.return_to_answer(),
                Ok(()) => self.hide(),
                Err(e) => self.view.error = e.into(),
            },
            New => {
                if self.view.editing && !self.view.needs_key {
                    if let Err(e) = self.save() {
                        self.view.error = e.into();
                        redraw(self.panel);
                        return;
                    }
                }
                self.start_capture();
            }
            Settings => self.show_settings(),
            Copy => {
                if !self.view.answer.is_empty() && !self.view.preview {
                    let success = feedback::copy_answer(self.panel, &self.view.answer);
                    self.view.copy_result = Some(success);
                    SetTimer(
                        self.panel,
                        feedback::COPY,
                        if success { 1500 } else { 2800 },
                        None,
                    );
                }
            }
            Run => {
                if let Some(mut job) = self.job.take() {
                    let tail = job.display.push("", true);
                    self.emphasis.extend(&mut job.display);
                    if !tail.is_empty() {
                        self.append(&tail);
                    }
                    self.view.busy = false;
                    self.stop_activity();
                    self.view.failure = "Stopped. Retry for a new answer.".into();
                    self.layout_answer();
                } else {
                    if self.view.preview {
                        self.view.text_only = None;
                    }
                    self.request();
                }
            }
        }
        redraw(self.panel);
    }

    unsafe fn keyboard(&mut self, vk: u16) -> bool {
        if let Some(s) = &mut self.screen {
            match vk {
                VK_ESCAPE => self.cancel(),
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_TAB if s.ready() => {
                    let back = matches!(vk, VK_LEFT | VK_UP)
                        || (vk == VK_TAB && GetKeyState(VK_SHIFT as i32) < 0);
                    s.step(back, matches!(vk, VK_UP | VK_DOWN));
                    redraw(self.overlay);
                }
                VK_RETURN | VK_SPACE if s.ready() => {
                    let id = s.selected.unwrap_or(0);
                    self.select_action(ACTIONS[id]);
                }
                key if s.ready() && (0x31..0x31 + ACTIONS.len() as u16).contains(&key) => {
                    self.select_action(ACTIONS[(key - 0x31) as usize])
                }
                _ => return false,
            }
            return true;
        }
        if IsWindowVisible(self.panel) == 0 {
            return false;
        }
        self.tips.clear(self.panel);
        if matches!(vk, VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            self.view.hover = None;
            self.view.keyboard_focus = true;
        }
        let down = |key: u16| GetKeyState(key as i32) < 0;
        if let Some(at) = self.view.language_cursor {
            let n = LANGUAGES.len();
            match vk {
                VK_ESCAPE | VK_TAB => self.dismiss_languages(),
                VK_UP => self.view.language_cursor = Some((at + n - 1) % n),
                VK_DOWN => self.view.language_cursor = Some((at + 1) % n),
                VK_HOME => self.view.language_cursor = Some(0),
                VK_END => self.view.language_cursor = Some(n - 1),
                VK_RETURN | VK_SPACE => self.action(Button::LanguageItem(at)),
                _ => return false,
            }
            redraw(self.panel);
            return true;
        }
        if self.view.recording {
            if vk == VK_ESCAPE {
                self.view.recording = false;
                self.view.error.clear();
            } else if !matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN) {
                let mut modifiers = 0;
                for (k, flag) in [
                    (VK_CONTROL, MOD_CONTROL),
                    (VK_SHIFT, MOD_SHIFT),
                    (VK_MENU, MOD_ALT),
                    (VK_LWIN, MOD_WIN),
                    (VK_RWIN, MOD_WIN),
                ] {
                    if down(k) {
                        modifiers |= flag;
                    }
                }
                let next = Shortcut {
                    modifiers,
                    key: vk as u32,
                };
                if next.usable() {
                    self.view.draft.shortcut = next;
                    self.view.recording = false;
                    self.view.error.clear();
                } else {
                    self.view.error = "Try Ctrl + Shift + S or a function key such as F8.".into();
                }
            }
            redraw(self.panel);
            return true;
        }
        match vk {
            VK_LEFT | VK_RIGHT if self.view.editing => {
                use Button::*;
                match self.view.focus {
                    Some(General | Answers) => {
                        self.action(if self.view.answers { General } else { Answers })
                    }
                    Some(ChooseLength(current)) => {
                        let items = settings::Length::ALL;
                        let step = if vk == VK_LEFT { items.len() - 1 } else { 1 };
                        self.action(ChooseLength(items[(current as usize + step) % items.len()]));
                    }
                    Some(SelectProvider(_)) => {
                        // Arrow navigation must not discard an unsaved replacement key.
                        self.focus(Some(SelectProvider(if vk == VK_LEFT {
                            Provider::OpenRouter
                        } else {
                            Provider::Groq
                        })));
                    }
                    _ => return false,
                }
            }
            VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN | VK_HOME | VK_END
                if self.view.pretty && !self.view.editing && GetFocus() != self.query =>
            {
                let page = self.view.answer_rect().h;
                let delta = match vk {
                    VK_HOME => -self.math.offset,
                    VK_END => self.math.height(),
                    VK_UP => -px(26, self.view.dpi),
                    VK_DOWN => px(26, self.view.dpi),
                    VK_PRIOR => -page,
                    _ => page,
                };
                self.scroll_math(self.math.offset + delta);
            }
            VK_ESCAPE => {
                if self.view.editing && self.view.action.is_some() {
                    self.return_to_answer();
                } else {
                    self.hide();
                }
            }
            VK_TAB => {
                let items = self.view.buttons();
                let back = down(VK_SHIFT);
                let at = items.iter().position(|b| Some(*b) == self.view.focus);
                let next = match at {
                    Some(i) if back => (i + items.len() - 1) % items.len(),
                    Some(i) => (i + 1) % items.len(),
                    None if back => items.len() - 1,
                    None => 0,
                };
                self.focus(Some(items[next]));
            }
            VK_RETURN if self.view.focus == Some(Button::Query) => self.action(Button::Send),
            VK_RETURN if self.view.focus == Some(Button::Prompt) && down(VK_CONTROL) => {
                self.action(Button::SendPrompt)
            }
            VK_RETURN | VK_SPACE
                if matches!(
                    self.view.focus,
                    Some(Button::Query | Button::Prompt | Button::Template)
                ) =>
            {
                return false
            }
            VK_RETURN | VK_SPACE => {
                if let Some(b) = self
                    .view
                    .focus
                    .filter(|v| !matches!(v, Button::Key | Button::Text))
                {
                    self.action(b);
                } else if vk == VK_RETURN && self.view.editing {
                    self.action(Button::Save);
                } else {
                    return false;
                }
            }
            0x41 if down(VK_CONTROL)
                && matches!(
                    self.view.focus,
                    Some(
                        Button::Key
                            | Button::Text
                            | Button::Query
                            | Button::Template
                            | Button::Prompt
                    )
                ) =>
            {
                SendMessageW(GetFocus(), EM_SETSEL, 0, -1);
            }
            0x43 if down(VK_CONTROL)
                && !self.view.editing
                && !self.view.composing
                && GetFocus() != self.query
                && !self.view.preview
                && (GetFocus() != self.text || {
                    let (start, end) = selection_range(self.text);
                    start == end as usize
                }) =>
            {
                self.action(Button::Copy)
            }
            0x52 if down(VK_CONTROL)
                && !self.view.editing
                && !self.view.composing
                && !self.view.busy =>
            {
                self.action(Button::Run)
            }
            _ => return false,
        }
        true
    }

    unsafe fn paint(&self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        if hwnd == self.overlay {
            if let Some(s) = &self.screen {
                s.draw(dc, ps.rcPaint);
            }
        } else if self.scroll_dirty_only(ps.rcPaint) {
            let c = Canvas {
                dc,
                dpi: self.view.dpi,
            };
            c.fill(
                self.view.scroll_gutter(),
                if self.view.preview { INPUT } else { BG },
            );
            self.draw_scroll(&c);
        } else if !self.paint_activity(dc, ps.rcPaint) {
            let a = self.view.bounds();
            if let Some(buf) = Buffer::new(dc, a.w, a.h) {
                let c = Canvas {
                    dc: buf.dc,
                    dpi: self.view.dpi,
                };
                self.view.draw(&c);
                if self.view.pretty && !self.view.editing {
                    self.math.draw(&c, self.view.answer_rect());
                }
                self.draw_scroll(&c);
                BitBlt(dc, 0, 0, a.w, a.h, buf.dc, 0, 0, SRCCOPY);
            }
        }
        EndPaint(hwnd, &ps);
    }

    unsafe fn overlay_message(&mut self, msg: u32, x: i32, y: i32) -> Option<LRESULT> {
        let s = self.screen.as_mut()?;
        match msg {
            WM_RBUTTONDOWN | WM_CLOSE | WM_DISPLAYCHANGE | WM_CANCELMODE => self.cancel(),
            WM_SETCURSOR => {
                let cursor = if s.selected.is_some() {
                    IDC_HAND
                } else {
                    IDC_CROSS
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                return Some(1);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                s.pressed = s.hit(x, y);
                s.selected = s.pressed;
                if s.pressed.is_none() {
                    s.begin(x, y);
                    redraw(self.overlay);
                } else {
                    InvalidateRect(self.overlay, &s.menu().rect(), 0);
                }
                SetCapture(self.overlay);
            }
            WM_MOUSEMOVE => {
                let menu = s.ready();
                if s.dragging() {
                    s.invalidate_selection(self.overlay);
                }
                if s.motion(x, y) {
                    if menu {
                        InvalidateRect(self.overlay, &s.menu().rect(), 0);
                        SetCursor(LoadCursorW(
                            null_mut(),
                            if s.selected.is_some() {
                                IDC_HAND
                            } else {
                                IDC_CROSS
                            },
                        ));
                    } else {
                        s.invalidate_selection(self.overlay);
                    }
                }
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                if let Some(id) = s.pressed.take() {
                    if s.hit(x, y) == Some(id) {
                        self.select_action(ACTIONS[id]);
                    } else {
                        InvalidateRect(self.overlay, &s.menu().rect(), 0);
                    }
                } else {
                    s.release(x, y);
                    redraw(self.overlay);
                }
            }
            _ => return None,
        }
        Some(0)
    }
    unsafe fn message(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        if msg == WM_PAINT {
            self.paint(hwnd);
            return Some(0);
        }
        if msg == WM_ACTIVATEAPP && wp == 0 {
            self.tips.clear(self.panel);
            if self.view.language_cursor.is_some() {
                self.dismiss_languages();
            }
        }
        if msg == WM_ACTIVATEAPP && wp == 0 && self.screen.is_some() {
            self.end_overlay();
            if self.previous {
                ShowWindow(self.panel, SW_SHOWNA);
                self.start_activity();
            }
            return None;
        }
        if hwnd == self.overlay {
            return self.overlay_message(msg, x, y);
        }
        if self.scroll_message(msg, wp, x, y) {
            return Some(0);
        }
        match msg {
            WM_CLOSE => self.hide(),
            WM_MOVING | WM_SIZING => {
                self.placement = None;
                return None;
            }
            WM_SIZE if wp != SIZE_MINIMIZED as usize => self.sync_size(),
            WM_SETTINGCHANGE if wp == SPI_GETCLIENTAREAANIMATION as usize => self.start_activity(),
            WM_NCHITTEST => {
                let mut p = POINT { x, y };
                if ScreenToClient(hwnd, &mut p) != 0
                    && self.view.bounds().has(p.x, p.y)
                    && self.view.language_cursor.is_none()
                {
                    if !self.view.editing && self.view.maximized.is_none() {
                        if let Some(edge) = resize_hit(self.view.bounds(), p, self.view.dpi) {
                            return Some(edge as _);
                        }
                    }
                    if p.y < px(TITLE_HEIGHT, self.view.dpi) && self.view.hit(p.x, p.y).is_none() {
                        return Some(HTCAPTION as _);
                    }
                }
                return Some(HTCLIENT as _);
            }
            WM_SYSCOMMAND if self.view.editing && wp as u32 & 0xfff0 == SC_SIZE => return Some(0),
            WM_NCLBUTTONDBLCLK if wp == HTCAPTION as usize => self.toggle_maximize(),
            WM_QUERYENDSESSION => return Some(1),
            WM_ENDSESSION if wp != 0 => PostQuitMessage(0),
            WM_HOTKEY if self.registered == Some(wp as i32) => {
                if self.view.recording {
                    self.view.recording = false;
                    redraw(self.panel);
                } else {
                    self.start_capture();
                }
            }
            TRAY => match lp as u32 {
                WM_LBUTTONUP => self.show_settings(),
                WM_RBUTTONUP => self.tray_menu(),
                _ => {}
            },
            REPLY => self.replies(),
            SHOW_SETTINGS => self.show_settings(),
            CAPTURE => self.start_capture(),
            WM_TIMER if wp == feedback::COPY => {
                KillTimer(self.panel, feedback::COPY);
                self.view.copy_result = None;
                if self.view.hover == Some(Button::Copy) {
                    self.tips.clear(hwnd);
                }
                redraw(self.panel);
            }
            WM_TIMER if wp == feedback::ACTIVITY => self.tick_activity(),
            WM_DPICHANGED => {
                let target = *(lp as *const RECT);
                let (work, _) = capture::monitor(
                    (target.left + target.right) / 2,
                    (target.top + target.bottom) / 2,
                );
                let old_dpi = self.view.dpi;
                self.view.dpi = panel_dpi(wp as u16 as u32, work);
                let min = self.view.minimum();
                if let Some(size) = &mut self.view.resized {
                    let scale =
                        |n| (n * self.view.dpi as i32 + old_dpi as i32 / 2) / old_dpi as i32;
                    size.w = scale(size.w).max(min.w).min(work.w);
                    size.h = scale(size.h).max(min.h).min(work.h);
                }
                let dest = if IsZoomed(hwnd) != 0 {
                    work
                } else {
                    self.view
                        .bounds()
                        .shift(target.left, target.top)
                        .inside(work)
                };
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    dest.x,
                    dest.y,
                    dest.w,
                    dest.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.sync_size();
            }
            WM_COMMAND => {
                let child = lp as HWND;
                if (wp >> 16) as u32 == EN_CHANGE
                    && [self.template, self.prompt, self.query, self.key].contains(&child)
                {
                    // The first edit must erase the entire cue, including its tail.
                    redraw(child);
                }
                match (wp >> 16) as u32 {
                    EN_SETFOCUS => {
                        self.view.focus = Some(if child == self.key {
                            Button::Key
                        } else if child == self.template {
                            Button::Template
                        } else if child == self.prompt {
                            Button::Prompt
                        } else if child == self.query {
                            Button::Query
                        } else {
                            Button::Text
                        });
                        self.view.recording = false;
                        self.key_visibility();
                        redraw(hwnd);
                    }
                    EN_CHANGE if child == self.key => {
                        self.key_changed();
                    }
                    EN_CHANGE if child == self.template => {
                        self.view.draft.custom_prompt = field_text(child);
                    }
                    EN_CHANGE if child == self.query => {
                        self.view.has_query = !field_text(child).trim().is_empty();
                        redraw(hwnd);
                    }
                    EN_CHANGE if child == self.prompt && !self.view.error.is_empty() => {
                        self.view.error.clear();
                        redraw(hwnd);
                    }
                    EN_VSCROLL | EN_CHANGE if child == self.text => self.invalidate_scroll(),
                    _ => {}
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let hit = self.view.hit(x, y);
                self.tips.clear(hwnd);
                self.view.keyboard_focus = false;
                if self.view.language_cursor.is_some() && hit.is_none() {
                    self.dismiss_languages();
                    return Some(0);
                }
                self.view.recording = false;
                self.focus(None);
                if hit.is_some() {
                    self.view.hover = hit;
                    self.view.pressed = hit;
                    SetCapture(hwnd);
                }
                redraw(hwnd);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                if let Some(b) = self.view.pressed.take() {
                    if self.view.hit(x, y) == Some(b) {
                        self.action(b);
                    }
                }
                redraw(hwnd);
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if self.view.pressed.take().is_some() {
                    redraw(hwnd);
                }
                return None;
            }
            WM_MOUSEMOVE => {
                let hit = self.view.hit(x, y);
                self.tips.hover(hwnd, &self.view, hit, wp, lp);
                if let Some(Button::LanguageItem(i)) = hit {
                    self.view.language_cursor = Some(i);
                }
                if self.view.hover != hit {
                    self.view.hover = hit;
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        ..Default::default()
                    };
                    TrackMouseEvent(&mut t);
                    redraw(hwnd);
                }
            }
            WM_SETCURSOR if lp as u16 as u32 == HTCLIENT && wp == hwnd as usize => {
                let mut point = mouse();
                ScreenToClient(hwnd, &mut point);
                let cursor = match self.view.hit(point.x, point.y) {
                    Some(
                        Button::Key
                        | Button::Prompt
                        | Button::Query
                        | Button::Template
                        | Button::Text,
                    ) => IDC_IBEAM,
                    Some(b) if !b.is_caption() => IDC_HAND,
                    _ => return None,
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                return Some(1);
            }
            WM_MOUSELEAVE => {
                self.tips.clear(hwnd);
                self.view.hover = None;
                redraw(hwnd);
            }
            _ if msg == self.taskbar && msg != 0 => {
                self.tray(NIM_ADD);
            }
            _ => return None,
        }
        Some(0)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            self.job = None;
            if let Some(id) = self.registered {
                UnregisterHotKey(self.panel, id);
            }
            self.tray(NIM_DELETE);
            DestroyWindow(self.overlay);
            DestroyWindow(self.panel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::MIN_ANSWER;

    unsafe fn check_frame(hwnd: HWND, buf: &Buffer, maximized: bool) {
        // A custom window region would cut away painted corner pixels.
        assert_eq!(GetWindowRgnBox(hwnd, &mut RECT::default()), 0);
        let edge = bgr(if maximized { BG } else { OUTLINE });
        for x in [0, buf.width - 1] {
            for y in [0, buf.height - 1] {
                let (dx, dy) = (if x == 0 { 1 } else { -1 }, if y == 0 { 1 } else { -1 });
                assert_eq!(GetPixel(buf.dc, x, y), edge);
                assert_eq!(GetPixel(buf.dc, x + dx, y), edge);
                assert_eq!(GetPixel(buf.dc, x, y + dy), edge);
                assert_eq!(GetPixel(buf.dc, x + dx, y + dy), bgr(BG));
            }
        }
    }

    #[test]
    fn restored_panel_fits_the_work_area() {
        let work = r(0, 0, 1920, 1080);
        assert_eq!(panel_dpi(96, work), 96);
        assert_eq!(panel_dpi(144, work), 144);
        let small = r(0, 0, 640, 500);
        let actual = PANEL.scale(panel_dpi(144, small));
        assert!(actual.w <= small.w && actual.h <= small.h);
    }

    unsafe fn check_symbol(dc: HDC, area: R, background: u32) {
        // The two arcs and center must survive resampling, even at 16 px.
        let check = |x, y, color| {
            let at = (area.x + area.w * x / 100, area.y + area.h * y / 100);
            let pixel = GetPixel(dc, at.0, at.1);
            let expected = bgr(color);
            for (a, b) in pixel.to_le_bytes().into_iter().zip(expected.to_le_bytes()) {
                assert!(
                    a.abs_diff(b) <= 20,
                    "{area:?} at {at:?}: {pixel:#x} vs {expected:#x}"
                );
            }
        };
        check(42, 24, 0xd0d6df);
        check(50, 34, 0x090d16);
        check(50, 50, 0xd0d6df);
        check(58, 76, 0x305395);
        assert_eq!(GetPixel(dc, area.x, area.y), bgr(background));
    }

    #[test]
    fn native_centering_shell_icons() {
        unsafe {
            let dc = GetDC(null_mut());
            let bitmap = Buffer::new(dc, 256, 256).unwrap();
            ReleaseDC(null_mut(), dc);
            let canvas = Canvas {
                dc: bitmap.dc,
                dpi: 96,
            };
            // Enumerate every directory entry so a newly added size is tested
            // even if Windows can synthesize it from another resource.
            let ico = include_bytes!("../assets/ssai.ico");
            let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
            let sizes: Vec<_> = ico[6..6 + count * 16]
                .as_chunks::<16>()
                .0
                .iter()
                .map(|entry| {
                    assert_eq!(entry[0], entry[1]);
                    if entry[0] == 0 {
                        256
                    } else {
                        i32::from(entry[0])
                    }
                })
                .collect();
            for dpi in [96, 120, 144, 168, 192] {
                for side in [16, 24] {
                    assert!(
                        sizes.contains(&px(side, dpi)),
                        "Missing {side} at {dpi} DPI"
                    );
                }
            }
            for size in sizes {
                let icon = LoadImageW(
                    GetModuleHandleW(null()),
                    1usize as _,
                    IMAGE_ICON,
                    size,
                    size,
                    LR_DEFAULTCOLOR,
                );
                assert!(!icon.is_null(), "Missing {size}px icon");
                for background in [BG, INK] {
                    canvas.fill(r(0, 0, size, size), background);
                    assert_ne!(
                        DrawIconEx(canvas.dc, 0, 0, icon, size, size, 0, null_mut(), DI_NORMAL),
                        0
                    );
                    if background == BG {
                        crate::panel::centering::mark(
                            &canvas,
                            r(0, 0, size, size),
                            size <= 48,
                            &format!("Windows {size}px"),
                        );
                    }
                    if size <= 48 {
                        // Small shell assets have a wider, higher-contrast mark.
                        let rgb = |x, y| {
                            GetPixel(canvas.dc, size * x / 100, size * y / 100).to_le_bytes()
                        };
                        assert_eq!(GetPixel(canvas.dc, 0, 0), bgr(background));
                        assert!(rgb(50, 50)[0] >= 210, "{size}px center");
                        assert!(rgb(26, 25)[0] >= 180, "{size}px arc width");
                        let [red, green, blue, _] = rgb(58, 76);
                        assert!(
                            red < green && green < blue && blue >= 170,
                            "{size}px lower arc"
                        );
                    } else {
                        check_symbol(canvas.dc, r(0, 0, size, size), background);
                    }
                }
                DestroyIcon(icon);
            }
        }
    }

    unsafe fn render_answer(app: &mut App, dc: HDC, name: &str) {
        app.move_controls();
        let dpi = app.view.dpi;
        let a = app.view.bounds();
        let buf = Buffer::new(dc, a.w, a.h).unwrap();
        let canvas = Canvas { dc: buf.dc, dpi };
        app.view.draw(&canvas);
        check_frame(app.panel, &buf, app.view.maximized.is_some());
        app.draw_scroll(&canvas);
        if app.view.pretty && !app.view.editing {
            app.math.draw(&canvas, app.view.answer_rect());
        } else if app.view.has_output() && !app.view.editing {
            if !app.styled() {
                let mut font = LOGFONTW::default();
                let handle = SendMessageW(app.text, WM_GETFONT, 0, 0);
                assert_ne!(
                    GetObjectW(
                        handle as _,
                        size_of::<LOGFONTW>() as _,
                        (&mut font as *mut LOGFONTW).cast()
                    ),
                    0
                );
                assert_eq!((font.lfHeight, font.lfWeight), (-px(17, dpi), 400));
            }
            SaveDC(buf.dc);
            let output = app.view.answer_rect();
            SetViewportOrgEx(buf.dc, output.x, output.y, null_mut());
            SendMessageW(
                app.text,
                WM_PRINTCLIENT,
                buf.dc as _,
                (PRF_CLIENT | PRF_ERASEBKGND) as _,
            );
            RestoreDC(buf.dc, -1);
        }
        for edit in [app.template, app.prompt, app.query] {
            if GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                let mut pos = RECT::default();
                GetWindowRect(edit, &mut pos);
                let mut origin = POINT {
                    x: pos.left,
                    y: pos.top,
                };
                ScreenToClient(app.panel, &mut origin);
                let field = Buffer::new(dc, pos.right - pos.left, pos.bottom - pos.top).unwrap();
                let area = r(0, 0, field.width, field.height);
                Canvas { dc: field.dc, dpi }.fill(area, INPUT);
                SendMessageW(
                    edit,
                    WM_PRINTCLIENT,
                    field.dc as _,
                    (PRF_CLIENT | PRF_ERASEBKGND) as _,
                );
                if edit == app.query && !field_text(edit).is_empty() {
                    let pos = SendMessageW(edit, EM_POSFROMCHAR, 0, 0);
                    let first = SendMessageW(edit, EM_GETFIRSTVISIBLELINE, 0, 0);
                    assert!(
                        field.rgb().unwrap().iter().any(|&b| b > 200),
                        "Query text is missing at {pos:#x} (first visible: {first}, size {area:?})"
                    );
                }
                BitBlt(
                    buf.dc,
                    origin.x,
                    origin.y,
                    field.width,
                    field.height,
                    field.dc,
                    0,
                    0,
                    SRCCOPY,
                );
            }
        }
        snapshot(&buf, name);
    }

    unsafe fn check_style(app: &App, needle: &str, size: i32, bold: bool, color: u32) {
        use crate::answer::rich_units;
        use windows::Win32::UI::Controls::RichEdit as re;

        let sample = field_text(app.text);
        let at = rich_units(&sample[..sample.find(needle).unwrap()]);
        let (start, end) = selection_range(app.text);
        SendMessageW(app.text, EM_SETSEL, at, (at + rich_units(needle)) as _);
        let mut font = re::CHARFORMATW {
            cbSize: size_of::<re::CHARFORMATW>() as _,
            ..Default::default()
        };
        SendMessageW(
            app.text,
            re::EM_GETCHARFORMAT,
            re::SCF_SELECTION as _,
            (&mut font as *mut _) as _,
        );
        assert!(
            font.dwMask.contains(re::CFM_BOLD),
            "mixed weights: {needle}"
        );
        assert_eq!(font.yHeight, size * 15, "{needle}");
        assert_eq!(font.dwEffects.contains(re::CFE_BOLD), bold, "{needle}");
        assert_eq!(font.crTextColor.0, bgr(color), "{needle}");
        SendMessageW(app.text, EM_SETSEL, start, end);
    }

    unsafe fn window_bounds(hwnd: HWND) -> R {
        let mut a = RECT::default();
        assert_ne!(GetWindowRect(hwnd, &mut a), 0);
        r(a.left, a.top, a.right - a.left, a.bottom - a.top)
    }

    fn side_placement() -> Placement {
        Placement::new(r(-1500, 100, 500, 460), r(-1600, 0, 1600, 900))
    }

    unsafe fn check_placement(app: &mut App, dc: HDC) {
        // Run the real controls offscreen with a wide selection near the bottom.
        let begin = |app: &mut App, action, dpi| {
            app.hide();
            app.view.dpi = dpi;
            app.view.editing = false;
            app.view.action = Some(action);
            app.view.busy = true;
            let work = r(-1600, 0, 1600, 600).scale(dpi);
            let area = r(-1500, 440, 1400, 100).scale(dpi);
            app.placement = Some(Placement::new(area, work));
            app.prepare_transcript();
            app.layout_answer();
            assert_eq!(window_bounds(app.panel).bottom(), area.y);
        };
        for dpi in [96, 120, 144, 168, 192] {
            begin(app, Action::Explain, dpi);
            let (tx, job) = ai::fixture_stream();
            app.job = Some(job);
            tx.send(Event::Token("The answer is **five**.".into()))
                .unwrap();
            app.replies();
            let small = window_bounds(app.panel);
            assert!(
                small.w < px(420, dpi) && small.h < px(250, dpi),
                "{small:?}"
            );
            assert!(app.view.answer_rect().h >= reader::height(app.panel));
            render_answer(app, dc, &format!("compact-{dpi}"));
            SendMessageW(app.text, EM_SETSEL, 0, 3);
            tx.send(Event::Token("\n\nFirst subtract seven from both sides to isolate the term with x. Then divide both sides by five. Each operation preserves equality.".into())).unwrap();
            app.replies();
            let medium = window_bounds(app.panel);
            assert!(medium.h > small.h && medium.w > small.w, "{medium:?}");
            assert_eq!(medium.bottom(), small.bottom());
            let spare = app.view.answer_rect().h - reader::height(app.panel);
            assert!((0..=px(6, dpi)).contains(&spare), "{spare} extra pixels");
            assert_eq!(selection_range(app.text), (0, 3));
            tx.send(Event::Token("\nAnother line of explanation.".repeat(50)))
                .unwrap();
            tx.send(Event::Done).unwrap();
            app.replies();
            let tall = window_bounds(app.panel);
            assert_eq!(tall.y, 0);
            assert_eq!(tall.bottom(), small.bottom());
            assert!(app.view.answer_rect().h < reader::height(app.panel));
            assert_eq!(selection_range(app.text), (0, 3));
            begin(app, Action::Read, dpi);
            app.job = Some(ai::fixture_text(&["One\nTwo\nThree\nFour\nFive\nSix"]));
            app.replies();
            assert_eq!(app.scroll.page, 6);
            assert_eq!(window_bounds(app.panel).w, small.w);
            assert_eq!(window_bounds(app.panel).bottom(), small.bottom());
            render_answer(app, dc, &format!("ocr-fit-{dpi}"));
            begin(app, Action::Read, dpi);
            let table = "Ay\tAdet 2025\tAdet 2026\tİade\tFiyat (TL)\nMart\t28\t26\t4\t12,50\nNisan\t\t27\t0\t15,25";
            app.job = Some(ai::fixture_text(&[table]));
            app.replies();
            let text = field_text(app.text);
            assert_eq!(text.replace('\r', ""), table);
            let left = |s: &str| {
                let index = text[..text.find(s).unwrap()].encode_utf16().count();
                SendMessageW(app.text, EM_POSFROMCHAR, index, 0) as i16
            };
            assert_eq!(left("Adet 2026"), left("26\t4"), "second year at {dpi}");
            assert_eq!(left("Adet 2026"), left("27\t0"), "blank cell at {dpi}");
            assert_eq!(left("Fiyat"), left("15,25"), "price at {dpi}");
            assert_eq!(SendMessageW(app.text, EM_GETLINECOUNT, 0, 0), 3);
            render_answer(app, dc, &format!("ocr-table-{dpi}"));
        }

        begin(app, Action::Solve, 96);
        app.job = Some(ai::fixture());
        app.replies();
        render_answer(app, dc, "answer-fit");
        begin(app, Action::Solve, 96);
        render_answer(app, dc, "compact-loading");
        app.job = Some(ai::fixture_text(&["x = 5"]));
        app.replies();
        let before = window_bounds(app.panel);
        render_answer(app, dc, "compact");
        for (ok, name) in [(true, "copied"), (false, "clipboard-error")] {
            app.view.copy_result = Some(ok);
            render_answer(app, dc, name);
            app.message(app.panel, WM_TIMER, feedback::COPY, 0);
            assert_eq!(app.view.copy_result, None);
            assert_eq!(window_bounds(app.panel), before);
        }
        SetWindowTextW(app.query, w!("Why?"));
        app.action(Button::Send);
        assert_eq!(app.conversation.question, "Why?");
        app.view.answer.clear();
        app.view.busy = true;
        app.prepare_transcript();
        app.layout_answer();
        assert_eq!(window_bounds(app.panel), before);
        assert!(app.view.answer_rect().h >= crate::answer::LEADING);
        app.job = Some(ai::fixture_text(&[
            "Subtract seven on both sides.\nThen divide by five.\nThat gives the value of x.",
        ]));
        app.replies();
        assert_eq!(window_bounds(app.panel), before);
        assert!(reader::height(app.panel) > app.view.answer_rect().h);
        let start = SendMessageW(app.text, EM_LINEFROMCHAR, app.answer_start, 0);
        assert_eq!(SendMessageW(app.text, EM_GETFIRSTVISIBLELINE, 0, 0), start);
        render_answer(app, dc, "compact-follow-up");
        app.conversation
            .ask("Show a fraction.".into(), &app.view.answer);
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[r"\[\frac{10}{2} = 5\]"]));
        app.replies();
        assert!(app.view.pretty && app.math.offset > 0);
        assert_eq!(window_bounds(app.panel), before);
        app.action(Button::MathMode);
        assert_eq!(window_bounds(app.panel), before);

        begin(app, Action::Solve, 96);
        app.job = Some(ai::fixture_text(&[r"Result:
\[\int_0^3 \frac{1}{\sqrt{x+1}}\,dx = 2\]"]));
        app.replies();
        assert!(app.view.pretty && app.math.height() <= app.view.answer_rect().h);
        render_answer(app, dc, "math-fit");
        begin(app, Action::Explain, 96);
        let manual = window_bounds(app.panel);
        app.message(app.panel, WM_MOVING, 0, 0);
        app.job = Some(ai::fixture());
        app.replies();
        assert_eq!(window_bounds(app.panel), manual);
        app.job = Some(ai::preview_fixture());
        app.replies();
        assert!(app.view.answer_rect().h > 0);
        app.hide();
    }

    unsafe fn check_reader(app: &mut App, dc: HDC) {
        app.view.editing = false;
        app.view.action = Some(Action::Solve);
        app.placement = Some(side_placement());
        app.prepare_transcript();
        app.layout_answer();
        assert!(app.styled());
        let sample = "**HF (hydrogen fluoride)**\n\n\
            1. Dispersion forces: Larger electron clouds are easier to distort. This explains why the boiling point rises from HCl to HBr to HI.\n\
            2. In HF, fluorine draws electrons away from hydrogen. The partially positive hydrogen forms **hydrogen bonds** with fluorine in nearby molecules.\n\
            3. Separating HF molecules takes **more energy** than separating HI molecules. This gives HF the highest boiling point.";
        let (tx, job) = ai::fixture_stream();
        app.job = Some(job);
        for part in sample.split_inclusive(' ') {
            tx.send(Event::Token(part.into())).unwrap();
            app.replies();
            assert!(!app.view.answer.contains('*'));
        }
        assert_eq!(app.view.answer, sample.replace("**", ""));
        assert_eq!(field_text(app.text), app.view.answer.replace('\n', "\r\n"));
        for (needle, size, bold, color) in [
            ("HF (", 21, true, INK),
            ("1.", 17, true, BLUE),
            ("Dispersion forces:", 17, true, INK),
            ("hydrogen bonds", 17, true, INK),
            (" with fluorine", 17, false, PROSE),
            ("Separating", 17, false, PROSE),
            ("more energy", 17, true, INK),
        ] {
            check_style(app, needle, size, bold, color);
        }
        render_answer(app, dc, "steps");
        assert_eq!(window_bounds(app.panel).x, -1000);
        assert_eq!(app.view.answer_rect().h, reader::height(app.panel) + 4);
        app.message(app.panel, WM_SIZING, 0, 0);
        app.view.resized = Some(r(0, 0, 520, 558));
        render_answer(app, dc, "steps-compact");
        let total = reader::height(app.panel);
        assert!(
            total <= app.view.answer_rect().h,
            "extra scroll space: {total}"
        );
        app.view.resized = Some(MIN_ANSWER);
        render_answer(app, dc, "steps-small");
        let track = app.view.scroll_gutter();
        let total = reader::height(app.panel);
        assert!(total > track.h, "measured height {total} in {track:?}");
        let x = track.x + 2;
        SendMessageW(app.text, EM_SETSEL, 0, 2);
        assert!(app.scroll_message(WM_LBUTTONDOWN, 0, x, track.y + 1));
        assert!(app.scroll_message(WM_MOUSEMOVE, 0, x, track.bottom() + 10));
        assert!(app.scroll_message(WM_LBUTTONUP, 0, x, track.bottom() + 10));
        let bottom = reader::offset(app.text);
        render_answer(app, dc, "steps-end");
        assert!(
            (bottom - (total - track.h)).abs() <= 2,
            "bottom {bottom}, height {total}"
        );
        for token in ["\n4) Check the *", "*temperature units*", "*."] {
            tx.send(Event::Token(token.into())).unwrap();
            app.replies();
            assert_eq!(selection_range(app.text), (0, 2));
            assert_eq!(reader::offset(app.text), bottom);
        }
        tx.send(Event::Done).unwrap();
        app.replies();
        check_style(app, "temperature units", 17, true, INK);
        app.conversation.ask("Neden HF?".into(), &app.view.answer);
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            "Çünkü HF molekülleri arasında **hidrojen bağları** oluşur.",
        ]));
        app.replies();
        assert!(reader::offset(app.text) > 0);
        assert_eq!(selection_range(app.text).0, app.answer_start);
        assert!(field_text(app.text).ends_with(&app.view.answer));
        check_style(app, "hidrojen bağları", 17, true, INK);
        check_style(app, " oluşur.", 17, false, PROSE);
        check_style(app, "more energy", 17, true, INK);
        check_style(app, "You: Neden HF?", 17, true, BLUE);
        render_answer(app, dc, "steps-follow-up");
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            "Çünkü HF molekülleri arasında hidrojen bağları oluşur.",
        ]));
        app.replies();
        check_style(app, "hidrojen bağları", 17, false, PROSE);
        check_style(app, "more energy", 17, true, INK);
        app.view.action = Some(Action::Translate);
        app.clear_conversation();
        app.view.answer.clear();
        app.prepare_transcript();
        assert_eq!(app.text, app.plain);
        assert!(field_text(app.reader).is_empty());
        let original = "**Literal** and `x**2`";
        app.job = Some(ai::fixture_text(&[original]));
        app.replies();
        assert_eq!(field_text(app.text), original);
        app.conversation.ask("Explain.".into(), &app.view.answer);
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&["It means **squared**."]));
        app.replies();
        assert!(app.styled());
        check_style(app, original, 17, false, PROSE);
        check_style(app, "squared", 17, true, INK);
        app.hide();
    }

    unsafe fn caret_visible(hwnd: HWND) -> bool {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as _,
            ..Default::default()
        };
        let thread = GetWindowThreadProcessId(hwnd, null_mut());
        assert_ne!(GetGUIThreadInfo(thread, &mut info), 0);
        assert_eq!(info.hwndFocus, hwnd);
        info.hwndCaret == hwnd && info.flags & GUI_CARETBLINKING != 0
    }

    unsafe fn check_output_caret(app: &mut App) {
        let text = app.text;
        let word = (57 << 16) | 85;
        for point in [(12 << 16) | 10, word] {
            SendMessageW(text, WM_LBUTTONDOWN, 1, point);
            SendMessageW(text, WM_LBUTTONUP, 0, point);
            assert!(!caret_visible(text), "click in {:?}", app.view.action);
        }
        SendMessageW(text, WM_LBUTTONDBLCLK, 1, word);
        SendMessageW(text, WM_LBUTTONUP, 0, word);
        let (from, to) = selection_range(text);
        assert!(to > from as isize, "double-click should select a word");
        app.append(" More text.");
        assert_eq!(selection_range(text), (from, to));
        SendMessageW(text, WM_KEYDOWN, VK_RIGHT as _, 0);
        assert!(!caret_visible(text), "keyboard navigation");
        app.focus(None);
        app.focus(Some(Button::Text));
        assert!(!caret_visible(text), "keyboard focus");
        SendMessageW(text, EM_SETSEL, 0, 0);
        assert!(!caret_visible(text), "selection change");
        app.append(" More text.");
        assert!(!caret_visible(text), "streaming");
        for dpi in [120, 144, 192, 96] {
            app.view.dpi = dpi;
            app.move_controls();
            assert!(!caret_visible(text), "{dpi} DPI in {:?}", app.view.action);
        }
    }

    unsafe fn check_new_actions(app: &mut App, dc: HDC) {
        use crate::settings::Length;
        app.view = Panel::new(Settings::default());
        app.action(Button::Answers);
        render_answer(app, dc, "empty-template");
        assert!(field_text(app.template).is_empty());
        app.action(Button::ChooseLength(Length::Detailed));
        app.action(Button::Language);
        assert_eq!(
            GetWindowLongW(app.template, GWL_STYLE) as u32 & WS_VISIBLE,
            0
        );
        app.action(Button::LanguageItem(2));
        assert_eq!(app.view.draft.language, 0);
        assert_eq!(app.view.draft.translation_language(), "Türkçe");
        let example = w!("Extract the key facts and list them in chronological order.");
        SetWindowTextW(app.template, example);
        app.message(
            app.panel,
            WM_COMMAND,
            ((EN_CHANGE as usize) << 16) | 12,
            app.template as _,
        );
        assert_eq!(app.view.draft.length, Length::Detailed);
        assert!(app.view.draft.custom_prompt.starts_with("Extract"));
        app.focus(None);
        render_answer(app, dc, "answers");
        for dpi in [120, 144, 192] {
            app.view.dpi = dpi;
            render_answer(app, dc, &format!("answers-{dpi}"));
        }
        app.view.dpi = 96;
        app.action(Button::General);
        assert_eq!(
            GetWindowLongW(app.template, GWL_STYLE) as u32 & WS_VISIBLE,
            0
        );
        app.view.editing = false;
        app.view.action = Some(Action::Custom);
        app.view.composing = true;
        app.focus(Some(Button::Prompt));
        render_answer(app, dc, "empty-prompt");
        app.action(Button::SendPrompt);
        assert!(!app.view.error.is_empty() && app.job.is_none());
        SetWindowTextW(app.prompt, example);
        app.view.error.clear();
        render_answer(app, dc, "custom");
        app.view.resized = Some(MIN_ANSWER);
        render_answer(app, dc, "custom-small");
        app.view.resized = None;
        app.view.composing = false;
        SendMessageW(app.text, EM_SETREADONLY, 1, 0);
        app.view.action = Some(Action::Solve);
        app.view.reset_focus();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            r"1. Integrate using the **substitution** u = x + 1.
\[\int_0^3 \frac{1}{\sqrt{x+1}}\,dx = 2\]
2. The **identity matrix** leaves a vector unchanged.
\[I = \begin{bmatrix}1 & 0\\0 & 1\end{bmatrix}\]",
        ]));
        app.replies();
        assert!(app.view.pretty && app.view.math_available);
        assert_eq!(app.math.formulas.len(), 2);
        assert!(app.math.height() > px(120, app.view.dpi));
        render_answer(app, dc, "math-display");
        app.view.resized = Some(MIN_ANSWER);
        render_answer(app, dc, "math-small");
        app.scroll_math(i32::MAX);
        assert!(app.math.offset > 0);
        app.view.resized = None;
        for dpi in [120, 144, 192] {
            app.view.dpi = dpi;
            render_answer(app, dc, &format!("math-display-{dpi}"));
        }
        app.view.dpi = 96;
        app.action(Button::MathMode);
        assert!(!app.view.pretty && field_text(app.text).contains("[1, 0; 0, 1]"));
        check_style(app, "substitution", 17, true, INK);
        check_style(app, "identity matrix", 17, true, INK);
        app.clear_conversation();
        app.view.answer.clear();
        app.prepare_transcript();
        app.view.reset_focus();
        app.view.action = Some(Action::Explain);
        app.placement = Some(side_placement());
        app.layout_answer();
        app.job = Some(ai::fixture_text(&[
            "In 5x + 7 = 32, you multiply x by 5 and then add 7. To find x, undo those \
             operations in **reverse order**.\n\n",
            "Subtracting 7 from both sides keeps them equal and leaves 5x = 25. \
             That means five equal groups of x total 25. Divide 25 by 5 to find the \
             value of one group: **x = 5**.",
        ]));
        app.replies();
        render_answer(app, dc, "explain");
        let answer = window_bounds(app.panel);
        app.view.editing = true;
        app.fit_view();
        app.return_to_answer();
        assert_eq!(window_bounds(app.panel), answer);
        app.placement = None;
        app.view.resized = None;
        app.move_controls();
        // Exercise Windows caret and selection behavior in a visible, offscreen panel.
        let style = GetWindowLongW(app.panel, GWL_EXSTYLE);
        SetWindowLongW(app.panel, GWL_EXSTYLE, WS_EX_TOOLWINDOW as _);
        SetWindowPos(
            app.panel,
            HWND_BOTTOM,
            GetSystemMetrics(SM_XVIRTUALSCREEN) - 1000,
            0,
            520,
            485,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        let settings = app.view.rect(Button::Settings);
        let point = ((settings.y + 8) << 16) | (settings.x + 8);
        for _ in 0..2 {
            app.message(app.panel, WM_MOUSEMOVE, 0, point as _);
            assert_eq!(app.tips.count(), 1);
        }
        app.message(app.panel, WM_MOUSELEAVE, 0, 0);
        assert_eq!(app.tips.count(), 0);
        assert!(app.keyboard(VK_TAB));
        assert!(app.view.keyboard_focus);
        app.message(app.panel, WM_LBUTTONDOWN, 0, 0);
        app.message(app.panel, WM_LBUTTONUP, 0, 0);
        assert!(!app.view.keyboard_focus);
        app.view.busy = true;
        let angle = app.view.activity_angle;
        app.tick_activity();
        assert_ne!(app.view.activity_angle, angle);
        let mark = app.view.action_mark();
        let canvas = Buffer::new(dc, PANEL.w, PANEL.h).unwrap();
        assert!(app.paint_activity(canvas.dc, mark.rect()));
        assert!(!app.paint_activity(canvas.dc, PANEL.rect()));
        app.view.busy = false;
        assert!(!app.paint_activity(canvas.dc, mark.rect()));
        check_output_caret(app);
        app.focus(None);
        app.view.action = Some(Action::Read);
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            "First line of text\nAnother line of text\nThird line of text",
        ]));
        app.replies();
        check_output_caret(app);
        app.view.action = Some(Action::Solve);
        app.job = Some(ai::preview_fixture());
        app.replies();
        assert!(caret_visible(app.text), "editable OCR preview");
        // Reapplying the same mode must not accumulate extra HideCaret calls.
        SendMessageW(app.text, EM_SETREADONLY, 1, 0);
        SendMessageW(app.text, EM_SETREADONLY, 1, 0);
        assert!(!caret_visible(app.text), "returned to read-only output");
        SendMessageW(app.text, EM_SETREADONLY, 0, 0);
        assert!(caret_visible(app.text), "returned to editing");
        app.focus(None);
        app.view.preview = false;
        app.view.failure.clear();
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture());
        app.replies();
        app.focus(Some(Button::Query));
        assert!(caret_visible(app.query), "follow-up question");
        for ch in "Why subtract 7?".encode_utf16() {
            SendMessageW(app.query, WM_CHAR, ch as _, 1);
        }
        app.message(
            app.panel,
            WM_COMMAND,
            ((EN_CHANGE as usize) << 16) | 14,
            app.query as _,
        );
        assert!(app.view.buttons().contains(&Button::Send));
        render_answer(app, dc, "question");
        // No crop or key is involved: simulate the worker's second answer.
        assert!(app.keyboard(VK_RETURN));
        ShowWindow(app.panel, SW_HIDE);
        SetWindowLongW(app.panel, GWL_EXSTYLE, style);
        assert_eq!(app.conversation.question, "Why subtract 7?");
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            "Subtracting 7 cancels the +7 next to 5x. The equation stays balanced because you subtract it from **both sides**.",
        ]));
        app.replies();
        assert!(app.answer_start > 0 && app.view.has_history);
        let transcript = field_text(app.text);
        assert!(transcript.starts_with("x = 5") && transcript.contains("You: Why subtract 7?"));
        assert_eq!(
            transcript
                .replace('\r', "")
                .encode_utf16()
                .skip(app.answer_start)
                .collect::<Vec<_>>(),
            app.view.answer.encode_utf16().collect::<Vec<_>>()
        );
        app.focus(None);
        render_answer(app, dc, "follow-up");
        app.conversation
            .ask("What is the quadratic formula?".into(), &app.view.answer);
        app.view.answer.clear();
        app.prepare_transcript();
        app.job = Some(ai::fixture_text(&[
            r"\[\boxed{x=\frac{-b\pm\sqrt{b^2-4ac}}{2a}}\].",
        ]));
        app.replies();
        assert!(app.view.pretty && app.math.offset > 0);
        render_answer(app, dc, "follow-up-math");
        app.action(Button::MathMode);
        assert!(field_text(app.text).contains("What is the quadratic formula?"));
        app.view.action = Some(Action::Custom);
        app.view.text_only = Some("edited OCR".into());
        app.view.draft.provider = Provider::Groq;
        assert!(!app.view.can_ask());
        app.settings.provider = Provider::Groq;
        assert!(!app.confirm_destination(Action::Custom, Provider::Groq));
        assert!(app.view.composing && !app.view.pretty && app.job.is_none());
        assert_eq!(app.view.text_only.as_deref(), Some("edited OCR"));
        assert!(app.conversation.transcript().is_empty() && field_text(app.text).is_empty());
        app.view.composing = false;
        app.view.action = Some(Action::Translate);
        app.job = Some(ai::fixture_text(&[r"Sonuç: $\frac{1}{2}$"]));
        app.replies();
        assert_eq!(app.view.answer, r"Sonuç: $\frac{1}{2}$");
        assert!(app.view.can_ask());
        app.conversation.ask("Why?".into(), &app.view.answer);
        app.hide();
        assert!(app.conversation.transcript().is_empty() && field_text(app.text).is_empty());
        assert!(!app.view.has_history && !app.view.has_query && app.math.formulas.is_empty());
    }

    unsafe fn check_resize(app: App, dc: HDC) -> App {
        let hwnd = app.panel;
        let edit = app.text;
        let text = field_text(edit);
        SendMessageW(edit, EM_SETSEL, 0, 5);
        APP.with(|cell| cell.replace(Some(app)));
        let mut window = RECT::default();
        GetWindowRect(hwnd, &mut window);
        let mut limits = MINMAXINFO::default();
        SendMessageW(
            hwnd,
            WM_GETMINMAXINFO,
            0,
            (&mut limits as *mut MINMAXINFO) as _,
        );
        let minimum = state(|a| a.view.minimum()).unwrap();
        assert_eq!(
            (limits.ptMinTrackSize.x, limits.ptMinTrackSize.y),
            (minimum.w, minimum.h)
        );
        for (x, y, expected) in [
            (0, 0, HTTOPLEFT),
            (519, 0, HTTOPRIGHT),
            (0, 484, HTBOTTOMLEFT),
            (519, 484, HTBOTTOMRIGHT),
            (6, 6, HTTOPLEFT),
            (250, 3, HTTOP),
            (513, 6, HTTOPRIGHT),
            (3, 190, HTLEFT),
            (518, 190, HTRIGHT),
            (6, 478, HTBOTTOMLEFT),
            (250, 482, HTBOTTOM),
            (513, 478, HTBOTTOMRIGHT),
            (175, 24, HTCAPTION),
            (450, 30, HTCLIENT),
        ] {
            let point =
                ((window.left + x) as u16 as isize) | (((window.top + y) as u16 as isize) << 16);
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, 0, point),
                expected as isize
            );
        }
        for (size, name) in [
            (MIN_ANSWER, "answer-small"),
            (r(0, 0, 720, 340), "answer-wide"),
            (PANEL, "answer"),
        ] {
            assert_ne!(
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    size.w,
                    size.h,
                    SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER
                ),
                0
            );
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client);
            assert_eq!((client.right, client.bottom), (size.w, size.h));
            state(|a| {
                assert_eq!(a.view.bounds(), size);
                let mut output = RECT::default();
                GetClientRect(edit, &mut output);
                let rect = a.view.answer_rect();
                assert_eq!((output.right, output.bottom), (rect.w, rect.h));
                assert_eq!(field_text(edit), text);
                assert_eq!(SendMessageW(edit, EM_GETSEL, 0, 0), 5 << 16);
                SendMessageW(edit, EM_SETSEL, 0, 0);
                render_answer(a, dc, name);
                if size == MIN_ANSWER {
                    a.view.editing = true;
                    a.fit_view();
                    GetClientRect(hwnd, &mut client);
                    assert_eq!((client.right, client.bottom), (PANEL.w, PANEL.h));
                    a.return_to_answer();
                    GetClientRect(hwnd, &mut client);
                    assert_eq!((client.right, client.bottom), (size.w, size.h));
                }
                SendMessageW(edit, EM_SETSEL, 0, 5);
            })
            .unwrap();
        }
        APP.with(|cell| cell.take().unwrap())
    }

    unsafe fn check_scrollbar(mut app: App, dc: HDC) -> App {
        app.view.action = Some(Action::Read);
        app.prepare_transcript();
        let edit = app.text;
        let first = || SendMessageW(edit, EM_GETFIRSTVISIBLELINE, 0, 0);
        assert_eq!(GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VSCROLL, 0);
        let wheel_down = ((-120i16) as u16 as usize) << 16;
        assert!(!app.scroll_message(WM_MOUSEWHEEL, wheel_down, 0, 0));
        assert_eq!(first(), 0);
        let sample = (1..=30)
            .map(|i| format!("Line {i:02}   Sample text for scrolling"))
            .collect::<Vec<_>>()
            .join("\n");
        SetWindowTextW(edit, w!(""));
        app.view.answer.clear();
        app.append(&sample);
        SendMessageW(edit, EM_SETSEL, 0, 4);
        render_answer(&mut app, dc, "scroll");
        let track = app.view.scroll_gutter();
        let (x, y) = (track.x + track.w / 2, track.y + 2);
        assert_eq!(track.x, app.view.answer_rect().right());
        // Exercise the real EDIT subclass and parent message path.
        APP.with(|cell| cell.replace(Some(app)));
        SendMessageW(edit, WM_MOUSEWHEEL, wheel_down, 0);
        let mut app = APP.with(|cell| cell.take().unwrap());
        let mut lines = 3u32;
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            (&mut lines as *mut u32).cast(),
            0,
        );
        assert_eq!(first() > 0, lines != 0);
        assert!(app.scroll_message(WM_LBUTTONDOWN, 0, x, track.bottom() - 1));
        assert!(first() > 0);
        app.scroll_message(WM_MOUSEMOVE, 0, x, y);
        render_answer(&mut app, dc, "scroll-hover");
        SendMessageW(edit, EM_LINESCROLL, 0, -first());
        assert!(app.scroll_message(WM_LBUTTONDOWN, 0, x, y));
        assert!(app.scroll_message(WM_MOUSEMOVE, 0, x, track.bottom() + 40));
        let bottom = first();
        assert_eq!(bottom as i32, 30 - app.scroll.page);
        render_answer(&mut app, dc, "scroll-drag");
        assert!(app.scroll_message(WM_LBUTTONUP, 0, x, track.bottom() + 40));
        assert_eq!(SendMessageW(edit, EM_GETSEL, 0, 0), 4 << 16);
        app.append("\nOne more line");
        assert_eq!(first(), bottom);
        app.view.dpi = 144;
        render_answer(&mut app, dc, "scroll-144");
        app.view.dpi = 96;
        app.view.action = Some(Action::Solve);
        app.prepare_transcript();
        app.move_controls();
        app
    }

    // Offscreen rendering only. No user pixels, credentials or network access.
    unsafe fn snapshot(buf: &Buffer, name: &str) {
        let Some(folder) = std::env::var_os("SSAI_PREVIEWS") else {
            return;
        };
        let file =
            std::fs::File::create(std::path::Path::new(&folder).join(format!("ssai-{name}.png")))
                .unwrap();
        let mut encoder = png::Encoder::new(file, buf.width as _, buf.height as _);
        let pixels = buf.rgb().unwrap();
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }

    #[test]
    fn native_flow() {
        unsafe {
            let mut token = 0;
            let startup = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            assert_eq!(GdiplusStartup(&mut token, &startup, null_mut()), 0);
            let mut app = App::create().unwrap();
            app.settings = Settings::default();
            app.view = Panel::new(app.settings.clone());
            let dc = GetDC(null_mut());
            check_placement(&mut app, dc);
            check_reader(&mut app, dc);
            let overlay = Buffer::new(dc, 620, 288).unwrap();
            let mut screen = Screen::fixture(dc);
            let check_brightness = |screen: &Screen| {
                screen.draw(overlay.dc, screen.bounds.rect());
                assert_eq!(GetPixel(overlay.dc, 10, 10), bgr(0xfafafa));
                assert_eq!(GetPixel(overlay.dc, 580, 280), bgr(0xfafafa));
            };
            check_brightness(&screen);
            check_symbol(overlay.dc, r(156, 42, 30, 30), BG);
            snapshot(&overlay, "capture-hint");
            screen.begin(478, 147);
            screen.motion(142, 47);
            let original = screen.crop().unwrap();
            check_brightness(&screen);
            let tinted = GetPixel(overlay.dc, 164, 130);
            for (x, y) in [(142, 47), (477, 47), (142, 146), (477, 146), (240, 47)] {
                assert_eq!(GetPixel(overlay.dc, x, y), bgr(SELECT_EDGE));
            }
            for (x, y) in [(141, 47), (142, 46), (160, 25), (478, 146), (142, 147)] {
                assert_eq!(GetPixel(overlay.dc, x, y), bgr(0xfafafa));
            }
            assert_eq!(GetPixel(overlay.dc, 143, 48), tinted);
            let [red, green, blue, _] = tinted.to_le_bytes();
            assert!(
                red > 200 && red < green && green < blue,
                "tint: {tinted:#x}"
            );
            assert_eq!(GetPixel(overlay.dc, 134, 130), bgr(0xfafafa));
            snapshot(&overlay, "drag");
            screen.release(142, 47);
            screen.dpi = 96;
            screen.work = screen.bounds;
            screen.motion(190, 180);
            assert!(screen.ready());
            assert_eq!(screen.selected, Some(0));
            assert_eq!(original.width, 336);
            check_brightness(&screen);
            assert_eq!(GetPixel(overlay.dc, 164, 130), tinted);
            screen.draw(overlay.dc, r(158, 120, 22, 20).rect());
            assert_eq!(GetPixel(overlay.dc, 164, 130), tinted);
            assert_eq!(screen.crop().unwrap().rgb, original.rgb);
            snapshot(&overlay, "toolbar");
            for dpi in [96, 120, 144, 192] {
                let size = r(0, 0, 920, 94).scale(dpi);
                let strip = Buffer::new(dc, size.w, size.h).unwrap();
                let c = Canvas { dc: strip.dc, dpi };
                c.fill(size, 0xfafafa);
                screen.work = size;
                screen.area = Some(r(310, 0, 300, 6).scale(dpi));
                screen.selected = None;
                screen.dpi = dpi;
                screen.toolbar(&c);
                snapshot(&strip, &format!("strip-{dpi}"));
            }
            app.view.focus = Some(Button::Key);
            for dpi in [96, 120, 144, 192] {
                app.view.dpi = dpi;
                app.move_controls();
                let a = PANEL.scale(dpi);
                let buf = Buffer::new(dc, a.w, a.h).unwrap();
                app.view.draw(&Canvas { dc: buf.dc, dpi });
                check_frame(app.panel, &buf, false);
                let pixel = |x, y| GetPixel(buf.dc, px(x, dpi), px(y, dpi));
                let logo = app.view.logo_rect();
                check_symbol(buf.dc, r(logo.x, logo.y, logo.h, logo.h), BG);
                assert_eq!(
                    GetPixel(buf.dc, logo.right() - px(2, dpi), px(30, dpi)),
                    bgr(INK),
                    "{dpi} DPI lettering"
                );
                snapshot(&buf, &format!("settings-{dpi}"));
                assert_eq!(
                    app.view.hit(px(440, dpi), px(224, dpi)),
                    Some(Button::SelectProvider(Provider::Groq))
                );
                app.view.draft.provider = Provider::Groq;
                assert_eq!(
                    app.view.hit(px(50, dpi), px(385, dpi)),
                    Some(Button::FreePlan)
                );
                app.view.draw(&Canvas { dc: buf.dc, dpi });
                snapshot(&buf, &format!("groq-{dpi}"));
                assert_eq!(pixel(29, 392), bgr(INPUT));
                assert_eq!(
                    app.view.hit(px(29, dpi), px(392, dpi)),
                    Some(Button::FreePlan)
                );
                app.action(Button::FreePlan);
                app.view.focus = None;
                app.view.saved_key = true;
                app.view.draw(&Canvas { dc: buf.dc, dpi });
                snapshot(&buf, &format!("groq-checked-{dpi}"));
                // Solid blue surrounds a white tick with clear space on each side.
                assert_eq!(pixel(21, 392), bgr(PRIMARY));
                assert_eq!(pixel(36, 392), bgr(PRIMARY));
                assert!((px(388, dpi)..px(396, dpi)).any(|y| {
                    let [red, green, blue, _] = GetPixel(buf.dc, px(29, dpi), y).to_le_bytes();
                    red > 210 && green > 210 && blue > 210
                }));
                app.view.hover = Some(Button::Close);
                app.view.draw(&Canvas { dc: buf.dc, dpi });
                check_frame(app.panel, &buf, false);
                assert_eq!(pixel(466, 12), bgr(PRIMARY));
                assert_eq!(pixel(507, 47), bgr(PRIMARY));
                assert_eq!(pixel(508, 47), bgr(BG));
                assert_eq!(pixel(466, 11), bgr(BG));
                app.view.hover = None;
                app.view.saved_key = false;
                app.view.focus = Some(Button::Key);
                app.action(Button::FreePlan);
                app.view.draft.provider = Provider::OpenRouter;
            }
            app.view.dpi = 96;
            app.move_controls();
            app.action(Button::Language);
            assert_eq!(GetWindowLongW(app.key, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            let menu = Buffer::new(dc, 520, 485).unwrap();
            app.view.draw(&Canvas {
                dc: menu.dc,
                dpi: 96,
            });
            snapshot(&menu, "languages");
            app.action(Button::LanguageItem(2));
            assert_eq!(app.view.draft.language, 2);
            assert!(app.view.language_cursor.is_none());
            app.action(Button::Language);
            app.dismiss_languages();
            assert_eq!(app.view.draft.language, 2);
            app.view.draft.language = 0;
            let mut limits = MINMAXINFO::default();
            SendMessageW(
                app.panel,
                WM_GETMINMAXINFO,
                0,
                (&mut limits as *mut MINMAXINFO) as _,
            );
            let (work, _) = capture::monitor(0, 0);
            assert_eq!((limits.ptMaxSize.x, limits.ptMaxSize.y), (work.w, work.h));
            app.view.dpi = 96;
            app.move_controls();
            // Mimic replacing a saved OpenRouter key with a pasted Groq key.
            // No credential reads or writes, and no network calls.
            app.view.saved_key = true;
            app.focus(None);
            assert!(!app.pending_settings());
            assert_eq!(GetWindowLongW(app.key, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            assert!(field_text(app.key).is_empty());
            let buf = Buffer::new(dc, 520, 485).unwrap();
            app.view.draw(&Canvas {
                dc: buf.dc,
                dpi: 96,
            });
            snapshot(&buf, "saved-key");
            app.view.hover = Some(Button::Close);
            app.view.draw(&Canvas {
                dc: buf.dc,
                dpi: 96,
            });
            snapshot(&buf, "window-controls");
            app.view.hover = None;
            app.action(Button::Key);
            assert_ne!(GetWindowLongW(app.key, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            assert_ne!(GetWindowLongW(app.key, GWL_STYLE) & ES_PASSWORD, 0);
            app.action(Button::Clear);
            assert!(app.view.remove_key);
            let undo = app.view.rect(Button::UndoKey);
            assert_eq!(app.view.hit(undo.x + 1, undo.y + 1), Some(Button::UndoKey));
            app.view.draw(&Canvas {
                dc: buf.dc,
                dpi: 96,
            });
            snapshot(&buf, "undo-key");
            app.action(Button::UndoKey);
            assert!(app.view.saved_key && !app.pending_settings());
            assert!(field_text(app.key).is_empty());
            SetWindowTextW(app.key, w!("new-key"));
            app.key_changed();
            app.action(Button::Clear);
            assert!(!app.pending_settings() && app.view.saved_key);
            app.action(Button::Clear);
            assert!(app.view.remove_key);
            SetWindowTextW(app.key, w!("  gsk_synthetic_example  "));
            app.message(
                app.panel,
                WM_COMMAND,
                ((EN_CHANGE as usize) << 16) | 10,
                app.key as _,
            );
            assert!(app.pending_settings());
            assert_eq!(app.view.draft.provider, Provider::Groq);
            assert!(!app.view.remove_key && !app.view.saved_key);
            let value = field_text(app.key);
            let error = app.validate_key(value.trim()).unwrap_err();
            assert!(error.contains("Free plan"));
            app.view.error = error.into();
            app.view.draw(&Canvas {
                dc: buf.dc,
                dpi: 96,
            });
            snapshot(&buf, "groq-confirm");
            app.action(Button::FreePlan);
            assert!(app.validate_key(value.trim()).is_ok());
            assert!(app.validate_key("sk-or-synthetic-example").is_err());
            SetWindowTextW(app.key, w!("sk-or-synthetic-example"));
            app.key_changed();
            assert_eq!(app.view.draft.provider, Provider::OpenRouter);
            assert!(app.validate_key(&field_text(app.key)).is_ok());
            assert!(!app.view.buttons().contains(&Button::FreePlan));
            app.action(Button::Clear);
            app.view.needs_key = true;
            assert!(app.validate_key("").is_err());
            app.view = Panel::new(Settings::default());
            app.view.action = Some(Action::Solve);
            app.return_to_answer();
            app.prepare_transcript();
            assert!(app.styled());
            app.job = Some(ai::fixture());
            app.view.busy = true;
            render_answer(&mut app, dc, "loading");
            app.replies();
            assert!(!app.view.busy);
            let solution = field_text(app.text);
            assert!(solution.starts_with("x = 5\r\n\r\n1. Subtract"));
            assert!(solution.contains("\r\n2. Divide"));
            let mut app = check_resize(app, dc);
            app.view.resized = None;
            SendMessageW(app.text, EM_SETSEL, 0, 0);
            for dpi in [120, 144, 192] {
                app.view.dpi = dpi;
                render_answer(&mut app, dc, &format!("answer-{dpi}"));
            }
            app.view.dpi = 96;
            app.view.maximized = Some(r(0, 0, 1280, 720));
            render_answer(&mut app, dc, "answer-maximized");
            app.view.maximized = None;
            app.move_controls();
            SendMessageW(app.text, EM_SETSEL, 0, 5);
            app.append("\nAdditional text.");
            assert!(field_text(app.text).ends_with("\r\nAdditional text."));
            assert_eq!(SendMessageW(app.text, EM_GETSEL, 0, 0), 5 << 16);
            let mut app = check_scrollbar(app, dc);
            let raw = crate::answer::tests::PHYSICS;
            app.view.answer.clear();
            SetWindowTextW(app.text, w!(""));
            app.job = Some(ai::fixture_text(&[raw]));
            app.replies();
            let expected = crate::answer::tests::DISPLAY;
            assert_eq!(app.view.answer, expected);
            assert_eq!(field_text(app.text), expected.replace('\n', "\r\n"));
            render_answer(&mut app, dc, "physics");
            app.view.resized = Some(MIN_ANSWER);
            render_answer(&mut app, dc, "physics-small");
            app.view.resized = None;
            app.view.dpi = 144;
            render_answer(&mut app, dc, "physics-144");
            app.view.dpi = 96;
            app.view.action = Some(Action::Read);
            app.prepare_transcript();
            app.view.answer.clear();
            SetWindowTextW(app.text, w!(""));
            let literal = r"**Read** $x^2$ and \frac{a}{b}";
            app.job = Some(ai::fixture_text(&[literal]));
            app.replies();
            assert_eq!(field_text(app.text), literal);
            app.view.action = Some(Action::Solve);
            app.job = Some(ai::preview_fixture());
            app.replies();
            assert!(app.view.preview && !app.view.busy);
            assert_eq!(app.view.hit(382, 446), Some(Button::SendText));
            assert_eq!(GetWindowLongW(app.text, GWL_STYLE) & ES_READONLY, 0);
            assert_eq!(field_text(app.text), "Solve for x:\r\n5x + 7 = 32");
            render_answer(&mut app, dc, "text-retry");
            app.view.resized = Some(MIN_ANSWER);
            render_answer(&mut app, dc, "text-retry-small");
            app.view.resized = None;
            app.view.preview = false;
            app.view.answer.clear();
            app.view.failure = ai::PRIVACY_MESSAGE.into();
            render_answer(&mut app, dc, "privacy");
            check_new_actions(&mut app, dc);
            for (kind, icon) in [(ICON_SMALL, app.icons.tray), (ICON_BIG, app.icons.taskbar)] {
                assert!(!icon.is_null());
                assert_eq!(
                    SendMessageW(app.panel, WM_GETICON, kind as _, 0),
                    icon as LRESULT
                );
            }
            let test_key = Shortcut {
                modifiers: MOD_ALT | MOD_SHIFT | MOD_CONTROL,
                key: VK_F24 as u32,
            };
            assert!(register(app.panel, 17, test_key));
            assert_ne!(UnregisterHotKey(app.panel, 17), 0);
            ReleaseDC(null_mut(), dc);
            drop(app);
            GdiplusShutdown(token);
        }
    }
}
