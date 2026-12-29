//! Measure the finished native controls independently of their layout metrics.
use super::*;
use crate::{ai::ACTIONS, capture::Screen};
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};

// Compare opposite margins at the half-coverage contour. One pixel of
// difference is unavoidable when the content and face have opposite parity.
fn check(c: &Canvas, face: R, colors: &[u32], name: &str) -> Vec<(i32, i32)> {
    let pixels = unsafe {
        let buf = Buffer::new(c.dc, face.w, face.h).unwrap();
        assert_ne!(
            BitBlt(buf.dc, 0, 0, face.w, face.h, c.dc, face.x, face.y, SRCCOPY),
            0
        );
        buf.rgb().unwrap()
    };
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
    assert!(!ink.is_empty(), "{name} missing at {dpi} DPI");
    let left = ink[0].0;
    let right = face.w - 1 - ink.last().unwrap().0;
    let allowed = i32::from(colors.len() == 1);
    assert!(
        (left - right).abs() <= allowed,
        "{name} at {dpi} DPI: left {left}, right {right}"
    );
    let vertical = |part: &[(i32, i32)]| {
        let top = part.iter().map(|p| p.1).min().unwrap();
        let bottom = face.h - 1 - part.iter().map(|p| p.1).max().unwrap();
        assert!(
            (top - bottom).abs() <= 1,
            "{name} at {dpi} DPI, x={}: top {top}, bottom {bottom}",
            part[0].0
        );
    };
    if colors.len() == 2 {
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
        vertical(&ink[..=at]);
        vertical(&ink[at + 1..]);
    } else {
        vertical(&ink);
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
    let left = ink[0].0;
    let right = face.w - 1 - ink.last().unwrap().0;
    let top = ink.iter().map(|p| p.1).min().unwrap();
    let bottom = face.h - 1 - ink.iter().map(|p| p.1).max().unwrap();
    assert_eq!(
        [left, right, top, bottom],
        [left; 4],
        "Send arrow at {} DPI",
        c.dpi
    );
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
            let name = format!("{button:?} hover={hot} pressed={down}");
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
                FreePlan => p.plan_box(),
                SelectProvider(_) | ChooseLength(_) => p.rect(button).inset(c.p(3)),
                _ => p.rect(button),
            };
            let palette = if hot && colors[0] == SUB {
                &[INK, INK][..colors.len()]
            } else {
                colors
            };
            let ink = check(c, face, palette, &name);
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
    p.action = Some(Action::Solve);
    for (button, colors) in [
        (New, &[PROSE, PROSE][..]),
        (Save, &[INK, INK]),
        (Return, &[SUB, SUB]),
        (Clear, &[SUB]),
        (FreePlan, &[INK]),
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
    let selected = ChooseLength(p.draft.length);
    states(&mut p, selected, &[0xbedbff]);
    p.editing = false;
    p.math_available = true;
    for b in [Settings, Close, Minimize, Maximize] {
        states(&mut p, b, &[SUB]);
    }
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
        check(c, p.rect(Copy), &[color, color], "Copy feedback");
    }
    p.copy_result = None;
    p.has_query = false;
    p.busy = true;
    p.draw(c);
    let arrow = check(c, p.send_face(), &[MUTED], "Disabled send");
    check_arrow(c, p.send_face(), &arrow);
    check(c, p.rect(Run), &[PROSE, PROSE], "Stop");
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
    p.failure.clear();
    p.composing = true;
    states(&mut p, SendPrompt, &[INK, INK]);
}

fn toolbar(c: &Canvas) {
    let mut screen = unsafe { Screen::fixture(c.dc) };
    screen.dpi = c.dpi;
    screen.work = PANEL.scale(c.dpi);
    screen.area = Some(r(0, 0, 160, 80).scale(c.dpi));
    let bar = screen.menu();
    for (id, action) in ACTIONS.iter().enumerate() {
        let face = r(6 + 116 * (id as i32 % 3), 6 + 44 * (id as i32 / 3), 116, 44)
            .scale(c.dpi)
            .shift(bar.x, bar.y);
        let mut normal = vec![];
        for (hot, down) in [(false, false), (true, false), (true, true)] {
            screen.selected = hot.then_some(id);
            screen.pressed = down.then_some(id);
            screen.toolbar(c);
            let palette = if hot { [INK, INK] } else { [BLUE, PROSE] };
            let ink = check(c, face, &palette, action.label());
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
            let bounds = PANEL.scale(dpi);
            let dc = GetDC(null_mut());
            let buffer = Buffer::new(dc, bounds.w, bounds.h).unwrap();
            ReleaseDC(null_mut(), dc);
            let c = Canvas { dc: buffer.dc, dpi };
            panel_controls(&c);
            toolbar(&c);
        }
        GdiplusShutdown(token);
    }
}
