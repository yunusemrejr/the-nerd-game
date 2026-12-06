//! Ear-clipping triangulation of simple 2D polygons.

use nerd_math::Vec2;

fn cross(o: Vec2, a: Vec2, b: Vec2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    cross(a, b, p) >= -1e-9 && cross(b, c, p) >= -1e-9 && cross(c, a, p) >= -1e-9
}

/// Triangulate a simple polygon (convex or concave, either winding, no holes).
///
/// Returns index triples into `pts`, each counter-clockwise in the usual x-right, y-up sense.
/// Degenerate input (fewer than 3 points or zero area) yields no triangles.
pub fn triangulate(pts: &[Vec2]) -> Vec<[u32; 3]> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    if n < 3 {
        return out;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if area.abs() < 1e-12 {
        return out;
    }
    let mut idx: Vec<u32> = (0..n as u32).collect();
    if area < 0.0 {
        idx.reverse();
    }
    let p = |i: u32| pts[i as usize];
    while idx.len() > 3 {
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (p(ia), p(ib), p(ic));
            if cross(a, b, c) <= 1e-9 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                j != ia && j != ib && j != ic && {
                    let q = p(j);
                    // Points coincident with a corner (repeated vertices) must not block the ear.
                    q != a && q != b && q != c && in_triangle(q, a, b, c)
                }
            });
            if !blocked {
                out.push([ia, ib, ic]);
                idx.remove(k);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Self-touching or collinear leftovers: drop one vertex to guarantee progress.
            let k = (0..m)
                .min_by(|&x, &y| {
                    let f = |k: usize| {
                        cross(p(idx[(k + m - 1) % m]), p(idx[k]), p(idx[(k + 1) % m])).abs()
                    };
                    f(x).total_cmp(&f(y))
                })
                .unwrap_or(0);
            idx.remove(k);
        }
    }
    if idx.len() == 3 && cross(p(idx[0]), p(idx[1]), p(idx[2])) > 1e-9 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total_area(pts: &[Vec2], tris: &[[u32; 3]]) -> f32 {
        tris.iter()
            .map(|t| cross(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) * 0.5)
            .sum()
    }

    #[test]
    fn square_either_winding() {
        let sq = [
            Vec2::new(0.0, 0.0),
            Vec2::new(2.0, 0.0),
            Vec2::new(2.0, 2.0),
            Vec2::new(0.0, 2.0),
        ];
        let t = triangulate(&sq);
        assert_eq!(t.len(), 2);
        assert!((total_area(&sq, &t) - 4.0).abs() < 1e-5);
        let rev: Vec<Vec2> = sq.iter().rev().copied().collect();
        let t = triangulate(&rev);
        assert_eq!(t.len(), 2);
        assert!((total_area(&rev, &t) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn concave_l_shape_keeps_area_and_ccw() {
        let l = [
            Vec2::new(0.0, 0.0),
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 3.0),
            Vec2::new(0.0, 3.0),
        ];
        let t = triangulate(&l);
        assert_eq!(t.len(), 4);
        assert!((total_area(&l, &t) - 5.0).abs() < 1e-5);
        for tri in &t {
            assert!(cross(l[tri[0] as usize], l[tri[1] as usize], l[tri[2] as usize]) > 0.0);
        }
    }

    #[test]
    fn degenerate_inputs_do_not_hang() {
        assert!(triangulate(&[]).is_empty());
        assert!(triangulate(&[Vec2::ZERO, Vec2::new(1.0, 0.0)]).is_empty());
        let line = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(2.0, 0.0),
        ];
        assert!(triangulate(&line).is_empty());
        let dup = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
        ];
        assert!(triangulate(&dup).len() <= 2);
    }
}
