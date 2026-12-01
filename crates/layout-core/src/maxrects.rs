//! MaxRects bin packing (Jukka Jylänki) with five placement heuristics.
//!
//! Spacing is handled by inflating each rectangle by the gap on its right/bottom
//! and the bin by the same amount, so a placed rectangle is always at least one
//! gap away from its neighbours, and never overruns the usable area.

use crate::model::{Margins, Rect, EPS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heuristic {
    BestShortSideFit,
    BestLongSideFit,
    BestAreaFit,
    BottomLeft,
    ContactPoint,
}

impl Heuristic {
    pub const ALL: [Heuristic; 5] = [
        Heuristic::BestShortSideFit,
        Heuristic::BestLongSideFit,
        Heuristic::BestAreaFit,
        Heuristic::BottomLeft,
        Heuristic::ContactPoint,
    ];
    pub fn name(&self) -> &'static str {
        match self {
            Heuristic::BestShortSideFit => "MaxRects BSSF",
            Heuristic::BestLongSideFit => "MaxRects BLSF",
            Heuristic::BestAreaFit => "MaxRects BAF",
            Heuristic::BottomLeft => "MaxRects Bottom-Left",
            Heuristic::ContactPoint => "MaxRects Contact-Point",
        }
    }
}

/// A placed label in bin-local coordinates (origin = usable area corner).
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub rect: Rect,
    pub rotated: bool,
}

pub trait Packer: Send {
    /// `whitespace` is the label's blank space per side (label orientation); packers that can
    /// use it let the label reach that far into the margin around the usable area.
    fn insert(&mut self, w: f64, h: f64, can_rotate: bool, whitespace: Margins) -> Option<Placed>;
    /// Area of the largest rectangle that is still free.
    fn largest_free_area(&self) -> f64;
    /// True if cuts can run edge to edge through the whole sheet.
    fn guillotine(&self) -> bool;
    /// Marks an already-fixed rectangle (bin-local, no gap) as occupied.
    /// Returns false when the packer cannot represent pre-placed items.
    fn reserve(&mut self, _r: Rect) -> bool { false }
}

pub struct MaxRects {
    bw: f64,
    bh: f64,
    gx: f64,
    gy: f64,
    free: Vec<Rect>,
    used: Vec<Rect>,
    heuristic: Heuristic,
    /// How far the bin reaches past the usable area on each side (the margin overlap allowed).
    lim: Margins,
    usable_w: f64,
    usable_h: f64,
}

impl MaxRects {
    /// `usable_w/h` is the printable area; `gx/gy` the required gaps.
    pub fn new(usable_w: f64, usable_h: f64, gx: f64, gy: f64, heuristic: Heuristic) -> Self {
        let bw = usable_w + gx;
        let bh = usable_h + gy;
        MaxRects {
            bw, bh, gx, gy, free: vec![Rect { x: 0.0, y: 0.0, w: bw, h: bh }], used: vec![], heuristic,
            lim: Margins::default(), usable_w, usable_h,
        }
    }

    /// Lets labels with white space reach up to `lim` (per side) past the usable area.
    /// Internal coordinates are shifted by the left/top overhang; `insert` and `reserve`
    /// still speak usable-area coordinates.
    pub fn with_overhang(mut self, lim: Margins) -> Self {
        self.lim = lim;
        self.bw = lim.left + self.usable_w + lim.right + self.gx;
        self.bh = lim.top + self.usable_h + lim.bottom + self.gy;
        self.free = vec![Rect { x: 0.0, y: 0.0, w: self.bw, h: self.bh }];
        self
    }

    fn score(&self, fr: &Rect, x: f64, y: f64, w: f64, h: f64, edges: (f64, f64, f64, f64)) -> (f64, f64) {
        match self.heuristic {
            Heuristic::BestShortSideFit => {
                let (a, b) = (fr.w - w, fr.h - h);
                (a.min(b), a.max(b))
            }
            Heuristic::BestLongSideFit => {
                let (a, b) = (fr.w - w, fr.h - h);
                (a.max(b), a.min(b))
            }
            Heuristic::BestAreaFit => (fr.area() - w * h, (fr.w - w).min(fr.h - h)),
            Heuristic::BottomLeft => (y + h, x),
            Heuristic::ContactPoint => (-self.contact(x, y, w, h, edges), 0.0),
        }
    }

    /// `edges` = (left, top, right, bottom) of the area this particular label may use.
    fn contact(&self, x: f64, y: f64, w: f64, h: f64, edges: (f64, f64, f64, f64)) -> f64 {
        let ov = |a0: f64, a1: f64, b0: f64, b1: f64| (a1.min(b1) - a0.max(b0)).max(0.0);
        let mut s = 0.0;
        if (x - edges.0).abs() < EPS || (x + w - edges.2).abs() < EPS { s += h; }
        if (y - edges.1).abs() < EPS || (y + h - edges.3).abs() < EPS { s += w; }
        for u in &self.used {
            if (u.x - (x + w)).abs() < EPS || (u.right() - x).abs() < EPS {
                s += ov(y, y + h, u.y, u.bottom());
            }
            if (u.y - (y + h)).abs() < EPS || (u.bottom() - y).abs() < EPS {
                s += ov(x, x + w, u.x, u.right());
            }
        }
        s
    }

    fn split_free(free: &Rect, used: &Rect, out: &mut Vec<Rect>) -> bool {
        if used.x >= free.right() - EPS || used.right() <= free.x + EPS
            || used.y >= free.bottom() - EPS || used.bottom() <= free.y + EPS
        {
            return false;
        }
        if used.y > free.y + EPS {
            out.push(Rect { h: used.y - free.y, ..*free });
        }
        if used.bottom() < free.bottom() - EPS {
            let y = used.bottom();
            out.push(Rect { y, h: free.bottom() - y, ..*free });
        }
        if used.x > free.x + EPS {
            out.push(Rect { w: used.x - free.x, ..*free });
        }
        if used.right() < free.right() - EPS {
            let x = used.right();
            out.push(Rect { x, w: free.right() - x, ..*free });
        }
        true
    }

    fn commit(&mut self, inflated: Rect) {
        let mut next = Vec::with_capacity(self.free.len() + 4);
        for fr in &self.free {
            if !Self::split_free(fr, &inflated, &mut next) { next.push(*fr); }
        }
        next.retain(|r| r.w > EPS && r.h > EPS);
        self.free = next;
        self.prune();
        self.used.push(inflated);
    }

    fn prune(&mut self) {
        let n = self.free.len();
        let mut keep = vec![true; n];
        for i in 0..n {
            if !keep[i] { continue; }
            for j in 0..n {
                if i == j || !keep[j] { continue; }
                let (a, b) = (&self.free[i], &self.free[j]);
                let a_in_b = a.x >= b.x - EPS && a.y >= b.y - EPS
                    && a.right() <= b.right() + EPS && a.bottom() <= b.bottom() + EPS;
                if a_in_b { keep[i] = false; break; }
            }
        }
        let mut k = keep.into_iter();
        self.free.retain(|_| k.next().unwrap());
    }
}

impl Packer for MaxRects {
    fn insert(&mut self, w: f64, h: f64, can_rotate: bool, whitespace: Margins) -> Option<Placed> {
        // (score, x, y, actual w, actual h, rotated)
        let mut best: Option<((f64, f64), f64, f64, f64, f64, bool)> = None;
        let lim = self.lim;
        for fr in &self.free {
            for rotated in [false, true] {
                if rotated && (!can_rotate || (w - h).abs() < EPS) { continue; }
                let (aw, ah) = if rotated { (h, w) } else { (w, h) };
                let ws = if rotated { whitespace.rotated_cw() } else { whitespace };
                let (iw, ih) = (aw + self.gx, ah + self.gy);
                // The part of the bin this label may occupy: the usable area plus its own white space.
                let (min_x, min_y) = (lim.left - ws.left.max(0.0).min(lim.left), lim.top - ws.top.max(0.0).min(lim.top));
                let max_right = self.bw - self.gx - (lim.right - ws.right.max(0.0).min(lim.right));
                let max_bottom = self.bh - self.gy - (lim.bottom - ws.bottom.max(0.0).min(lim.bottom));
                let (x, y) = (fr.x.max(min_x), fr.y.max(min_y));
                if x + iw > fr.right() + EPS || y + ih > fr.bottom() + EPS { continue; }
                if x + aw > max_right + EPS || y + ah > max_bottom + EPS { continue; }
                let room = Rect { x, y, w: fr.right() - x, h: fr.bottom() - y };
                let s = self.score(&room, x, y, iw, ih, (min_x, min_y, max_right + self.gx, max_bottom + self.gy));
                // Strictly-better wins; ties keep the earlier (unrotated) candidate.
                let better = match &best {
                    None => true,
                    Some((bs, ..)) => s.0 < bs.0 - EPS || ((s.0 - bs.0).abs() <= EPS && s.1 < bs.1 - EPS),
                };
                if better { best = Some((s, x, y, aw, ah, rotated)); }
            }
        }
        let (_, x, y, aw, ah, rotated) = best?;
        self.commit(Rect { x, y, w: aw + self.gx, h: ah + self.gy });
        Some(Placed { rect: Rect { x: x - lim.left, y: y - lim.top, w: aw, h: ah }, rotated })
    }

    fn reserve(&mut self, r: Rect) -> bool {
        self.commit(Rect { x: r.x + self.lim.left, y: r.y + self.lim.top, w: r.w + self.gx, h: r.h + self.gy });
        true
    }

    fn largest_free_area(&self) -> f64 {
        // Free rects include the trailing gap; subtract it so the number is usable space.
        self.free.iter().map(|r| ((r.w - self.gx).max(0.0)) * ((r.h - self.gy).max(0.0))).fold(0.0, f64::max)
    }

    fn guillotine(&self) -> bool { false }
}
