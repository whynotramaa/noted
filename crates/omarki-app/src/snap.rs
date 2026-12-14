//! Snapping for canvas resizes: the size a drag lands on, and the guides that show why.
//!
//! Resizing in flow layout does not pin an edge. A box in a centred parent grows both ways, one
//! at the end of a row grows backwards. Each axis therefore carries `k`, the share of the size
//! change that moves the start edge back (0 pinned start, 0.5 centred, 1 pinned end), measured
//! from the live layout while the drag runs. With it, every feature of the box (start, centre,
//! end) is a straight line in the new size, and snapping solves for the size that puts one of
//! them on a target line.

/// One axis of the box being resized, as it was when the drag started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub pos0: f32,
    pub size0: f32,
    pub k: f32,
}

impl Axis {
    /// Where the feature at fraction `f` (0 start, 0.5 centre, 1 end) sits for a given size.
    fn feature(&self, f: f32, size: f32) -> f32 {
        self.pos0 + self.k * self.size0 + (f - self.k) * size
    }
}

/// The snapped size for `raw`, or `raw` itself when nothing is within `tol` design units.
/// `lines` are positions on this axis (edges and centres of the parent and siblings); `sizes`
/// are the siblings' sizes on this axis, so equal sizes snap too.
pub fn size(raw: f32, a: Axis, lines: &[f32], sizes: &[f32], tol: f32) -> f32 {
    let mut best: Option<(f32, f32)> = None;
    let mut offer = |dist: f32, size: f32| {
        if dist <= tol && size >= 1.0 && best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, size));
        }
    };
    for f in [0.0, 0.5, 1.0] {
        let slope = f - a.k;
        if slope.abs() < 1e-3 {
            continue;
        }
        let at = a.feature(f, raw);
        for &t in lines {
            offer((at - t).abs(), (t - a.pos0 - a.k * a.size0) / slope);
        }
    }
    for &s in sizes {
        offer((raw - s).abs(), s);
    }
    best.map_or(raw, |(_, s)| s)
}

/// Rounds a measured `k` to the anchors flow layout actually produces.
pub fn anchor(k: f32) -> f32 {
    [0.0, 0.5, 1.0]
        .into_iter()
        .min_by(|a, b| (a - k).abs().total_cmp(&(b - k).abs()))
        .unwrap_or(0.0)
}

/// A guide segment in design units. `size` marks an equal-size match: it is drawn beside the
/// box it measures rather than through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub size: bool,
}

/// The features of a box on an axis that a resize moves: all but the pinned one.
pub fn moving(a: Axis) -> Vec<f32> {
    [0.0, 0.5, 1.0]
        .into_iter()
        .filter(|f| (f - a.k).abs() > 1e-3)
        .collect()
}

/// Guides between the box `n` (`[x, y, w, h]`) and each target box it lines up with, within
/// `eps`. Only the features in `moving` (per axis, fractions as in [`moving`]) count: an axis
/// the drag leaves alone, or an edge that stays put, is aligned by layout, not by the user.
/// `sized` targets (the siblings) also report equal sizes on a moving axis.
pub fn guides(
    n: [f32; 4],
    targets: &[([f32; 4], bool)],
    moving: [&[f32]; 2],
    eps: f32,
) -> Vec<Guide> {
    let feats = |b: [f32; 4], i: usize| [b[i], b[i] + b[i + 2] / 2.0, b[i] + b[i + 2]];
    let mut out = Vec::new();
    for &(t, sized) in targets {
        for axis in [0, 1] {
            if moving[axis].is_empty() {
                continue;
            }
            let other = 1 - axis;
            let lo = n[other].min(t[other]);
            let hi = (n[other] + n[other + 2]).max(t[other] + t[other + 2]);
            let mine = moving[axis].iter().map(|f| n[axis] + f * n[axis + 2]);
            for p in mine {
                if feats(t, axis).iter().any(|q| (p - q).abs() <= eps) {
                    let (a, b) = if axis == 0 {
                        ([p, lo], [p, hi])
                    } else {
                        ([lo, p], [hi, p])
                    };
                    let g = Guide { a, b, size: false };
                    if !out.contains(&g) {
                        out.push(g);
                    }
                }
            }
            if sized && (n[axis + 2] - t[axis + 2]).abs() <= eps {
                for b in [n, t] {
                    // Along the near side, above for widths and left for heights, clear of the
                    // size label that sits under the selection.
                    let edge = b[other];
                    let (s, e) = (b[axis], b[axis] + b[axis + 2]);
                    let (a, z) = if axis == 0 {
                        ([s, edge], [e, edge])
                    } else {
                        ([edge, s], [edge, e])
                    };
                    out.push(Guide {
                        a,
                        b: z,
                        size: true,
                    });
                }
            }
        }
    }
    out
}

/// A measured distance in design units, from `a` to `b` (a horizontal or vertical segment).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub value: f32,
    /// How far both boxes reach across the gap's line (y for a horizontal gap, x for a
    /// vertical one), so a label too wide for the gap can sit clear of them.
    pub span: [f32; 2],
}

fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> Option<f32> {
    let (lo, hi) = (a0.max(b0), a1.min(b1));
    (hi > lo).then_some((lo + hi) / 2.0)
}

/// The gap from `n` to the nearest box on each side that shares some of its height (for left
/// and right) or width (for above and below). Touching or overlapping boxes have no gap.
pub fn gaps(n: [f32; 4], others: &[[f32; 4]]) -> Vec<Gap> {
    let [x, y, w, h] = n;
    let mut best: [Option<Gap>; 4] = [None; 4];
    let mut offer = |i: usize, g: Gap| {
        if g.value >= 0.5 && best[i].is_none_or(|b| g.value < b.value) {
            best[i] = Some(g);
        }
    };
    for &[tx, ty, tw, th] in others {
        let sy = [y.min(ty), (y + h).max(ty + th)];
        let sx = [x.min(tx), (x + w).max(tx + tw)];
        if let Some(my) = overlap(y, y + h, ty, ty + th) {
            offer(
                0,
                Gap {
                    a: [x + w, my],
                    b: [tx, my],
                    value: tx - (x + w),
                    span: sy,
                },
            );
            offer(
                1,
                Gap {
                    a: [tx + tw, my],
                    b: [x, my],
                    value: x - (tx + tw),
                    span: sy,
                },
            );
        }
        if let Some(mx) = overlap(x, x + w, tx, tx + tw) {
            offer(
                2,
                Gap {
                    a: [mx, y + h],
                    b: [mx, ty],
                    value: ty - (y + h),
                    span: sx,
                },
            );
            offer(
                3,
                Gap {
                    a: [mx, ty + th],
                    b: [mx, y],
                    value: y - (ty + th),
                    span: sx,
                },
            );
        }
    }
    best.into_iter().flatten().collect()
}

/// Redlines from `n` to `t`, as Alt-hover shows them: to each inner edge when `t` contains `n`,
/// otherwise across the gap on each axis where the two are apart.
pub fn measure(n: [f32; 4], t: [f32; 4]) -> Vec<Gap> {
    let [x, y, w, h] = n;
    let [tx, ty, tw, th] = t;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let mut out = Vec::new();
    let sy = [y.min(ty), (y + h).max(ty + th)];
    let sx = [x.min(tx), (x + w).max(tx + tw)];
    let mut push = |a: [f32; 2], b: [f32; 2]| {
        let value = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
        let span = if a[1] == b[1] { sy } else { sx };
        if value >= 0.5 {
            out.push(Gap { a, b, value, span });
        }
    };
    let inside = tx <= x && ty <= y && tx + tw >= x + w && ty + th >= y + h;
    if inside {
        push([tx, cy], [x, cy]);
        push([x + w, cy], [tx + tw, cy]);
        push([cx, ty], [cx, y]);
        push([cx, y + h], [cx, ty + th]);
        return out;
    }
    let my = overlap(y, y + h, ty, ty + th).unwrap_or(cy);
    let mx = overlap(x, x + w, tx, tx + tw).unwrap_or(cx);
    if tx >= x + w {
        push([x + w, my], [tx, my]);
    } else if tx + tw <= x {
        push([tx + tw, my], [x, my]);
    }
    if ty >= y + h {
        push([mx, y + h], [mx, ty]);
    } else if ty + th <= y {
        push([mx, ty + th], [mx, y]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINNED: Axis = Axis {
        pos0: 100.0,
        size0: 50.0,
        k: 0.0,
    };

    #[test]
    fn end_edge_snaps_onto_a_line() {
        assert_eq!(size(97.0, PINNED, &[200.0], &[], 4.0), 100.0);
        assert_eq!(size(90.0, PINNED, &[200.0], &[], 4.0), 90.0);
    }

    #[test]
    fn centre_snaps_when_the_edge_is_far() {
        // Centre at 100 + w/2; a line at 160 wants w = 120.
        assert_eq!(size(118.0, PINNED, &[160.0], &[], 4.0), 120.0);
    }

    #[test]
    fn centred_box_moves_both_edges() {
        let a = Axis {
            pos0: 100.0,
            size0: 50.0,
            k: 0.5,
        };
        // Centre stays at 125; the end edge reaches 200 at w = 150, the start edge reaches 50 too.
        assert_eq!(size(148.0, a, &[200.0], &[], 4.0), 150.0);
        assert_eq!(size(147.0, a, &[50.0], &[], 4.0), 150.0);
    }

    #[test]
    fn equal_sizes_snap_and_the_nearest_target_wins() {
        assert_eq!(size(63.0, PINNED, &[], &[64.0], 4.0), 64.0);
        assert_eq!(size(63.0, PINNED, &[162.5], &[64.0], 4.0), 62.5);
    }

    #[test]
    fn gaps_pick_the_nearest_neighbour_per_side() {
        let g = gaps(
            [100.0, 0.0, 50.0, 20.0],
            &[
                [170.0, 0.0, 10.0, 20.0],
                [300.0, 0.0, 10.0, 20.0],
                [0.0, 0.0, 88.0, 20.0],
                [100.0, 500.0, 10.0, 10.0],
            ],
        );
        let v: Vec<f32> = g.iter().map(|g| g.value).collect();
        assert_eq!(v, vec![20.0, 12.0, 480.0]);
    }

    #[test]
    fn redlines_measure_inside_and_apart() {
        let inner = measure([10.0, 20.0, 30.0, 40.0], [0.0, 0.0, 100.0, 100.0]);
        let v: Vec<f32> = inner.iter().map(|g| g.value).collect();
        assert_eq!(v, vec![10.0, 60.0, 20.0, 40.0]);
        let apart = measure([0.0, 0.0, 10.0, 10.0], [30.0, 50.0, 10.0, 10.0]);
        let v: Vec<f32> = apart.iter().map(|g| g.value).collect();
        assert_eq!(v, vec![20.0, 40.0]);
    }

    #[test]
    fn anchors_round_to_flow_cases() {
        assert_eq!(anchor(0.04), 0.0);
        assert_eq!(anchor(0.47), 0.5);
        assert_eq!(anchor(0.9), 1.0);
    }

    #[test]
    fn guides_span_both_boxes() {
        let all: &[f32] = &[0.0, 0.5, 1.0];
        let g = guides(
            [0.0, 0.0, 100.0, 20.0],
            &[([100.0, 50.0, 40.0, 20.0], true)],
            [all, all],
            0.5,
        );
        assert!(g.contains(&Guide {
            a: [100.0, 0.0],
            b: [100.0, 70.0],
            size: false
        }));
        // Same height: a size mark beside each box.
        assert_eq!(g.iter().filter(|g| g.size).count(), 2);
        // Width-only drag with the start edge pinned: the shared heights and the start edge are
        // layout's doing and draw nothing.
        let end: &[f32] = &[0.5, 1.0];
        let g = guides(
            [0.0, 0.0, 100.0, 20.0],
            &[([0.0, 50.0, 40.0, 20.0], true)],
            [end, &[]],
            0.5,
        );
        assert!(g.is_empty());
    }
}
