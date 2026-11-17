//! MaxRects bin packing (Jukka Jylänki) with five placement heuristics.
//!
//! Spacing is handled by inflating each rectangle by the gap on its right/bottom
//! and the bin by the same amount, so a placed rectangle is always at least one
//! gap away from its neighbours, and never overruns the usable area.

use crate::model::{Rect, EPS};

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
    fn insert(&mut self, w: f64, h: f64, can_rotate: bool) -> Option<Placed>;
    /// Area of the largest rectangle that is still free.
    fn largest_free_area(&self) -> f64;
    /// True if cuts can run edge to edge through the whole sheet.
    fn guillotine(&self) -> bool;
}

pub struct MaxRects {
    bw: f64,
    bh: f64,
    gx: f64,
    gy: f64,
    free: Vec<Rect>,
    used: Vec<Rect>,
    heuristic: Heuristic,
}

impl MaxRects {
    /// `usable_w/h` is the printable area; `gx/gy` the required gaps.
    pub fn new(usable_w: f64, usable_h: f64, gx: f64, gy: f64, heuristic: Heuristic) -> Self {
        let bw = usable_w + gx;
        let bh = usable_h + gy;
        MaxRects { bw, bh, gx, gy, free: vec![Rect { x: 0.0, y: 0.0, w: bw, h: bh }], used: vec![], heuristic }
    }

    fn score(&self, fr: &Rect, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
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
            Heuristic::ContactPoint => (-self.contact(x, y, w, h), 0.0),
        }
    }

    fn contact(&self, x: f64, y: f64, w: f64, h: f64) -> f64 {
        let ov = |a0: f64, a1: f64, b0: f64, b1: f64| (a1.min(b1) - a0.max(b0)).max(0.0);
        let mut s = 0.0;
        if x < EPS || (x + w - self.bw).abs() < EPS { s += h; }
        if y < EPS || (y + h - self.bh).abs() < EPS { s += w; }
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
    fn insert(&mut self, w: f64, h: f64, can_rotate: bool) -> Option<Placed> {
        // (score, x, y, actual w, actual h, rotated)
        let mut best: Option<((f64, f64), f64, f64, f64, f64, bool)> = None;
        for fr in &self.free {
            for rotated in [false, true] {
                if rotated && (!can_rotate || (w - h).abs() < EPS) { continue; }
                let (aw, ah) = if rotated { (h, w) } else { (w, h) };
                let (iw, ih) = (aw + self.gx, ah + self.gy);
                if fr.w + EPS < iw || fr.h + EPS < ih { continue; }
                let s = self.score(fr, fr.x, fr.y, iw, ih);
                // Strictly-better wins; ties keep the earlier (unrotated) candidate.
                let better = match &best {
                    None => true,
                    Some((bs, ..)) => s.0 < bs.0 - EPS || ((s.0 - bs.0).abs() <= EPS && s.1 < bs.1 - EPS),
                };
                if better { best = Some((s, fr.x, fr.y, aw, ah, rotated)); }
            }
        }
        let (_, x, y, aw, ah, rotated) = best?;
        let inflated = Rect { x, y, w: aw + self.gx, h: ah + self.gy };
        let mut next = Vec::with_capacity(self.free.len() + 4);
        for fr in &self.free {
            if !Self::split_free(fr, &inflated, &mut next) { next.push(*fr); }
        }
        next.retain(|r| r.w > EPS && r.h > EPS);
        self.free = next;
        self.prune();
        self.used.push(inflated);
        Some(Placed { rect: Rect { x, y, w: aw, h: ah }, rotated })
    }

    fn largest_free_area(&self) -> f64 {
        // Free rects include the trailing gap; subtract it so the number is usable space.
        self.free.iter().map(|r| ((r.w - self.gx).max(0.0)) * ((r.h - self.gy).max(0.0))).fold(0.0, f64::max)
    }

    fn guillotine(&self) -> bool { false }
}
