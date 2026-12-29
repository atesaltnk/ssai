//! Align the visible strokes of controls. GDI's text advances include side
//! bearings and descent space; the paths in a 24-unit icon also vary in size.
use super::*;

#[derive(Clone, Copy)]
struct Metrics {
    frame: R,
    ink: R,
    round_up: (bool, bool),
}

impl Metrics {
    // Measure the actual Windows raster once per control and DPI. The scratch
    // bitmap only ever contains a UI label or icon on a solid background.
    fn measure(c: &Canvas, frame: R, draw: impl FnOnce(&Canvas)) -> Self {
        let metrics = (|| unsafe {
            let buf = Buffer::new(c.dc, frame.w, frame.h)?;
            let sample = Canvas {
                dc: buf.dc,
                dpi: c.dpi,
            };
            sample.fill(frame, 0);
            draw(&sample);
            let pixels = buf.rgb()?;
            let (mut left, mut top, mut right, mut bottom) = (frame.w, frame.h, 0, 0);
            let (mut weight, mut sum_x, mut sum_y) = (0i64, 0i64, 0i64);
            for (i, rgb) in pixels.as_chunks::<3>().0.iter().enumerate() {
                let alpha = i64::from(rgb[1]);
                if alpha == 0 {
                    continue;
                }
                let x = i as i32 % frame.w;
                let y = i as i32 / frame.w;
                weight += alpha;
                sum_x += i64::from(2 * x + 1) * alpha;
                sum_y += i64::from(2 * y + 1) * alpha;
                // Half coverage excludes the faint outer antialiasing fringe.
                if alpha < 128 {
                    continue;
                }
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
            (right > left && bottom > top).then(|| Self {
                frame,
                ink: r(left, top, right - left, bottom - top),
                // When there is one spare pixel, put it on the heavier side.
                // This keeps a descender from pulling a label too far up.
                round_up: (
                    sum_x < i64::from(left + right) * weight,
                    sum_y < i64::from(top + bottom) * weight,
                ),
            })
        })();
        metrics.unwrap_or(Self {
            frame,
            ink: frame,
            round_up: (false, false),
        })
    }

    fn centered(self, face: R) -> R {
        let dx = (face.w - self.ink.w + i32::from(self.round_up.0)) / 2;
        let dy = (face.h - self.ink.h + i32::from(self.round_up.1)) / 2;
        self.frame
            .shift(face.x + dx - self.ink.x, face.y + dy - self.ink.y)
    }
}

#[derive(Default)]
struct Cache {
    dpi: u32,
    labels: Vec<(String, i32, Metrics)>,
    icons: Vec<(Icon, i32, Metrics)>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

impl Canvas {
    fn control_metrics(&self, lookup: impl FnOnce(&mut Cache) -> Metrics) -> Metrics {
        CACHE.with_borrow_mut(|cache| {
            if cache.dpi != self.dpi {
                cache.dpi = self.dpi;
                cache.labels.clear();
                cache.icons.clear();
            }
            lookup(cache)
        })
    }

    fn label_metrics(&self, label: &str, size: i32) -> Metrics {
        self.control_metrics(|cache| {
            if let Some((_, _, m)) = cache
                .labels
                .iter()
                .find(|(s, h, _)| *h == size && s == label)
            {
                return *m;
            }
            let frame = r(0, 0, self.label_width(label, size) + 2, self.p(2 * size));
            let m = Metrics::measure(self, frame, |c| {
                c.draw_text(frame, label, Font::new(size, false, c.dpi), INK, DT_LEFT)
            });
            cache.labels.push((label.into(), size, m));
            m
        })
    }

    fn icon_metrics(&self, icon: Icon, size: i32) -> Metrics {
        self.control_metrics(|cache| {
            if let Some((_, _, m)) = cache
                .icons
                .iter()
                .find(|(i, h, _)| *h == size && *i == icon)
            {
                return *m;
            }
            let frame = r(0, 0, size, size);
            let m = Metrics::measure(self, frame, |c| c.icon(frame, icon, INK));
            cache.icons.push((icon, size, m));
            m
        })
    }

    pub fn button_icon(&self, face: R, icon: Icon, side: i32, color: u32) {
        self.icon(self.icon_metrics(icon, side).centered(face), icon, color);
    }

    pub fn button_label(&self, face: R, label: &str, size: i32, color: u32) {
        let frame = self.label_metrics(label, size).centered(face);
        self.draw_text(
            frame,
            label,
            Font::new(size, false, self.dpi),
            color,
            DT_LEFT,
        );
    }

    pub fn action(&self, face: R, icon: Icon, label: &str, color: u32) {
        let size = self.p(if face.h <= self.p(34) { 17 } else { 18 });
        self.action_group(face, (icon, size, color), label, color);
    }

    pub fn action_group(&self, face: R, symbol: (Icon, i32, u32), label: &str, color: u32) {
        let (icon, size, tint) = symbol;
        let glyph = self.icon_metrics(icon, size);
        let text = self.label_metrics(label, 14);
        let gap = self.p(if face.h <= self.p(34) { 8 } else { 10 });
        // Keep the two outside margins identical. Any odd pixel stays in
        // the gap between the glyph and the label.
        let margin = (face.w - glyph.ink.w - gap - text.ink.w) / 2;
        let group = r(face.x + margin, face.y, face.w - 2 * margin, face.h);
        let (ix, tx) = if matches!(icon, Icon::Arrow) {
            (group.right() - glyph.ink.w, group.x)
        } else {
            (group.x, group.right() - text.ink.w)
        };
        let slot = |x, w| r(x, face.y, w, face.h);
        self.icon(glyph.centered(slot(ix, glyph.ink.w)), icon, tint);
        self.draw_text(
            text.centered(slot(tx, text.ink.w)),
            label,
            Font::new(14, false, self.dpi),
            color,
            DT_LEFT,
        );
        #[cfg(test)]
        assert!(
            group.x >= face.x + self.p(4),
            "Insufficient space for {label}"
        );
    }
}
