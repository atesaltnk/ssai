//! Measure the finished native controls independently of their layout metrics.
use super::*;
use crate::{ai::ACTIONS, capture::Screen};
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};

fn pixels(c: &Canvas, face: R) -> Vec<u8> {
    unsafe {
        let buf = Buffer::new(c.dc, face.w, face.h).unwrap();
        assert_ne!(
            BitBlt(buf.dc, 0, 0, face.w, face.h, c.dc, face.x, face.y, SRCCOPY),
            0
        );
        buf.rgb().unwrap()
    }
}

fn margins(c: &Canvas, face: R, ink: &[(i32, i32)], name: &str) -> [i32; 4] {
    assert!(!ink.is_empty(), "{name} missing at {} DPI", c.dpi);
    [
        ink.iter().map(|p| p.0).min().unwrap(),
        face.w - 1 - ink.iter().map(|p| p.0).max().unwrap(),
        ink.iter().map(|p| p.1).min().unwrap(),
        face.h - 1 - ink.iter().map(|p| p.1).max().unwrap(),
    ]
}

fn centered(c: &Canvas, name: &str, edges: [i32; 4]) {
    let [left, right, top, bottom] = edges;
    println!("{} DPI {name}: {edges:?}", c.dpi);
    assert_eq!(
        (left, top),
        (right, bottom),
        "{name} at {} DPI: {edges:?}",
        c.dpi
    );
}

// Both arcs have the same geometry but very different contrast against the
// dark tile. Normalize to each color before comparing the half-coverage edges.
pub(crate) fn mark(c: &Canvas, a: R, small_shell: bool, name: &str) {
    assert_eq!(a.w, a.h);
    let data = pixels(c, a);
    let rgb = |x, y| data.as_chunks::<3>().0[(y * a.w + x) as usize].map(i32::from);
    let silver = rgb(a.w / 2, a.h / 2)[2];
    let blue = if small_shell {
        (2 * a.h / 3..9 * a.h / 10)
            .flat_map(|y| (a.w / 3..2 * a.w / 3).map(move |x| rgb(x, y)[2]))
            .max()
            .unwrap()
    } else {
        149
    };
    let mut symbol = vec![];
    let mut dot = vec![];
    for y in 0..a.h {
        for x in 0..a.w {
            let [red, _, b] = rgb(x, y);
            let peak = if 2 * (red - 9) > b - 22 { silver } else { blue };
            if 2 * (b - 22) >= peak - 22 {
                symbol.push((x, y));
                let dx = 2 * x + 1 - a.w;
                let dy = 2 * y + 1 - a.h;
                if 9 * (dx * dx + dy * dy) < a.w * a.w {
                    dot.push((x, y));
                }
            }
        }
    }
    centered(c, name, margins(c, a, &symbol, name));
    let core = margins(c, a, &dot, name);
    println!("{} DPI {name} dot: {core:?}", c.dpi);
    assert_eq!(core, [core[0]; 4], "{name} center dot at {} DPI", c.dpi);
}

fn branding(c: &Canvas) {
    let mut p = Panel::new(Default::default());
    p.dpi = c.dpi;
    p.draw(c);
    let side = c.p(TITLE_HEIGHT) - 2 * c.p(13);
    let tile = r(c.p(15), c.p(13), side, side);
    mark(c, tile, false, "Settings logo");
    let width = p.logo_rect().w;
    let letters = r(tile.right(), tile.y, width - side, side);
    let ink: Vec<_> = pixels(c, letters)
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, rgb)| rgb[1] > 135)
        .map(|(i, _)| (i as i32 % letters.w, i as i32 / letters.w))
        .collect();
    let [gap, right, top, bottom] = margins(c, letters, &ink, "Lettering");
    assert!(
        gap > 0 && right == 0 && top == bottom,
        "SSAI lettering at {} DPI",
        c.dpi
    );
    let edge = unsafe { GetPixel(c.dc, tile.x, tile.y + side / 2) };
    assert!((edge & 255) < 12, "Missing left tile edge at {} DPI", c.dpi);
    let mut screen = unsafe { Screen::fixture(c.dc) };
    screen.dpi = c.dpi;
    unsafe {
        screen.draw(c.dc, screen.bounds.rect());
    }
    let side = c.p(50) - 2 * c.p(10);
    let x = (screen.work.w - c.p(332)) / 2 + c.p(12);
    let y = c.p(32) + c.p(10);
    mark(c, r(x, y, side, side), false, "Capture logo");
    let key = r(226, 13, 36, 24).scale(c.dpi).shift(x - c.p(12), c.p(32));
    check(c, key, &[PROSE], Content::Label, "Esc");
}

// Settings rows and status indicators have no border to discard. Read the
// entire slot, including the outermost pixels of narrow strokes.
fn slot(c: &Canvas, face: R, background: u32, color: u32, name: &str) {
    let threshold = ((background >> 8) & 255) + ((color >> 8) & 255);
    let ink: Vec<_> = pixels(c, face)
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, rgb)| u32::from(rgb[1]) * 2 >= threshold)
        .map(|(i, _)| (i as i32 % face.w, i as i32 / face.w))
        .collect();
    centered(c, name, margins(c, face, &ink, name));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    Icon,
    Label,
    IconFirst,
    IconLast,
}

fn check(c: &Canvas, face: R, colors: &[u32], content: Content, name: &str) -> Vec<(i32, i32)> {
    let pixels = pixels(c, face);
    let green = |x, y| i32::from(pixels[((y * face.w + x) * 3 + 1) as usize]);
    let mut ink: Vec<(i32, i32)> = Vec::new();
    let pad = c.p(3);
    let mut color = colors[0];
    for x in pad..face.w - pad {
        // Inactive toolbar icons have a different tint from the text.
        if ink.last().is_some_and(|p| x - p.0 > c.p(7)) {
            color = *colors.last().unwrap();
        }
        for y in pad..face.h - pad {
            // Sample each row to account for the button gradient. Use the
            // middle color channel to exclude ClearType's colored fringes.
            let bg = green(pad, y).max(green(face.w - pad - 1, y));
            if 2 * green(x, y) >= bg + ((color >> 8) & 255) as i32 {
                ink.push((x, y));
            }
        }
    }
    let dpi = c.dpi;
    let edges = margins(c, face, &ink, name);
    let [left, right, top, bottom] = edges;
    if matches!(content, Content::IconFirst | Content::IconLast) {
        // The widest blank run separates the symbol and label in either order.
        let (at, gap) = ink
            .windows(2)
            .enumerate()
            .max_by_key(|(_, p)| p[1].0 - p[0].0)
            .unwrap();
        assert!(
            gap[1].0 - gap[0].0 >= c.p(7),
            "{name} missing gap at {dpi} DPI"
        );
        let (first, second) = ink.split_at(at + 1);
        let (glyph, label) = if content == Content::IconFirst {
            (first, second)
        } else {
            (second, first)
        };
        let [_, _, gt, gb] = margins(c, face, glyph, name);
        let [_, _, lt, lb] = margins(c, face, label, name);
        centered(c, name, [left, right, gt, gb]);
        assert!(
            (lt - lb).abs() <= 1,
            "{name} label at {dpi} DPI: {lt}, {lb}"
        );
    } else if content == Content::Icon {
        centered(c, name, edges);
    } else {
        // A line of native text can have the opposite parity to its face.
        assert!(
            (left - right).abs() <= 1 && (top - bottom).abs() <= 1,
            "{name} label at {dpi} DPI: {edges:?}"
        );
    }
    ink
}

fn stationary(reference: &[(i32, i32)], ink: &[(i32, i32)], name: &str) {
    // Allow occasional edge pixels to cross the threshold as colors change.
    let same = ink
        .iter()
        .filter(|p| reference.binary_search(p).is_ok())
        .count();
    assert!(
        same * 100 >= 95 * ink.len().max(reference.len()),
        "{name} shifted on hover or press"
    );
}

fn check_arrow(c: &Canvas, face: R, ink: &[(i32, i32)]) {
    let edges = margins(c, face, ink, "Send");
    assert_eq!(edges, [edges[0]; 4], "Send arrow at {} DPI", c.dpi);
}

fn panel_controls(c: &Canvas) {
    let mut p = Panel::new(Default::default());
    p.dpi = c.dpi;
    p.answer = "Example".into();
    p.has_query = true;
    p.saved_key = true;
    p.draft.provider = Provider::Groq;
    p.result_provider = Provider::Groq;
    p.groq_confirmed = true;
    let states = |p: &mut Panel, button, colors: &[u32]| {
        let mut normal = vec![];
        for (hot, down) in [(false, false), (true, false), (true, true)] {
            p.hover = hot.then_some(button);
            p.pressed = down.then_some(button);
            p.draw(c);
            let variant = match button {
                Maximize if p.maximized.is_some() => "Restore",
                Close if p.maximized.is_some() => "Close maximized",
                Minimize if p.maximized.is_some() => "Minimize maximized",
                New if p.needs_key => "Capture area",
                Save if p.needs_key => "Save & send",
                Save if p.action.is_some() => "Save & return",
                Return if p.needs_key => "Back",
                Language if p.answers => "Translate menu",
                Run if p.busy => "Stop",
                Run if p.preview => "Retry image",
                Copy if p.action == Some(Action::Read) => "Copy text",
                _ => "",
            };
            let label = if variant.is_empty() {
                format!("{button:?}")
            } else {
                variant.into()
            };
            let name = format!("{label} hover={hot} pressed={down}");
            let content = match button {
                GetKey | SendText | Privacy => Content::IconLast,
                Clear | FreePlan | Language | Settings | Send | Minimize | Maximize | Close => {
                    Content::Icon
                }
                Save | New | Return | Run | Copy | SendPrompt => Content::IconFirst,
                _ => Content::Label,
            };
            let face = match button {
                Send => {
                    let a = p.send_face();
                    // Locate the blue face inside the larger hit target.
                    let slot = p.rect(Send);
                    let blue = |x, y| unsafe { (GetPixel(c.dc, x, y) >> 16) & 255 > 60 };
                    let xs =
                        (slot.x + 1..slot.right() - 1).filter(|&x| blue(x, slot.y + slot.h / 2));
                    let ys =
                        (slot.y + 1..slot.bottom() - 1).filter(|&y| blue(slot.x + slot.w / 2, y));
                    assert!(
                        xs.eq(a.x..a.right()) && ys.eq(a.y..a.bottom()),
                        "{name}: face mismatch at {} DPI",
                        c.dpi
                    );
                    a
                }
                Language => {
                    let a = p.rect(Language);
                    r(a.right() - c.p(40), a.y, c.p(40), a.h)
                }
                FreePlan => p.plan_box(),
                SelectProvider(_) | ChooseLength(_) => p.rect(button).inset(c.p(3)),
                _ => p.rect(button),
            };
            let palette = if hot && colors[0] == SUB && button != Language {
                &[INK, INK][..colors.len()]
            } else {
                colors
            };
            let ink = check(c, face, palette, content, &name);
            if button == Send {
                check_arrow(c, face, &ink);
            }
            if hot {
                stationary(&normal, &ink, &name);
            } else {
                normal = ink;
            }
        }
        p.hover = None;
        p.pressed = None;
    };
    states(&mut p, Save, &[INK, INK]);
    p.draft.provider = Provider::OpenRouter;
    states(&mut p, SelectProvider(Provider::OpenRouter), &[0xbedbff]);
    p.draft.provider = Provider::Groq;
    p.action = Some(Action::Solve);
    for (button, colors) in [
        (New, &[PROSE, PROSE][..]),
        (Save, &[INK, INK]),
        (Return, &[SUB, SUB]),
        (Clear, &[SUB]),
        (FreePlan, &[INK]),
        (Language, &[SUB]),
        (GetKey, &[BLUE, BLUE]),
        (SelectProvider(Provider::Groq), &[0xbedbff]),
        (General, &[INK]),
    ] {
        states(&mut p, button, colors);
    }
    p.saved_key = false;
    p.remove_key = true;
    states(&mut p, UndoKey, &[BLUE]);
    p.remove_key = false;
    p.needs_key = true;
    states(&mut p, Save, &[INK, INK]);
    states(&mut p, New, &[PROSE, PROSE]);
    states(&mut p, Return, &[SUB, SUB]);
    p.needs_key = false;
    p.answers = true;
    states(&mut p, Answers, &[INK]);
    states(&mut p, Language, &[SUB]);
    for length in Length::ALL {
        p.draft.length = length;
        states(&mut p, ChooseLength(length), &[0xbedbff]);
    }
    p.editing = false;
    p.math_available = true;
    for b in [Settings, Close, Minimize, Maximize] {
        states(&mut p, b, &[SUB]);
    }
    p.maximized = Some(PANEL.scale(c.dpi));
    for b in [Close, Minimize, Maximize] {
        states(&mut p, b, &[SUB]);
    }
    p.maximized = None;
    states(&mut p, MathMode, &[BLUE]);
    p.pretty = true;
    states(&mut p, MathMode, &[BLUE]);
    p.pretty = false;
    states(&mut p, Send, &[INK]);
    states(&mut p, Run, &[PROSE, PROSE]);
    states(&mut p, Copy, &[INK, INK]);
    for (success, color) in [(true, SUCCESS), (false, WARNING)] {
        p.copy_result = Some(success);
        p.draw(c);
        check(
            c,
            p.rect(Copy),
            &[color, color],
            Content::IconFirst,
            if success { "Copied" } else { "Copy failed" },
        );
    }
    p.copy_result = None;
    p.has_query = false;
    p.busy = true;
    p.draw(c);
    let arrow = check(c, p.send_face(), &[MUTED], Content::Icon, "Disabled send");
    check_arrow(c, p.send_face(), &arrow);
    states(&mut p, Run, &[PROSE, PROSE]);
    p.busy = false;
    p.math_available = false;
    p.action = Some(Action::Read);
    states(&mut p, Copy, &[INK, INK]);
    p.action = Some(Action::Solve);
    p.preview = true;
    states(&mut p, Run, &[PROSE, PROSE]);
    states(&mut p, SendText, &[INK, INK]);
    p.preview = false;
    p.answer.clear();
    p.failure = crate::ai::PRIVACY_MESSAGE.into();
    states(&mut p, Privacy, &[PROSE, PROSE]);
    check(
        c,
        p.rect(Copy),
        &[MUTED, MUTED],
        Content::IconFirst,
        "Disabled copy",
    );
    let body = p.body();
    slot(
        c,
        r(body.x, body.y + c.p(1), c.p(18), c.p(18)),
        BG,
        WARNING,
        "Result error",
    );
    p.failure.clear();
    p.composing = true;
    states(&mut p, SendPrompt, &[INK, INK]);
}

fn keycaps(c: &Canvas) {
    let mut p = Panel::new(Default::default());
    p.dpi = c.dpi;
    let row = p.rect(Record);
    for shortcut in [
        p.draft.shortcut,
        crate::settings::Shortcut {
            modifiers: 0,
            key: 0x73,
        },
    ] {
        p.draft.shortcut = shortcut;
        let mut end = row.right();
        for label in shortcut.label().rsplit(" + ") {
            let width = (c.label_width(label, 12) + c.p(20)).max(c.p(32));
            let key = r(end - width, row.y, width, row.h).centered(width, c.p(28));
            let mut normal = vec![];
            for (hot, down) in [(false, false), (true, false), (true, true)] {
                p.hover = hot.then_some(Record);
                p.pressed = down.then_some(Record);
                p.draw(c);
                let ink = check(
                    c,
                    key,
                    &[if hot { INK } else { PROSE }],
                    Content::Label,
                    label,
                );
                if hot {
                    stationary(&normal, &ink, label);
                } else {
                    normal = ink;
                }
            }
            end = key.x - c.p(6);
        }
    }
}

fn indicators(c: &Canvas) {
    let mut p = Panel::new(Default::default());
    p.dpi = c.dpi;
    p.saved_key = true;
    p.draft.provider = Provider::OpenRouter;
    p.draw(c);
    for (b, name) in [
        (Record, "Shortcut"),
        (Language, "Answer language"),
        (SelectProvider(Provider::OpenRouter), "Provider"),
        (GetKey, "API key"),
    ] {
        let a = p.rect(b);
        slot(c, r(c.p(INNER), a.y, c.p(20), a.h), GROUP, BLUE, name);
    }
    let field = p.place(KEY_BOX);
    slot(
        c,
        r(field.x + c.p(14), field.y, c.p(18), field.h),
        INPUT,
        SUCCESS,
        "Saved key",
    );
    let status = |y, color, name| slot(c, r(MARGIN, y, 18, 26).scale(c.dpi), BG, color, name);
    status(353, MUTED, "General info");
    status(379, MUTED, "Offline OCR");
    p.error = "Example".into();
    p.draw(c);
    status(353, WARNING, "General alert");
    p.answers = true;
    p.draw(c);
    for (y, h, name) in [
        (70, 36, "Length"),
        (126, 36, "Translate to"),
        (190, 38, "Custom prompt"),
    ] {
        slot(c, p.place(r(INNER, y, 20, h)), GROUP, BLUE, name);
    }
    let note = p.place(r(MARGIN, 371, 18, 38));
    slot(c, note, BG, WARNING, "Answers alert");
    p.error.clear();
    p.draw(c);
    slot(c, note, BG, MUTED, "Answers info");
    for answers in [true, false] {
        p.answers = answers;
        let i = p.language_index();
        let a = p.rect(LanguageItem(i));
        for cursor in [i, (i + 1) % LANGUAGES.len()] {
            p.language_cursor = Some(cursor);
            p.draw(c);
            slot(
                c,
                r(a.x, a.y, c.p(32), a.h),
                if cursor == i { ACTIVE } else { GROUP },
                BLUE,
                "Language check",
            );
        }
    }
    p.language_cursor = None;
    p.editing = false;
    p.answer = "Example".into();
    for action in ACTIONS {
        p.action = Some(action);
        p.draw(c);
        check(
            c,
            p.action_mark(),
            &[BLUE],
            Content::Icon,
            &format!("Title {action:?}"),
        );
        let row = p.rect(Run);
        slot(
            c,
            r(p.answer_area().x, row.y, c.p(18), row.h),
            BG,
            MUTED,
            if action == Action::Read {
                "Device"
            } else {
                "Cloud"
            },
        );
    }
    p.busy = true;
    let a = p.action_mark();
    for angle in (0..360).step_by(4) {
        p.activity_angle = angle;
        p.draw_mark(c, a);
        let ink = check(
            c,
            a,
            &[ACTIVE_EDGE],
            Content::Icon,
            &format!("Ring {angle}"),
        );
        assert_eq!(margins(c, a, &ink, "Ring"), [c.p(8); 4], "Ring at {angle}°");
    }
}

fn toolbar(c: &Canvas, columns: i32, width: i32) {
    let mut screen = unsafe { Screen::fixture(c.dc) };
    screen.dpi = c.dpi;
    screen.work = r(0, 0, width, PANEL.h).scale(c.dpi);
    screen.area = Some(r(0, 0, 160, 80).scale(c.dpi));
    let bar = screen.menu();
    assert_eq!(bar.w, c.p(12 + 116 * columns));
    for (id, action) in ACTIONS.iter().enumerate() {
        let face = r(
            6 + 116 * (id as i32 % columns),
            6 + 44 * (id as i32 / columns),
            116,
            44,
        )
        .scale(c.dpi)
        .shift(bar.x, bar.y);
        let mut normal = vec![];
        for (hot, down) in [(false, false), (true, false), (true, true)] {
            screen.selected = hot.then_some(id);
            screen.pressed = down.then_some(id);
            screen.toolbar(c);
            let palette = if hot { [INK, INK] } else { [BLUE, PROSE] };
            let ink = check(c, face, &palette, Content::IconFirst, action.label());
            if hot {
                stationary(&normal, &ink, action.label());
            } else {
                normal = ink;
            }
        }
    }
}

#[test]
fn native_centering() {
    unsafe {
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        for dpi in [96, 120, 144, 168, 192] {
            let bounds = r(0, 0, 760, PANEL.h).scale(dpi);
            let dc = GetDC(null_mut());
            let buffer = Buffer::new(dc, bounds.w, bounds.h).unwrap();
            ReleaseDC(null_mut(), dc);
            let c = Canvas { dc: buffer.dc, dpi };
            branding(&c);
            indicators(&c);
            keycaps(&c);
            panel_controls(&c);
            for (columns, width) in [(1, 160), (2, 300), (3, 520), (6, 760)] {
                toolbar(&c, columns, width);
            }
        }
        GdiplusShutdown(token);
    }
}
