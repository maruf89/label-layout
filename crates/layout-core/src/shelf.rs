//! Shelf (row) packer. Produces layouts that can be cut with straight
//! edge-to-edge cuts: first along the rows, then between labels in each row.

use crate::maxrects::{Packer, Placed};
use crate::model::{Margins, Rect, EPS};

struct Shelf {
    y: f64,
    h: f64,
    cursor: f64,
}

pub struct Shelves {
    bw: f64,
    bh: f64,
    gx: f64,
    gy: f64,
    shelves: Vec<Shelf>,
    next_y: f64,
}

impl Shelves {
    pub fn new(usable_w: f64, usable_h: f64, gx: f64, gy: f64) -> Self {
        Shelves { bw: usable_w + gx, bh: usable_h + gy, gx, gy, shelves: vec![], next_y: 0.0 }
    }
}

impl Packer for Shelves {
    // Rows stay inside the usable area: white space overlap is left to MaxRects.
    fn insert(&mut self, w: f64, h: f64, can_rotate: bool, _whitespace: Margins) -> Option<Placed> {
        // (waste, shelf index or None for new shelf, actual w, actual h, rotated)
        let mut best: Option<(f64, Option<usize>, f64, f64, bool)> = None;
        for rotated in [false, true] {
            if rotated && (!can_rotate || (w - h).abs() < EPS) { continue; }
            let (aw, ah) = if rotated { (h, w) } else { (w, h) };
            let (iw, ih) = (aw + self.gx, ah + self.gy);
            for (i, s) in self.shelves.iter().enumerate() {
                if s.h + EPS >= ih && s.cursor + iw <= self.bw + EPS {
                    let waste = s.h - ih;
                    if best.as_ref().map_or(true, |b| waste < b.0 - EPS) {
                        best = Some((waste, Some(i), aw, ah, rotated));
                    }
                }
            }
        }
        if best.is_none() {
            // Open a new shelf with the orientation that wastes the least height.
            for rotated in [false, true] {
                if rotated && (!can_rotate || (w - h).abs() < EPS) { continue; }
                let (aw, ah) = if rotated { (h, w) } else { (w, h) };
                let (iw, ih) = (aw + self.gx, ah + self.gy);
                if iw <= self.bw + EPS && self.next_y + ih <= self.bh + EPS {
                    if best.as_ref().map_or(true, |b| ih < b.0 - EPS) {
                        best = Some((ih, None, aw, ah, rotated));
                    }
                }
            }
        }
        let (_, slot, aw, ah, rotated) = best?;
        let (iw, ih) = (aw + self.gx, ah + self.gy);
        let (x, y) = match slot {
            Some(i) => {
                let s = &mut self.shelves[i];
                let p = (s.cursor, s.y);
                s.cursor += iw;
                p
            }
            None => {
                let y = self.next_y;
                self.shelves.push(Shelf { y, h: ih, cursor: iw });
                self.next_y += ih;
                (0.0, y)
            }
        };
        Some(Placed { rect: Rect { x, y, w: aw, h: ah }, rotated })
    }

    fn largest_free_area(&self) -> f64 {
        let below = (self.bw - self.gx) * (self.bh - self.next_y - self.gy).max(0.0);
        let beside = self.shelves.iter()
            .map(|s| (self.bw - s.cursor - self.gx).max(0.0) * (s.h - self.gy).max(0.0))
            .fold(0.0, f64::max);
        below.max(beside)
    }

    fn guillotine(&self) -> bool { true }
}
