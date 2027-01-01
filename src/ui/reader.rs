//! Selectable AI answers. Only send plain Unicode to the system Rich Edit
//! control. Paragraph and character formatting never enter the conversation.
use super::*;
use crate::answer::{rich_units, Emphasis, Paragraph, BLOCK_GAP, LEADING};
use windows::{core::Interface, Win32::UI::Controls::RichEdit as re};
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

pub(super) const ID: usize = 15;
const TWIPS: i32 = 15; // 1440 twips per inch / 96 logical pixels per inch

// A long header can skip a default tab stop while the numbers below it do
// not. Measure the widest cell in each column with the plain EDIT's font.
// Only the stops change; the copied or reviewed text keeps its original tabs.
pub(super) unsafe fn table_tabs(edit: HWND, text: &str, dpi: u32) {
    if !text.contains('\t') {
        SendMessageW(edit, EM_SETTABSTOPS, 0, 0);
        return;
    }
    let dc = GetDC(edit);
    let old = SelectObject(dc, SendMessageW(edit, WM_GETFONT, 0, 0) as _);
    let measure = |s: &str| {
        let label = wide(s);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(dc, label.as_ptr(), (label.len() - 1) as _, &mut size);
        size.cx
    };
    // EM_SETTABSTOPS takes quarter-character dialog units.
    let unit =
        ((measure("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz") / 26 + 1) / 2).max(1);
    let mut stops = Vec::<i32>::new();
    for line in text.lines() {
        let Some((prefix, _)) = line.rsplit_once('\t') else {
            continue;
        };
        for (i, cell) in prefix.split('\t').take(32).enumerate() {
            if stops.len() == i {
                stops.push(0);
            }
            stops[i] = stops[i].max(measure(cell));
        }
    }
    SelectObject(dc, old);
    ReleaseDC(edit, dc);
    let mut x = 0;
    for stop in &mut stops {
        x += *stop + px(16, dpi);
        *stop = (4 * x + unit - 1) / unit;
    }
    SendMessageW(edit, EM_SETTABSTOPS, stops.len(), stops.as_ptr() as _);
}

impl App {
    pub(super) fn formats_answers(&self) -> bool {
        match self.view.action {
            None | Some(Action::Read) => false,
            Some(Action::Translate) => !self.conversation.question.is_empty(),
            _ => true,
        }
    }

    // Keep tray startup, local OCR and editable previews on the plain EDIT.
    // Load the system library only when someone requests a formatted answer.
    pub(super) unsafe fn choose_output(&mut self) {
        let styled = !self.view.preview && self.formats_answers();
        if styled && self.reader.is_null() {
            self.reader = create(self.panel);
        }
        let next = if styled && !self.reader.is_null() {
            self.reader
        } else {
            self.plain
        };
        if next != self.text {
            ShowWindow(self.text, SW_HIDE);
            SetWindowTextW(self.text, w!(""));
            self.text = next;
        }
    }

    pub(super) fn styled(&self) -> bool {
        self.text == self.reader
    }
}

unsafe fn create(panel: HWND) -> HWND {
    if LoadLibraryExW(w!("msftedit.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32).is_null() {
        return null_mut();
    }
    let hwnd = CreateWindowExW(
        0,
        re::MSFTEDIT_CLASS.as_ptr(),
        w!(""),
        WS_CHILD | WS_TABSTOP | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
        0,
        0,
        1,
        1,
        panel,
        ID as _,
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() || SetWindowSubclass(hwnd, Some(scroll::edit_proc), 1, 0) == 0 {
        if !hwnd.is_null() {
            DestroyWindow(hwnd);
        }
        return null_mut();
    }
    // Rich Edit recreates its caret when the selection or font changes.
    let mut ole: Option<re::IRichEditOle> = None;
    SendMessageW(hwnd, re::EM_GETOLEINTERFACE, 0, (&mut ole as *mut _) as _);
    if let Some(doc) = ole.and_then(|o| o.cast::<re::ITextDocument2>().ok()) {
        let _ = doc.SetCaretType(re::tomNullCaret.0);
    }
    SendMessageW(hwnd, re::EM_SETBKGNDCOLOR, 0, bgr(BG) as _);
    SendMessageW(hwnd, re::EM_SETUNDOLIMIT, 0, 0);
    SendMessageW(
        hwnd,
        re::EM_SETEVENTMASK,
        0,
        (re::ENM_REQUESTRESIZE | re::ENM_SCROLL) as _,
    );
    SendMessageW(hwnd, re::EM_EXLIMITTEXT, 0, 1_048_576);
    SendMessageW(
        hwnd,
        EM_SETMARGINS,
        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as _,
        0,
    );
    hwnd
}

pub(super) unsafe fn scale(hwnd: HWND, dpi: u32) {
    let dc = GetDC(hwnd);
    let base = GetDeviceCaps(dc, LOGPIXELSY as _);
    ReleaseDC(hwnd, dc);
    SendMessageW(hwnd, re::EM_SETZOOM, dpi as _, base as _);
}

// Rich Edit wraps variable-height paragraphs. Ask it for the actual laid-out
// height instead of estimating it from a line count and a single font.
pub(super) unsafe fn measure(hwnd: HWND) {
    SendMessageW(hwnd, re::EM_REQUESTRESIZE, 0, 0);
}

pub(super) unsafe fn resized(panel: HWND, lp: LPARAM) {
    let header = (lp as *const NMHDR).read_unaligned();
    if header.code == re::EN_REQUESTRESIZE && header.hwndFrom == GetDlgItem(panel, ID as _) {
        let info = &*(lp as *const re::REQRESIZE);
        SetWindowLongPtrW(panel, GWLP_USERDATA, (info.rc.bottom - info.rc.top) as _);
    }
}

pub(super) unsafe fn height(panel: HWND) -> i32 {
    GetWindowLongPtrW(panel, GWLP_USERDATA) as i32
}

pub(super) unsafe fn offset(hwnd: HWND) -> i32 {
    let mut point = POINT::default();
    SendMessageW(
        hwnd,
        re::EM_GETSCROLLPOS,
        0,
        (&mut point as *mut POINT) as _,
    );
    point.y
}

pub(super) unsafe fn scroll(hwnd: HWND, y: i32) {
    let point = POINT { x: 0, y };
    SendMessageW(hwnd, re::EM_SETSCROLLPOS, 0, (&point as *const POINT) as _);
}

unsafe fn characters(hwnd: HWND, from: usize, to: usize, size: i32, bold: bool, color: u32) {
    if from >= to {
        return;
    }
    let mut font = re::CHARFORMATW {
        cbSize: size_of::<re::CHARFORMATW>() as _,
        dwMask: re::CFM_FACE | re::CFM_BOLD | re::CFM_SIZE | re::CFM_COLOR,
        dwEffects: if bold {
            re::CFE_BOLD
        } else {
            Default::default()
        },
        yHeight: size * TWIPS,
        crTextColor: windows::Win32::Foundation::COLORREF(bgr(color)),
        ..Default::default()
    };
    for (dst, unit) in font.szFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
        *dst = unit;
    }
    SendMessageW(hwnd, EM_SETSEL, from, to as _);
    SendMessageW(
        hwnd,
        re::EM_SETCHARFORMAT,
        re::SCF_SELECTION as _,
        (&font as *const _) as _,
    );
}

unsafe fn paragraph(hwnd: HWND, at: usize, gap: i32, indent: i32, hanging: i32, leading: i32) {
    let format = re::PARAFORMAT2 {
        Base: re::PARAFORMAT {
            cbSize: size_of::<re::PARAFORMAT2>() as _,
            dwMask: re::PFM_SPACEBEFORE
                | re::PFM_OFFSET
                | re::PFM_STARTINDENT
                | re::PFM_LINESPACING,
            dxStartIndent: indent * TWIPS,
            dxOffset: hanging * TWIPS,
            ..Default::default()
        },
        dySpaceBefore: gap * TWIPS,
        dyLineSpacing: leading * TWIPS,
        // Exact for spacer lines, at least the specified leading for real
        // text so tall glyphs in fallback fonts are never clipped.
        bLineSpacingRule: if leading < LEADING { 4 } else { 3 },
        ..Default::default()
    };
    SendMessageW(hwnd, EM_SETSEL, at, at as _);
    SendMessageW(hwnd, re::EM_SETPARAFORMAT, 0, (&format as *const _) as _);
}

/// Append the new suffix and update only the paragraphs it touches.
pub(super) unsafe fn append(
    hwnd: HWND,
    text: &str,
    old_len: usize,
    solve: bool,
    emphasis: &Emphasis,
    base: usize,
) -> usize {
    let (start, end) = selection_range(hwnd);
    let top = offset(hwnd);
    SendMessageW(hwnd, WM_SETREDRAW, 0, 0);
    SendMessageW(hwnd, EM_SETSEL, GetWindowTextLengthW(hwnd) as _, -1);
    let added = text[old_len..]
        .replace(['\r', '\0'], "")
        .replace('\n', "\r");
    SendMessageW(hwnd, EM_REPLACESEL, 0, wide(&added).as_ptr() as _);
    let last = selection_range(hwnd).0;
    let first = text[..old_len].rfind('\n').map_or(0, |i| i + 1);
    let tail = &text[first..];
    let mut at = last.saturating_sub(rich_units(tail));
    let mut byte = base + first;
    let mut previous = text[..first]
        .strip_suffix('\n')
        .unwrap_or("")
        .rsplit('\n')
        .next()
        .unwrap_or("");
    for line in tail.split('\n') {
        let next = at + rich_units(line);
        if line.trim().is_empty() {
            paragraph(hwnd, at, 0, 0, 0, BLOCK_GAP);
        } else {
            let style = Paragraph::new(line, previous);
            let result = solve && at == 0 && style.item.is_none() && next <= 100;
            paragraph(
                hwnd,
                at,
                style.gap,
                style.indent,
                style.item.map_or(0, |m| m.indent),
                if result { 31 } else { LEADING },
            );
            if result {
                characters(hwnd, at, next, 21, true, INK);
            } else if line.starts_with("You: ") {
                characters(hwnd, at, next, 17, true, BLUE);
            } else {
                characters(hwnd, at, next, 17, false, PROSE);
                let (mut pos, mut cursor) = (at, 0);
                for span in emphasis.within(byte, line.len()) {
                    let from = pos + rich_units(&line[cursor..span.start]);
                    cursor = span.end;
                    pos = from + rich_units(&line[span]);
                    characters(hwnd, from, pos, 17, true, INK);
                }
                if let Some(marker) = style.item {
                    let after = at + rich_units(marker.prefix);
                    characters(hwnd, at, after, 17, true, BLUE);
                    if let Some(label) = marker.label {
                        characters(hwnd, after, after + rich_units(label), 17, true, INK);
                    }
                }
            }
        }
        previous = line;
        byte += line.len() + 1;
        at = next + 1;
    }
    SendMessageW(hwnd, EM_SETSEL, start, end);
    SendMessageW(hwnd, WM_SETREDRAW, 1, 0);
    measure(hwnd);
    scroll(hwnd, top);
    last
}
