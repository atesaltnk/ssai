//! Answer windows use screen coordinates, including on monitors left of the primary.
use super::*;

const COMPACT_WIDTH: i32 = 380;
const READING_WIDTH: i32 = 620;

#[derive(Clone, Copy)]
pub(super) struct Placement {
    area: R,
    work: R,
}

impl Placement {
    pub(super) fn new(area: R, work: R) -> Self {
        Self { area, work }
    }

    // Choose the edge using the space for a full reading column, independent
    // of how much of the answer has arrived. Grow away from that edge.
    fn fit(self, dpi: u32, min: R, width: i32, height: i32) -> R {
        let Self { area, work } = self;
        let left = area.x - work.x;
        let right = work.right() - area.right();
        let above = area.y - work.y;
        let below = work.bottom() - area.bottom();
        let side = left.max(right);
        let vertical = above.max(below);
        let w = width.max(min.w).min(work.w);
        let h = height.max(min.h).min(work.h);

        // A full-width side can take the entire monitor height. Prefer a
        // wider column above or below to squeezing prose into a narrow strip.
        if side >= min.w
            && (side >= px(READING_WIDTH, dpi)
                || vertical < min.h + px(4 * crate::answer::LEADING, dpi))
        {
            let w = w.min(side);
            let x = if right >= left {
                area.right()
            } else {
                area.x - w
            };
            return r(x, area.y, w, h).inside(work);
        }
        if vertical >= min.h {
            let h = h.min(vertical);
            let y = if below >= above {
                area.bottom()
            } else {
                area.y - h
            };
            return r(area.x + (area.w - w) / 2, y, w, h).inside(work);
        }

        // Even the smallest window overlaps the capture. A corner minimizes
        // overlap on both axes; leave the rest of the answer scrollable.
        let w = min.w.min(work.w);
        let h = min.h.min(work.h);
        let x = if right >= left {
            work.right() - w
        } else {
            work.x
        };
        let y = if below >= above {
            work.bottom() - h
        } else {
            work.y
        };
        r(x, y, w, h)
    }

    pub(super) fn initial(self, view: &Panel) -> R {
        let (w, h) = if view.composing {
            (PANEL.w, PANEL.h)
        } else {
            (COMPACT_WIDTH, 0)
        };
        self.fit(view.dpi, view.minimum(), px(w, view.dpi), px(h, view.dpi))
    }
}

impl App {
    // First and final batches can change the text control, footer or math
    // layout. Between them the reader already measures each appended batch.
    pub(super) unsafe fn layout_answer(&mut self) {
        // An OCR recovery editor can replace a compact answer even after the
        // user has moved the loading window and taken over its placement.
        if !self.view.editing && self.view.preview && self.view.bounds().h < self.view.minimum().h {
            let mut size = self.view.bounds();
            size.h = self.view.minimum().h;
            self.view.resized = Some(size);
            if self.placement.is_none() {
                self.fit_view();
            }
        }
        self.move_controls();
        self.fit_answer();
    }

    unsafe fn needs_wider_column(&self) -> bool {
        if self.view.preview || !self.view.failure.is_empty() {
            return true;
        }
        if !self.view.has_output() {
            return false;
        }
        if self.view.bounds().w > px(COMPACT_WIDTH, self.view.dpi)
            || self.view.pretty && self.math.overflow
        {
            return true;
        }
        // Widen only when the text wraps. A list of short lines needs
        // height, but gets no benefit from a wider column.
        let lines = SendMessageW(self.text, EM_GETLINECOUNT, 0, 0) as usize;
        lines > 2 && lines > self.view.answer.split('\n').count()
    }

    pub(super) unsafe fn fit_answer(&mut self) {
        let Some(place) = self.placement else { return };
        if self.view.editing
            || self.view.maximized.is_some()
            || self.view.has_history
            || IsIconic(self.panel) != 0
        {
            return;
        }
        let size = self.view.bounds();
        let dpi = self.view.dpi;
        let min = self.view.minimum();
        let mut dest = place.initial(&self.view);
        if !self.view.composing {
            // Widen at most once per response. Avoid resizing for every word
            // or oscillating when a wider column wraps onto fewer lines.
            if self.needs_wider_column() {
                dest = place.fit(dpi, min, px(READING_WIDTH, dpi), min.h);
            }
            if dest.w != size.w {
                self.view.resized = Some(r(0, 0, dest.w, size.h.max(min.h)));
                self.move_controls();
            }
            let content = if !self.view.has_output() {
                0
            } else if self.view.pretty {
                self.math.height()
            } else if self.styled() {
                reader::height(self.panel)
            } else {
                self.plain_height()
            };
            let controls = self.view.bounds().h - self.view.answer_rect().h;
            dest = place.fit(dpi, min, dest.w, controls + content + px(4, dpi));
        }
        let mut current = RECT::default();
        GetWindowRect(self.panel, &mut current);
        if current.left == dest.x
            && current.top == dest.y
            && current.right == dest.right()
            && current.bottom == dest.bottom()
        {
            return;
        }
        self.view.resized = Some(r(0, 0, dest.w, dest.h));
        self.view.hover = None;
        SetWindowPos(
            self.panel,
            null_mut(),
            dest.x,
            dest.y,
            dest.w,
            dest.h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        self.move_controls();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::MIN_ANSWER;

    #[test]
    fn window_touches_the_free_edge_and_grows_away_from_the_capture() {
        for dpi in [96, 120, 144, 192] {
            let work = r(-1600, -80, 1600, 1000).scale(dpi);
            let min = MIN_ANSWER.scale(dpi);
            for (i, area) in [
                r(-1500, 90, 380, 700),
                r(-480, 90, 380, 700),
                r(-1500, 550, 1400, 150),
                r(-1500, 50, 1400, 150),
                r(-1500, 0, 1050, 900),
            ]
            .into_iter()
            .enumerate()
            {
                let area = area.scale(dpi);
                let place = Placement::new(area, work);
                for (w, h) in [(380, 290), (620, 480), (620, 3000)] {
                    let a = place.fit(dpi, min, px(w, dpi), px(h, dpi));
                    assert_eq!(a.inside(work), a);
                    assert!(a.w >= min.w && a.h >= min.h);
                    match i {
                        0 | 4 => assert_eq!(a.x, area.right()),
                        1 => assert_eq!(a.right(), area.x),
                        2 => assert_eq!(a.bottom(), area.y),
                        _ => assert_eq!(a.y, area.bottom()),
                    }
                    if i == 2 || i == 3 {
                        assert_eq!(a.x, area.centered(a.w, a.h).x);
                    }
                }
            }
        }
    }

    #[test]
    fn tight_workspace_uses_every_available_pixel_before_overlapping() {
        let work = r(20, 40, 1200, 800);
        for x in [0, 20, 100, 359, 360, 500] {
            for y in [10, 40, 180, 275, 276, 400] {
                for right in [750, 880, 881, 1100, 1220, 1400] {
                    for bottom in [510, 604, 605, 840, 920] {
                        let area = r(x, y, right - x, bottom - y);
                        let min = r(0, 0, 340, 236);
                        let a = Placement::new(area, work).fit(96, min, 620, 1800);
                        assert_eq!(a.inside(work), a);
                        let overlap = |b: R| {
                            (b.right().min(right) - b.x.max(x)).max(0)
                                * (b.bottom().min(bottom) - b.y.max(y)).max(0)
                        };
                        for dx in [work.x, work.right() - min.w] {
                            for dy in [work.y, work.bottom() - min.h] {
                                assert!(overlap(a) <= overlap(min.shift(dx, dy)), "{a:?} {area:?}");
                            }
                        }
                        if overlap(a) == 0 {
                            assert!(
                                a.right() == x || a.x == right || a.bottom() == y || a.y == bottom
                            );
                        }
                    }
                }
            }
        }
    }
}
