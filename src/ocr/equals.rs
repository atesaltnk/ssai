//! Windows can omit an isolated equals sign even between clear digits.
//! Require two matching horizontal strokes in the unrecognized pixels.
use crate::paint::{r, R};

pub(super) fn recover(gray: &[u8], width: u32, text: &mut String, words: &mut Vec<(R, String)>) {
    if words.len() < 2 || !text.split(' ').eq(words.iter().map(|(_, s)| s.as_str())) {
        return;
    }
    let mut changed = false;
    for i in (1..words.len()).rev() {
        let (a, b) = (words[i - 1].0, words[i].0);
        if let Some(area) = strokes(gray, width as i32, a, b) {
            words.insert(i, (area, "=".into()));
            changed = true;
        }
    }
    if changed {
        *text = words
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(" ");
    }
}

fn strokes(gray: &[u8], width: i32, left: R, right: R) -> Option<R> {
    let h = left.h.max(right.h);
    let gap = right.x - left.right();
    let top = left.y.max(right.y);
    let bottom = left.bottom().min(right.bottom());
    if !(10..=128).contains(&h)
        || !(h..=3 * h).contains(&gap)
        || bottom - top < h * 3 / 4
        || left.right() < 0
        || right.x > width
        || top < 0
    {
        return None;
    }
    let mut bars: Vec<R> = Vec::new();
    for y in top..bottom {
        let start = (y * width + left.right()) as usize;
        let row = gray.get(start..start + gap as usize)?;
        let ink = |v: &u8| v.abs_diff(row[0]) > 90;
        let Some(x) = row.iter().position(ink) else {
            continue;
        };
        let end = row.iter().rposition(ink)? + 1;
        let len = (end - x) as i32;
        if x < 2
            || end + 2 > row.len()
            || len < h * 2 / 5
            || len > h
            || !row[x..end].iter().all(ink)
        {
            return None;
        }
        let x = left.right() + x as i32;
        if let Some(bar) = bars.last_mut().filter(|b| b.bottom() == y) {
            if (bar.x - x).abs() > 1 || (bar.w - len).abs() > 2 {
                return None;
            }
            bar.h += 1;
        } else {
            bars.push(r(x, y, len, 1));
        }
    }
    let [a, b] = bars.as_slice() else { return None };
    let mid = (a.y + b.bottom()) / 2;
    if (a.x - b.x).abs() > 1
        || (a.w - b.w).abs() > 2
        || (a.h - b.h).abs() > 1
        || a.h.max(b.h) > h / 5
        || b.y - a.bottom() > h / 3
        || (mid - (top + bottom) / 2).abs() > h / 5
    {
        return None;
    }
    Some(r(a.x, a.y, a.w, b.bottom() - a.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_two_matching_strokes_in_light_and_dark_text() {
        for bg in [0, 255] {
            let (a, b) = (r(0, 0, 10, 20), r(40, 0, 10, 20));
            let mut pixels = vec![bg; 50 * 20];
            assert_eq!(strokes(&pixels, 50, a, b), None);
            let bar = |y: usize| (y * 50 + 19)..(y * 50 + 31);
            pixels[bar(7)].fill(255 - bg);
            assert_eq!(strokes(&pixels, 50, a, b), None);
            pixels[bar(12)].fill(255 - bg);
            assert_eq!(strokes(&pixels, 50, a, b), Some(r(19, 7, 12, 6)));
            pixels[bar(10)].fill(255 - bg);
            assert_eq!(strokes(&pixels, 50, a, b), None);
        }
    }
}
