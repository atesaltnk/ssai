//! Native display math. The EDIT keeps a parallel, selectable Unicode version.
//! Only complete expressions are typeset. Oversize or unsupported expressions
//! fall back to the same readable text used by Copy answer.
use super::{
    argument, atom, group, math, matrix, matrix_rows, rich_units, symbol, Formula, Paragraph,
    BLOCK_GAP, LEADING,
};
use crate::paint::*;
use windows::Win32::{Foundation::RECT, Graphics::Gdi::HDC, UI::Controls::RichEdit as re};
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::SendMessageW,
};

enum Mark {
    Text(String, i32),
    Rule,
    Rich(RichParagraph),
    Paragraph(String),
    Accent(String),
}

// Ask the same Rich Edit that holds the selectable answer to lay out the
// prose between equations. This keeps mixed weights, font fallback and word
// wrapping together without changing its selection or scroll position.
struct RichParagraph {
    reader: HWND,
    range: re::CHARRANGE,
}

impl RichParagraph {
    fn format(&self, c: &Canvas, area: R, draw: bool) -> Option<i32> {
        let dpi = c.dpi as i32;
        let rect = RECT {
            right: area.w * 1440 / dpi,
            bottom: 1440 * 2048,
            ..Default::default()
        };
        let mut range = re::FORMATRANGE {
            hdc: HDC(c.dc),
            hdcTarget: HDC(c.dc),
            rc: rect,
            rcPage: rect,
            chrg: self.range,
        };
        unsafe {
            let saved = SaveDC(c.dc);
            if saved == 0 {
                return None;
            }
            // EM_FORMATRANGE works in twips and ignores the control's zoom.
            let base = GetDeviceCaps(c.dc, LOGPIXELSY as _);
            SetMapMode(c.dc, MM_ANISOTROPIC);
            SetWindowExtEx(c.dc, base, base, std::ptr::null_mut());
            SetViewportExtEx(c.dc, dpi, dpi, std::ptr::null_mut());
            SetViewportOrgEx(c.dc, area.x, area.y, std::ptr::null_mut());
            let end = SendMessageW(
                self.reader,
                re::EM_FORMATRANGE,
                draw as _,
                (&mut range as *mut _) as _,
            );
            // Free the formatting cache before the next DC or paragraph.
            SendMessageW(self.reader, re::EM_FORMATRANGE, 0, 0);
            RestoreDC(c.dc, saved);
            (end >= self.range.cpMax as isize && range.rc.bottom > 0)
                .then(|| (range.rc.bottom * dpi + 1439) / 1440)
        }
    }
}

#[derive(Default)]
struct Block {
    w: i32,
    h: i32,
    marks: Vec<(R, Mark)>,
}

impl Block {
    fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            marks: Vec::new(),
        }
    }
    fn put(&mut self, child: Self, x: i32, y: i32) {
        self.marks.extend(
            child
                .marks
                .into_iter()
                .map(|(rect, kind)| (rect.shift(x, y), kind)),
        );
    }
    fn rule(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.marks.push((r(x, y, w, h), Mark::Rule));
    }
    fn text(c: &Canvas, text: &str, size: i32) -> Self {
        let mut b = Self::new(c.text_width(text, size) + c.p(2), c.p(size + 7));
        b.marks
            .push((r(0, 0, b.w, b.h), Mark::Text(text.into(), size)));
        b
    }
    fn row(c: &Canvas, children: Vec<Self>) -> Self {
        let gap = c.p(3);
        let width = children.iter().map(|b| b.w + gap).sum::<i32>() - gap;
        let height = children.iter().map(|b| b.h).max().unwrap_or(0);
        let mut row = Self::new(width.max(0), height);
        let mut x = 0;
        for child in children {
            let (w, h) = (child.w, child.h);
            row.put(child, x, (height - h) / 2);
            x += w + gap;
        }
        row
    }
}

fn operand(c: &Canvas, s: &mut &str, size: i32, depth: usize) -> Option<Block> {
    *s = s.trim_start();
    let value = if s.starts_with('{') {
        expression(c, group(s)?, size, depth + 1)?
    } else {
        Block::text(c, &argument(s, depth)?, size)
    };
    // An empty argument, e.g. \sqrt{}, has no height for the radical.
    (value.h > 0).then_some(value)
}

fn fraction(c: &Canvas, s: &mut &str, size: i32, depth: usize) -> Option<Block> {
    let size = (size - 2).max(13);
    let num = operand(c, s, size, depth)?;
    let den = operand(c, s, size, depth)?;
    let pad = c.p(4);
    let y = num.h + pad;
    let w = num.w.max(den.w) + 2 * pad;
    let mut b = Block::new(w, y + pad + den.h);
    let (nx, dx) = ((w - num.w) / 2, (w - den.w) / 2);
    b.put(num, nx, 0);
    b.rule(0, y, w, c.p(1));
    b.put(den, dx, y + pad);
    Some(b)
}

fn root(c: &Canvas, s: &mut &str, size: i32, depth: usize) -> Option<Block> {
    let mut degree = None;
    *s = s.trim_start();
    if let Some(t) = s.strip_prefix('[') {
        let (n, rest) = t.split_once(']')?;
        degree = Some(Block::text(c, &math(n, depth + 1), 12));
        *s = rest;
    }
    let value = operand(c, s, size, depth)?;
    let shift = degree.as_ref().map_or(0, |b| (b.w - c.p(6)).max(0));
    let x = shift + c.p(19);
    let h = value.h + c.p(6);
    let mut b = Block::new(x + value.w + c.p(3), h);
    if let Some(degree) = degree {
        b.put(degree, 0, 0);
    }
    let stroke = c.p(1);
    let top = c.p(2);
    let bottom = h - c.p(3);
    let mid = (bottom + top) * 3 / 5;
    // Draw the radical at the height of its operand, including nested fractions.
    for y in top..=bottom {
        let dx = (bottom - y) * c.p(8) / (bottom - top);
        b.rule(shift + c.p(8) + dx, y, stroke + 1, 1);
        if y >= mid {
            b.rule(
                shift + c.p(8) - (bottom - y) * c.p(6) / (bottom - mid),
                y,
                stroke + 1,
                1,
            );
        }
    }
    b.rule(shift, mid, c.p(4), stroke);
    b.rule(x - c.p(3), top, b.w - x + c.p(3), stroke);
    b.put(value, x, c.p(5));
    Some(b)
}

fn integral(c: &Canvas, s: &mut &str, name: &str, depth: usize) -> Option<Block> {
    let (mut lower, mut upper) = (None, None);
    *s = s.trim_start().trim_start_matches(r"\limits");
    for _ in 0..2 {
        *s = s.trim_start();
        let Some(rest) = s.strip_prefix(['_', '^']) else {
            break;
        };
        let dest = if s.starts_with('_') {
            &mut lower
        } else {
            &mut upper
        };
        *s = rest;
        *dest = Some(Block::text(c, &argument(s, depth)?, 13));
    }
    let sign = Block::text(c, symbol(name)?, 38);
    let x = sign.w - c.p(2);
    let w = lower
        .iter()
        .chain(upper.iter())
        .map(|b| b.w)
        .max()
        .unwrap_or(0);
    let mut b = Block::new(x + w + c.p(2), c.p(51));
    b.put(sign, 0, c.p(3));
    if let Some(hi) = upper {
        b.put(hi, x, 0);
    }
    if let Some(lo) = lower {
        b.put(lo, x - c.p(5), c.p(31));
    }
    Some(b)
}

fn grid(c: &Canvas, s: &mut &str, size: i32, depth: usize) -> Option<Block> {
    let env = group(s)?;
    if !matrix(env) {
        return None;
    }
    let cells = matrix_rows(s, env)?;
    let n = cells.len();
    let cols = cells.first()?.len();
    if n > 12 || cols > 12 || cells.iter().any(|row| row.len() != cols) {
        return None;
    }
    let gap = c.p(12);
    let mut widths = vec![0; cols];
    let mut heights = vec![0; n];
    let mut blocks = Vec::new();
    for (i, row) in cells.iter().enumerate() {
        for (j, cell) in row.iter().enumerate() {
            let block = expression(c, cell, size, depth + 1)?;
            widths[j] = widths[j].max(block.w);
            heights[i] = heights[i].max(block.h);
            blocks.push(block);
        }
    }
    let w = widths.iter().sum::<i32>() + gap * (cols as i32 + 1);
    let h = heights.iter().sum::<i32>() + c.p(4) * (n as i32 + 1);
    let mut b = Block::new(w, h);
    let mut y = c.p(4);
    let mut blocks = blocks.into_iter();
    for height in heights {
        let mut x = gap;
        for &width in &widths {
            let child = blocks.next()?;
            let (left, top) = (x + (width - child.w) / 2, y + (height - child.h) / 2);
            b.put(child, left, top);
            x += width + gap;
        }
        y += height + c.p(4);
    }
    let stroke = c.p(1);
    for side in [false, true] {
        let edge = |offset| if side { w - offset - stroke } else { offset };
        if env == "pmatrix" {
            for y in 0..h {
                let proportion = 2.0 * y as f64 / h as f64 - 1.;
                let offset = (proportion.powi(2) * c.p(6) as f64).round() as i32;
                b.rule(edge(offset), y, stroke, 1);
            }
        } else {
            b.rule(edge(0), 0, stroke, h);
            if env == "Vmatrix" {
                b.rule(edge(c.p(3)), 0, stroke, h);
            }
            if !matches!(env, "vmatrix" | "Vmatrix") {
                for y in [0, h - stroke] {
                    b.rule(if side { w - c.p(7) } else { 0 }, y, c.p(7), stroke);
                }
            }
        }
    }
    Some(b)
}

fn expression(c: &Canvas, mut s: &str, size: i32, depth: usize) -> Option<Block> {
    if depth > 8 {
        return None;
    }
    let mut children = Vec::new();
    let mut plain = String::new();
    let flush = |text: &mut String, children: &mut Vec<Block>| {
        let rendered = math(text, depth);
        if !rendered.is_empty() {
            children.push(Block::text(c, &rendered, size));
        }
        text.clear();
    };
    while !s.is_empty() {
        let before = s;
        if let Some(cmd) = s.strip_prefix('\\') {
            let len = cmd.bytes().take_while(u8::is_ascii_alphabetic).count();
            let name = &cmd[..len];
            if matches!(
                name,
                "frac"
                    | "dfrac"
                    | "tfrac"
                    | "sqrt"
                    | "int"
                    | "iint"
                    | "iiint"
                    | "oint"
                    | "begin"
                    | "boxed"
            ) {
                flush(&mut plain, &mut children);
                s = &cmd[len..];
                children.push(match name {
                    "sqrt" => root(c, &mut s, size, depth)?,
                    "int" | "iint" | "iiint" | "oint" => integral(c, &mut s, name, depth)?,
                    "begin" => grid(c, &mut s, size, depth)?,
                    "boxed" => operand(c, &mut s, size, depth)?,
                    _ => fraction(c, &mut s, size, depth)?,
                });
                continue;
            }
        }
        atom(&mut s, depth)?;
        plain.push_str(&before[..before.len() - s.len()]);
    }
    flush(&mut plain, &mut children);
    Some(Block::row(c, children))
}

#[derive(Default)]
pub struct Page {
    pub formulas: Vec<Formula>,
    pub offset: i32,
    pub overflow: bool,
    dpi: u32,
    body: Block,
}

impl Page {
    pub fn height(&self) -> i32 {
        self.body.h
    }

    pub fn prepare(
        &mut self,
        c: &Canvas,
        viewport: R,
        history: impl FnOnce() -> String,
        text: &str,
        reader: HWND,
    ) {
        let width = viewport.w;
        if self.dpi == c.dpi && self.body.w == width {
            return;
        }
        let mut page = Block::new(width, 0);
        let transcript = history();
        if !transcript.is_empty() {
            paragraph(c, &mut page, &transcript, reader, 0);
            page.h += c.p(BLOCK_GAP);
            if self.dpi == 0 {
                // Reserve room for the reply in a compact follow-up window.
                let context = (viewport.h - c.p(80)).clamp(0, c.p(50));
                self.offset = (page.h - context).max(0);
            }
        }
        self.dpi = c.dpi;
        self.overflow = false;
        let mut cursor = 0;
        let mut start = rich_units(&transcript);
        for formula in &self.formulas {
            let Some(block) = expression(c, &formula.source, 20, 0).filter(|b| b.h > 0) else {
                continue;
            };
            if block.w > width {
                self.overflow = true;
                continue;
            }
            paragraph(
                c,
                &mut page,
                &text[cursor..formula.range.start],
                reader,
                start,
            );
            let (x, h) = ((width - block.w) / 2, block.h);
            page.put(block, x, page.h + c.p(10));
            page.h += h + c.p(20);
            start += rich_units(&text[cursor..formula.range.end]);
            cursor = formula.range.end;
        }
        paragraph(c, &mut page, &text[cursor..], reader, start);
        self.body = page;
    }

    pub fn draw(&self, c: &Canvas, area: R) {
        unsafe {
            SaveDC(c.dc);
            IntersectClipRect(c.dc, area.x, area.y, area.right(), area.bottom());
        }
        for (rect, kind) in &self.body.marks {
            let a = rect.shift(area.x, area.y - self.offset);
            if a.bottom() <= area.y || a.y >= area.bottom() {
                continue;
            }
            match kind {
                Mark::Text(text, size) => c.text(a, text, *size, false, INK, DT_CENTER),
                Mark::Rich(paragraph) => {
                    paragraph.format(c, a, true);
                }
                Mark::Paragraph(text) => {
                    c.draw_text(a, text, Font::prose(c.dpi), PROSE, DT_WORDBREAK)
                }
                Mark::Accent(text) => c.text(a, text, 17, true, BLUE, DT_WORDBREAK),
                Mark::Rule => c.fill(a, INK),
            }
        }
        unsafe {
            RestoreDC(c.dc, -1);
        }
    }
}

fn paragraph(c: &Canvas, page: &mut Block, text: &str, reader: HWND, start: usize) {
    let trimmed = text.trim_start_matches(['\r', '\n']);
    let start = start + rich_units(&text[..text.len() - trimmed.len()]);
    let text = trimmed.trim_end_matches(['\r', '\n']);
    if text.is_empty() {
        return;
    }
    if !reader.is_null() {
        let block = RichParagraph {
            reader,
            range: re::CHARRANGE {
                cpMin: start as _,
                cpMax: (start + rich_units(text)) as _,
            },
        };
        let mut area = r(0, page.h, page.w, 0);
        if let Some(height) = block.format(c, area, false) {
            area.h = height;
            page.marks.push((area, Mark::Rich(block)));
            page.h += height;
            return;
        }
    }
    // The standard EDIT fallback has no character formatting.
    let font = Font::prose(c.dpi);
    let bold = Font::new(17, true, c.dpi);
    let mut previous = "";
    for line in text.lines() {
        if line.trim().is_empty() {
            page.h += c.p(BLOCK_GAP);
            previous = "";
            continue;
        }
        let style = Paragraph::new(line, previous);
        previous = line;
        let question = line.starts_with("You: ");
        page.h += c.p(style.gap);
        let (x, body) = if let Some(m) = style.item {
            let x = c.p(m.indent);
            page.marks
                .push((r(0, page.h, x, c.p(LEADING)), Mark::Accent(m.prefix.into())));
            (x, line[m.prefix.len()..].trim_start())
        } else {
            (c.p(style.indent), line)
        };
        let width = (page.w - x).max(1);
        let mut rect = r(0, 0, width, 0).rect();
        unsafe {
            let old = SelectObject(c.dc, if question { bold.0 } else { font.0 });
            DrawTextW(
                c.dc,
                wide(body).as_ptr(),
                -1,
                &mut rect,
                DT_CALCRECT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL,
            );
            SelectObject(c.dc, old);
        }
        let height = (rect.bottom + c.p(2)).max(c.p(LEADING));
        let mark = if question {
            Mark::Accent(body.into())
        } else {
            Mark::Paragraph(body.into())
        };
        page.marks.push((r(x, page.h, width, height), mark));
        page.h += height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_and_oversize_expressions_fall_back_to_text() {
        unsafe {
            let dc = GetDC(std::ptr::null_mut());
            let c = Canvas { dc, dpi: 96 };
            for source in [
                r"\sqrt{}",
                r"\sqrt{\sqrt{}}",
                r"\frac{a}",
                r"\begin{pmatrix}1&2\\3\end{pmatrix}",
            ] {
                assert!(expression(&c, source, 20, 0).is_none(), "{source}");
            }
            for source in [
                r"\boxed{\frac{a}{\sqrt{3}}}",
                r"\int_{-1}^{\infty} x^2 dx",
                r"\begin{pmatrix}1&2\\3&4\end{pmatrix}",
            ] {
                let b = expression(&c, source, 20, 0).unwrap();
                assert!(b.h > 40 && b.w > 0);
                let plain = math(source, 0);
                let mut page = Page::default();
                page.formulas.push(Formula {
                    range: 0..plain.len(),
                    source: source.into(),
                });
                let viewport = r(0, 0, b.w, b.h);
                page.prepare(
                    &c,
                    r(0, 0, b.w - 1, b.h),
                    String::new,
                    &plain,
                    std::ptr::null_mut(),
                );
                assert!(page.overflow);
                assert!(matches!(&page.body.marks[..],[(_,Mark::Paragraph(line))] if *line==plain));
                page.prepare(&c, viewport, String::new, &plain, std::ptr::null_mut());
                assert!(!page.overflow);
                assert!(page.body.marks.len() > 1);
            }
            ReleaseDC(std::ptr::null_mut(), dc);
        }
    }
}
