// One size for the player and the windows that are drawn like it: equalizer, playlist, visualizer.
// The library and Now Playing keep their own size and stay beside them.
use super::*;
use dock::{hanging, Rect};

/// The windows with this size, in the order they make room for each other.
const SCALED: [usize; 4] = [0, 4, 2, 5];

/// `n` pixels, `z` times as big.
pub(super) fn by(n: i32, z: f64) -> i32 {
    (n as f64 * z).round() as i32
}
/// The saved size may be anything.
pub(super) fn sound(z: f64) -> f64 {
    if z.is_finite() { z.clamp(0.5, 2.5) } else { 1. }
}
/// The windows get these sizes. What hangs on one moves along, so that no gap changes.
fn rearrange(rects: &mut [(usize, Rect)], sizes: &[(usize, (i32, i32))]) {
    for &(i, (w, h)) in sizes {
        let (below, right) = (hanging(i, rects, true), hanging(i, rects, false));
        let Some((_, r)) = rects.iter_mut().find(|r| r.0 == i) else { continue };
        let (dw, dh) = (w - r.w, h - r.h);
        (r.w, r.h) = (w, h);
        for (j, r) in rects.iter_mut() {
            if right.contains(j) {
                r.x += dw
            }
            if below.contains(j) {
                r.y += dh
            }
        }
    }
}
/// The text and the handles in the scaled windows. In Medium the style sheets have it already.
pub(super) fn css(z: f64, skinned: bool) -> String {
    if z == 1. {
        return String::new();
    }
    let text = |n: f64| (n * z).max(7.);
    let mut css = format!(
        "#native treeview#playlist {{font-size:{:.1}px;-GtkTreeView-vertical-separator:{};\
         -GtkTreeView-expander-size:{};}}\n\
         #native #up-next-head {{font-size:{:.1}px;}}\n\
         #native button.visual-key {{font-size:{:.1}px;min-height:0;padding:0 {}px;}}\n",
        text(16.),
        by(3, z),
        by(14, z.min(1.)),
        text(14.),
        text(10.),
        by(5, z),
    );
    if skinned {
        css += &format!(
            "#native #list-scroll scrollbar.vertical slider {{min-width:{}px;min-height:{}px;}}\n",
            by(26, z),
            by(36, z),
        )
    }
    css
}

impl App {
    /// How much bigger than in Medium window `i` is drawn. (The player's own width says its size.)
    pub(super) fn zoom_of(&self, i: usize) -> f64 {
        if matches!(i, 2 | 4 | 5) { self.zoom.get() } else { 1. }
    }
    /// The corner to resize window `i` with: in a small window it must not cover the buttons.
    pub(super) fn grip_side(&self, i: usize) -> i32 {
        by(18, self.zoom_of(i).clamp(0.67, 1.))
    }
    pub(super) fn eq_size(&self) -> (i32, i32) {
        let z = self.zoom.get();
        (by(550, z), by(232, z))
    }
    /// So many pixels of window `i`, in those of a skin.
    pub(super) fn skin_x(&self, i: usize, n: i32) -> i32 {
        self.on_skin(i, (n as f64, 0.)).0
    }
    pub(super) fn on_skin(&self, i: usize, (x, y): (f64, f64)) -> (i32, i32) {
        // (a hair more, or 412.5 / 1.5 ends below the whole number)
        let on = |n: f64| (n / 2. / self.zoom_of(i) + 1e-6).floor() as i32;
        (on(x), on(y))
    }
    /// The nearest size window `i` can have on this screen.
    pub(super) fn panel_size(&self, i: usize, (w, h): (i32, i32), screen: gtk::gdk::Rectangle) -> (i32, i32) {
        let (mw, mh) = match i {
            0 => (275, 116),
            2 => (550, 222),
            3 => (720, 320),
            5 => (320, 240),
            _ => (300, 420),
        };
        let z = self.zoom_of(i);
        let (mw, mh) = (by(mw, z), by(mh, z));
        let w = w.clamp(mw, screen.width().max(mw));
        if i == 0 {
            let w = w.min(1375).min((screen.height() * 275 / 116).max(mw));
            return (w, (w * 116 + 137) / 275);
        }
        (w, h.clamp(mh, screen.height().max(mh)))
    }
    pub(super) fn set_zoom(&self, z: f64) {
        if self.zoom.replace(z) != z {
            self.theme()
        }
    }
    /// The player gets this width, and the other windows drawn like it the same size.
    pub(super) fn size_all(&self, width: i32) {
        let screen = self.area_of(0);
        let modern = self.is_modern();
        let width = if modern {
            width.clamp(275, (screen.width() - 20).max(275))
        } else {
            self.panel_size(0, (width, 232), screen).0
        };
        let hidden = self.hidden_pos.borrow().clone();
        let mut rects: Vec<(usize, Rect)> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 1)
            .map(|(i, win)| {
                let at = if win.is_visible() { None } else { hidden.get(&i).copied() };
                let (x, y) = at.unwrap_or_else(|| win.position());
                let (w, h) = (self.views[i].width_request(), self.views[i].height_request());
                (i, Rect { x, y, w, h })
            })
            .chain(self.rects().into_iter().filter(|(i, _)| *i >= self.windows.len()))
            .collect();
        let before = rects.clone();
        let z = sound(width as f64 / 550.);
        let k = z / self.zoom.replace(z);
        if modern {
            self.modern.base.set(width)
        }
        let sizes = SCALED.map(|i| {
            let r = before.iter().find(|r| r.0 == i).map_or((0, 0), |(_, r)| (r.w, r.h));
            if modern && i == 0 || self.modern_place(i).is_some() {
                return (i, self.fit_size(i));
            }
            let mut rolls = self.rolls.borrow_mut();
            let rolled = rolls.get_mut(&i).map(|r| &mut r.0);
            let high = rolled.as_ref().map_or(r.1, |h| **h);
            let full = match i {
                0 => self.panel_size(0, (width, 232), screen),
                4 => self.eq_size(),
                _ => self.panel_size(i, (by(r.0, k), by(high, k)), self.area_of(i)),
            };
            match rolled {
                Some(high) => {
                    *high = full.1;
                    (i, (full.0, self.bar_height(i)))
                }
                None => (i, full),
            }
        });
        rearrange(&mut rects, &sizes);
        for (i, (w, h)) in sizes {
            self.views[i].set_size_request(w, h);
            self.windows[i].resize(w, h);
            self.views[i].queue_draw();
            if i == 0 && !modern {
                self.resize_panel(0, w, h)
            }
        }
        // (this puts what lies on the windows in its place too)
        self.theme();
        if modern {
            self.fit_modern()
        }
        for ((i, r), (_, was)) in rects.iter().zip(&before) {
            if (r.x, r.y) == (was.x, was.y) {
                continue;
            }
            match self.docking(*i).filter(|w| w.is_visible()) {
                Some(w) => w.move_(r.x, r.y),
                None => {
                    self.hidden_pos.borrow_mut().insert(*i, (r.x, r.y));
                }
            }
        }
        // Bigger windows push others away: their titles must stay on a screen.
        let Some(d) = gtk::gdk::Display::default() else { return };
        let areas: Vec<Rect> = ui::workareas(&d).map(Rect::from).collect();
        for (i, r) in rects.iter().filter(|(i, _)| *i < self.windows.len()) {
            if self.windows[*i].is_visible() && !r.title_reachable(&areas) {
                self.fit_panel(*i, (r.x, r.y))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The windows as they are at the first start, with all of them open.
    fn first() -> Vec<(usize, Rect)> {
        let at = |i, x, y, w, h| (i, Rect { x, y, w, h });
        vec![
            at(0, 10, 10, 550, 232),
            at(2, 10, 486, 550, 408),
            at(3, 572, 10, 1030, 470),
            at(4, 10, 248, 550, 232),
            at(5, 1062, 490, 550, 308),
            at(6, 572, 490, 480, 500),
        ]
    }
    fn sizes(z: f64) -> [(usize, (i32, i32)); 4] {
        let s = |w, h| (by(w, z), by(h, z));
        [(0, s(550, 232)), (4, s(550, 232)), (2, s(550, 408)), (5, s(550, 308))]
    }

    #[test]
    fn docked_windows_stay_docked_in_every_size() {
        for z in [0.5, 1.5, 2.] {
            let mut r = first();
            rearrange(&mut r, &sizes(z));
            let get = |n: usize| r.iter().find(|r| r.0 == n).unwrap().1;
            let [player, list, library, eq, visual, now] = [0, 2, 3, 4, 5, 6].map(get);
            assert_eq!((eq.x, eq.y), (10, player.y + player.h + 6), "{z}");
            assert_eq!((list.x, list.y), (10, eq.y + eq.h + 6), "{z}");
            assert_eq!((library.x, library.y), (player.x + player.w + 12, 10), "{z}");
            assert_eq!((now.x, now.y), (list.x + list.w + 12, 490), "{z}");
            assert_eq!(visual.x, now.x + now.w + 10, "{z}");
            // these two keep their size
            assert_eq!((library.w, library.h, now.w, now.h), (1030, 470, 480, 500));
            // and back again everything is where it was
            rearrange(&mut r, &sizes(1.));
            assert_eq!(r, first(), "{z}");
        }
    }

    #[test]
    fn a_window_that_stands_alone_stays_there() {
        let mut r = first();
        r[1].1.x = 900;
        r[1].1.y = 700;
        let alone = r[1].1;
        rearrange(&mut r, &sizes(0.5));
        assert_eq!((r[1].1.x, r[1].1.y), (alone.x, alone.y));
    }

    #[test]
    fn a_broken_saved_size_is_repaired() {
        assert_eq!([f64::NAN, 0., 1., 99.].map(sound), [1., 0.5, 1., 2.5]);
    }

    #[test]
    fn medium_needs_no_style_of_its_own() {
        assert!(css(1., true).is_empty());
        assert!(css(0.5, false).contains("treeview#playlist {font-size:8.0px"));
        assert!(css(0.5, false).contains("visual-key {font-size:7.0px"));
        assert!(!css(1.5, false).contains("list-scroll") && css(1.5, true).contains("min-width:39px"));
    }
}
