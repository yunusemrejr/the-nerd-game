//! Least-squares fitting of sketched curves.
use crate::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveKind {
    Line,
    Parabola,
    Circle,
    Sine,
    Exponential,
}

/// A curve and the interval over which it was drawn. Line equations use
/// `a*x + b*y + c = 0`, so vertical lines remain representable.
#[derive(Clone, Debug, PartialEq)]
pub enum FittedCurve {
    Line {
        a: f64,
        b: f64,
        c: f64,
        start: Vec2,
        end: Vec2,
    },
    Parabola {
        a: f64,
        b: f64,
        c: f64,
        min_x: f64,
        max_x: f64,
    },
    Sine {
        amplitude: f64,
        frequency: f64,
        phase: f64,
        offset: f64,
        min_x: f64,
        max_x: f64,
    },
    Exponential {
        a: f64,
        k: f64,
        offset: f64,
        min_x: f64,
        max_x: f64,
    },
    Circle {
        center: Vec2,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        closed: bool,
    },
}

/// Fit the requested family. Invalid, non-finite, or degenerate strokes fail.
pub fn fit_curve(points: &[Vec2], kind: CurveKind) -> Option<FittedCurve> {
    if points.len() < 3 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return None;
    }
    match kind {
        CurveKind::Line => line(points),
        CurveKind::Parabola => parabola(points),
        CurveKind::Circle => circle(points),
        CurveKind::Sine => sine(points),
        CurveKind::Exponential => exponential(points),
    }
}

fn line(points: &[Vec2]) -> Option<FittedCurve> {
    let n = points.len() as f64;
    let mean = Vec2::new(
        points.iter().map(|p| p.x).sum::<f64>() / n,
        points.iter().map(|p| p.y).sum::<f64>() / n,
    );
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in points {
        let x = p.x - mean.x;
        let y = p.y - mean.y;
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    if xx + yy < 1e-20 {
        return None;
    }
    let theta = 0.5 * (2.0 * xy).atan2(xx - yy);
    let (dx, dy) = (theta.cos(), theta.sin());
    let (a, b) = (-dy, dx);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in points {
        let t = (p.x - mean.x) * dx + (p.y - mean.y) * dy;
        lo = lo.min(t);
        hi = hi.max(t);
    }
    Some(FittedCurve::Line {
        a,
        b,
        c: -a * mean.x - b * mean.y,
        start: Vec2::new(mean.x + lo * dx, mean.y + lo * dy),
        end: Vec2::new(mean.x + hi * dx, mean.y + hi * dy),
    })
}

// Partial pivoting and a scale-relative guard reject singular systems.
fn solve(mut m: [[f64; 4]; 3]) -> Option<[f64; 3]> {
    let scale = m
        .iter()
        .flat_map(|r| r[..3].iter())
        .fold(0.0_f64, |a, x| a.max(x.abs()));
    if !scale.is_finite() || scale == 0.0 {
        return None;
    }
    for col in 0..3 {
        let pivot = (col..3).max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))?;
        if m[pivot][col].abs() <= scale * 1e-12 {
            return None;
        }
        m.swap(col, pivot);
        let div = m[col][col];
        for value in &mut m[col][col..] {
            *value /= div;
        }
        let pivot_row = m[col];
        for (row, values) in m.iter_mut().enumerate() {
            if row == col {
                continue;
            }
            let f = values[col];
            for (value, pivot) in values[col..].iter_mut().zip(&pivot_row[col..]) {
                *value -= f * pivot;
            }
        }
    }
    let result = [m[0][3], m[1][3], m[2][3]];
    result.iter().all(|v| v.is_finite()).then_some(result)
}

fn regression(rows: impl Iterator<Item = ([f64; 3], f64)>) -> Option<[f64; 3]> {
    let mut m = [[0.0; 4]; 3];
    for (basis, value) in rows {
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += basis[i] * basis[j];
            }
            m[i][3] += basis[i] * value;
        }
    }
    solve(m)
}

fn parabola(points: &[Vec2]) -> Option<FittedCurve> {
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let mid = (min_x + max_x) * 0.5;
    let scale = (max_x - min_x) * 0.5;
    if !scale.is_finite() || scale < 1e-10 {
        return None;
    }
    let [a, b, c] = regression(points.iter().map(|p| {
        let x = (p.x - mid) / scale;
        ([x * x, x, 1.0], p.y)
    }))?;
    let a = a / (scale * scale);
    let b = b / scale - 2.0 * a * mid;
    let c = c - a * mid * mid - b * mid;
    Some(FittedCurve::Parabola {
        a,
        b,
        c,
        min_x,
        max_x,
    })
}

fn circle(points: &[Vec2]) -> Option<FittedCurve> {
    let n = points.len() as f64;
    let origin = Vec2::new(
        points.iter().map(|p| p.x).sum::<f64>() / n,
        points.iter().map(|p| p.y).sum::<f64>() / n,
    );
    let [a, b, c] = regression(points.iter().map(|p| {
        let x = p.x - origin.x;
        let y = p.y - origin.y;
        ([x, y, 1.0], -(x * x + y * y))
    }))?;
    let center = Vec2::new(origin.x - a * 0.5, origin.y - b * 0.5);
    let r2 = (a * a + b * b) * 0.25 - c;
    if !r2.is_finite() || r2 <= 1e-20 {
        return None;
    }
    let radius = r2.sqrt();
    let angle = |p: &Vec2| (p.y - center.y).atan2(p.x - center.x);
    let start_angle = angle(&points[0]);
    let mut previous = start_angle;
    let mut sweep = 0.0;
    for p in &points[1..] {
        let current = angle(p);
        let mut delta = current - previous;
        if delta > std::f64::consts::PI {
            delta -= std::f64::consts::TAU;
        }
        if delta < -std::f64::consts::PI {
            delta += std::f64::consts::TAU;
        }
        sweep += delta;
        previous = current;
    }
    Some(FittedCurve::Circle {
        center,
        radius,
        start_angle,
        end_angle: start_angle + sweep,
        closed: sweep.abs() >= std::f64::consts::TAU * 0.95,
    })
}

/// A fitted model and its error on the supplied stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct FitReport {
    pub curve: FittedCurve,
    pub rmse: f64,
    pub confidence: f64,
    pub summary: String,
}

/// A draggable point, identified within a fitted curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveHandle {
    pub id: u8,
    pub position: Vec2,
}

impl FittedCurve {
    /// Control points for the curve. Their IDs remain stable across edits.
    pub fn handles(&self) -> Vec<CurveHandle> {
        let points = match *self {
            Self::Line { start, end, .. } => vec![start, end],
            Self::Circle { center, radius, .. } => {
                vec![center, Vec2::new(center.x + radius, center.y)]
            }
            Self::Parabola { min_x, max_x, .. } => [min_x, (min_x + max_x) * 0.5, max_x]
                .into_iter()
                .filter_map(|x| self.eval_y(x).map(|y| Vec2::new(x, y)))
                .collect(),
            Self::Sine {
                amplitude,
                frequency,
                phase,
                offset,
                min_x,
                ..
            } => {
                let peak = (std::f64::consts::FRAC_PI_2 - phase) / frequency;
                vec![
                    Vec2::new(min_x, offset),
                    Vec2::new(peak, offset + amplitude),
                    Vec2::new(peak + std::f64::consts::TAU / frequency, offset + amplitude),
                ]
            }
            Self::Exponential {
                a,
                k,
                offset,
                min_x,
                max_x,
            } => {
                let mid = (min_x + max_x) * 0.5;
                vec![
                    Vec2::new(min_x, offset),
                    Vec2::new(mid, a * (k * mid).exp() + offset),
                    Vec2::new(max_x, a * (k * max_x).exp() + offset),
                ]
            }
        };
        points
            .into_iter()
            .enumerate()
            .map(|(id, position)| CurveHandle {
                id: id as u8,
                position,
            })
            .collect()
    }

    /// Move a control point; invalid or degenerate edits leave the curve unchanged.
    pub fn apply_handle(&self, id: u8, pos: Vec2) -> Self {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return self.clone();
        }
        let result = match *self {
            Self::Line { start, end, .. } if id < 2 => {
                let (start, end) = if id == 0 { (pos, end) } else { (start, pos) };
                let dx = end.x - start.x;
                let dy = end.y - start.y;
                let len = dx.hypot(dy);
                if len < 1e-9 {
                    None
                } else {
                    let (a, b) = (-dy / len, dx / len);
                    Some(Self::Line {
                        a,
                        b,
                        c: -a * start.x - b * start.y,
                        start,
                        end,
                    })
                }
            }
            Self::Circle {
                center,
                radius,
                start_angle,
                end_angle,
                closed,
            } if id < 2 => {
                let (center, radius) = if id == 0 {
                    (pos, radius)
                } else {
                    (center, (pos.x - center.x).hypot(pos.y - center.y))
                };
                (radius > 1e-9).then_some(Self::Circle {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                    closed,
                })
            }
            Self::Parabola { .. } if id < 3 => {
                let mut points: Vec<_> = self.handles().into_iter().map(|h| h.position).collect();
                points[id as usize] = pos;
                parabola(&points)
            }
            Self::Sine {
                mut amplitude,
                mut frequency,
                mut phase,
                mut offset,
                min_x,
                max_x,
            } if id < 3 => {
                let h = self.handles();
                match id {
                    0 => offset = pos.y,
                    1 => {
                        amplitude = pos.y - offset;
                        phase = std::f64::consts::FRAC_PI_2 - frequency * pos.x;
                    }
                    _ => {
                        let period = pos.x - h[1].position.x;
                        if period <= 1e-9 {
                            return self.clone();
                        }
                        frequency = std::f64::consts::TAU / period;
                        phase = std::f64::consts::FRAC_PI_2 - frequency * h[1].position.x;
                    }
                }
                Some(Self::Sine {
                    amplitude,
                    frequency,
                    phase,
                    offset,
                    min_x,
                    max_x,
                })
            }
            Self::Exponential {
                mut a,
                mut k,
                mut offset,
                min_x,
                max_x,
            } if id < 3 => {
                let h = self.handles();
                if id == 0 {
                    offset = pos.y;
                } else {
                    let other = if id == 1 {
                        h[2].position
                    } else {
                        h[1].position
                    };
                    let left = pos.y - offset;
                    let right = other.y - offset;
                    if left * right <= 0.0 || (pos.x - other.x).abs() < 1e-9 {
                        return self.clone();
                    }
                    k = (left / right).ln() / (pos.x - other.x);
                    a = left * (-k * pos.x).exp();
                    if !a.is_finite() || !k.is_finite() {
                        return self.clone();
                    }
                }
                Some(Self::Exponential {
                    a,
                    k,
                    offset,
                    min_x,
                    max_x,
                })
            }
            _ => None,
        };
        result.unwrap_or_else(|| self.clone())
    }

    /// Evaluate a graph at x. Circles and vertical lines are not single-valued.
    pub fn eval_y(&self, x: f64) -> Option<f64> {
        if !x.is_finite() {
            return None;
        }
        let y = match *self {
            Self::Line { a, b, c, .. } if b.abs() > 1e-12 => -(a * x + c) / b,
            Self::Parabola { a, b, c, .. } => (a * x + b) * x + c,
            Self::Sine {
                amplitude,
                frequency,
                phase,
                offset,
                ..
            } => amplitude * (frequency * x + phase).sin() + offset,
            Self::Exponential { a, k, offset, .. } => a * (k * x).exp() + offset,
            _ => return None,
        };
        y.is_finite().then_some(y)
    }

    /// Evenly spaced samples across the drawn interval; circles follow their arc.
    pub fn sample_points(&self, n: usize) -> Vec<Vec2> {
        if n == 0 {
            return Vec::new();
        }
        (0..n)
            .filter_map(|i| {
                let t = if n == 1 {
                    0.0
                } else {
                    i as f64 / (n - 1) as f64
                };
                match *self {
                    Self::Line { start, end, .. } => Some(Vec2::new(
                        start.x + (end.x - start.x) * t,
                        start.y + (end.y - start.y) * t,
                    )),
                    Self::Circle {
                        center,
                        radius,
                        start_angle,
                        end_angle,
                        ..
                    } => {
                        let angle = start_angle + (end_angle - start_angle) * t;
                        Some(Vec2::new(
                            center.x + radius * angle.cos(),
                            center.y + radius * angle.sin(),
                        ))
                    }
                    Self::Parabola { min_x, max_x, .. }
                    | Self::Sine { min_x, max_x, .. }
                    | Self::Exponential { min_x, max_x, .. } => {
                        let x = min_x + (max_x - min_x) * t;
                        self.eval_y(x).map(|y| Vec2::new(x, y))
                    }
                }
            })
            .collect()
    }

    /// Equation in the content system's math markup.
    pub fn to_math_markup(&self) -> String {
        let equation = match *self {
            Self::Line { a, b, c, .. } if b.abs() > 1e-12 => {
                format!("y = {}", sum(&[(-a / b, "x"), (-c / b, "")]))
            }
            Self::Line { a, c, .. } => format!("x = {}", number(-c / a)),
            Self::Parabola { a, b, c, .. } => {
                format!("y = {}", sum(&[(a, "x^2"), (b, "x"), (c, "")]))
            }
            Self::Circle { center, radius, .. } => {
                let square = |name: &str, middle: f64| {
                    let inside = sum(&[(1.0, name), (-middle, "")]);
                    if inside == name {
                        format!("{name}^2")
                    } else {
                        format!("({inside})^2")
                    }
                };
                format!(
                    "{} + {} = {}^2",
                    square("x", center.x),
                    square("y", center.y),
                    number(radius)
                )
            }
            Self::Sine {
                amplitude,
                frequency,
                phase,
                offset,
                ..
            } => {
                let wave = format!("sin({})", sum(&[(frequency, "x"), (phase, "")]));
                format!("y = {}", sum(&[(amplitude, &wave), (offset, "")]))
            }
            Self::Exponential { a, k, offset, .. } => {
                let growth = format!("exp({})", sum(&[(k, "x")]));
                format!("y = {}", sum(&[(a, &growth), (offset, "")]))
            }
        };
        format!("{{{{m: {equation}}}}}")
    }
}

/// Select a family by normalized residual with a penalty for model complexity.
pub fn fit_best(points: &[Vec2], allowed: &[CurveKind]) -> Option<FitReport> {
    if points.len() < 3 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return None;
    }
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let scale = (max_x - min_x).hypot(max_y - min_y).max(1e-9);
    let mut best: Option<(f64, FitReport)> = None;
    for &kind in allowed {
        let Some(curve) = fit_curve(points, kind) else {
            continue;
        };
        let error = points
            .iter()
            .map(|p| match curve {
                FittedCurve::Line { a, b, c, .. } => (a * p.x + b * p.y + c).abs(),
                FittedCurve::Circle { center, radius, .. } => {
                    ((p.x - center.x).hypot(p.y - center.y) - radius).abs()
                }
                _ => curve.eval_y(p.x).map_or(f64::INFINITY, |y| (y - p.y).abs()),
            })
            .map(|e| e * e)
            .sum::<f64>();
        let rmse = (error / points.len() as f64).sqrt();
        if !rmse.is_finite() {
            continue;
        }
        let complexity = match kind {
            CurveKind::Line => 2.0,
            CurveKind::Parabola | CurveKind::Circle => 3.0,
            CurveKind::Sine | CurveKind::Exponential => 4.0,
        };
        let score = rmse / scale + complexity * 0.002;
        let report = FitReport {
            curve,
            rmse,
            confidence: (1.0 - rmse / scale).clamp(0.0, 1.0),
            summary: format!("{kind:?} fit"),
        };
        if best.as_ref().is_none_or(|(old, _)| score < *old) {
            best = Some((score, report));
        }
    }
    best.map(|(_, report)| report)
}

fn bounds(points: &[Vec2]) -> Option<(f64, f64)> {
    let lo = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let hi = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    ((hi - lo).is_finite() && hi - lo > 1e-9).then_some((lo, hi))
}

fn sine_at(points: &[Vec2], w: f64) -> Option<(f64, [f64; 3])> {
    let p = regression(
        points
            .iter()
            .map(|p| ([(w * p.x).sin(), (w * p.x).cos(), 1.0], p.y)),
    )?;
    let error = points
        .iter()
        .map(|v| (v.y - (p[0] * (w * v.x).sin() + p[1] * (w * v.x).cos() + p[2])).powi(2))
        .sum();
    Some((error, p))
}

fn sine(points: &[Vec2]) -> Option<FittedCurve> {
    let (min_x, max_x) = bounds(points)?;
    let span = max_x - min_x;
    let mut best = None;
    // Limit frequency to what the samples can resolve.
    let max_cycles = (points.len() as f64 / 4.0).clamp(2.0, 12.0);
    for i in 1..=240 {
        let w = std::f64::consts::TAU * max_cycles * (i as f64) / (240.0 * span);
        if let Some((err, p)) = sine_at(points, w) {
            if best.as_ref().is_none_or(|(e, _, _)| err < *e) {
                best = Some((err, w, p));
            }
        }
    }
    let (mut err, mut w, mut p) = best?;
    // Variable-projection Gauss-Newton step for frequency, with backtracking.
    for _ in 0..30 {
        let mut num = 0.0;
        let mut den = 0.0;
        for v in points {
            let z = w * v.x;
            let residual = v.y - (p[0] * z.sin() + p[1] * z.cos() + p[2]);
            let derivative = v.x * (p[0] * z.cos() - p[1] * z.sin());
            num += residual * derivative;
            den += derivative * derivative;
        }
        if den < 1e-18 {
            break;
        }
        let step = (num / den).clamp(-1.0 / span, 1.0 / span);
        let mut improved = false;
        for j in 0..10 {
            let candidate = w + step * 0.5_f64.powi(j);
            if candidate <= 0.0 {
                continue;
            }
            if let Some((next, coeff)) = sine_at(points, candidate) {
                if next < err {
                    err = next;
                    w = candidate;
                    p = coeff;
                    improved = true;
                    break;
                }
            }
        }
        if !improved {
            break;
        }
    }
    Some(FittedCurve::Sine {
        amplitude: p[0].hypot(p[1]),
        frequency: w,
        phase: p[1].atan2(p[0]),
        offset: p[2],
        min_x,
        max_x,
    })
}

fn exponential_at(points: &[Vec2], k: f64, mid: f64) -> Option<(f64, f64, f64)> {
    let n = points.len() as f64;
    let (mut se, mut see, mut sy, mut sey) = (0.0, 0.0, 0.0, 0.0);
    for p in points {
        let e = (k * (p.x - mid)).exp();
        se += e;
        see += e * e;
        sy += p.y;
        sey += e * p.y;
    }
    let det = n * see - se * se;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let a = (n * sey - se * sy) / det;
    let d = (sy - a * se) / n;
    let err = points
        .iter()
        .map(|p| (p.y - a * (k * (p.x - mid)).exp() - d).powi(2))
        .sum::<f64>();
    err.is_finite().then_some((err, a, d))
}

fn exponential(points: &[Vec2]) -> Option<FittedCurve> {
    let (min_x, max_x) = bounds(points)?;
    let span = max_x - min_x;
    let mid = (min_x + max_x) * 0.5;
    let mut best = None;
    for i in -120..=120 {
        if i == 0 {
            continue;
        }
        let k = i as f64 * 8.0 / (120.0 * span);
        if let Some((e, a, d)) = exponential_at(points, k, mid) {
            if best.as_ref().is_none_or(|(b, _, _, _)| e < *b) {
                best = Some((e, k, a, d));
            }
        }
    }
    let (mut err, mut k, mut a, mut offset) = best?;
    for _ in 0..40 {
        let mut num = 0.0;
        let mut den = 0.0;
        for p in points {
            let x = p.x - mid;
            let e = (k * x).exp();
            let r = p.y - a * e - offset;
            let j = a * x * e;
            num += r * j;
            den += j * j;
        }
        if den < 1e-18 {
            break;
        }
        let step = (num / den).clamp(-1.0 / span, 1.0 / span);
        let mut improved = false;
        for j in 0..12 {
            let candidate = k + step * 0.5_f64.powi(j);
            if candidate.abs() * span > 12.0 {
                continue;
            }
            if let Some((e, aa, d)) = exponential_at(points, candidate, mid) {
                if e < err {
                    err = e;
                    k = candidate;
                    a = aa;
                    offset = d;
                    improved = true;
                    break;
                }
            }
        }
        if !improved {
            break;
        }
    }
    a *= (-k * mid).exp();
    (a.is_finite() && offset.is_finite()).then_some(FittedCurve::Exponential {
        a,
        k,
        offset,
        min_x,
        max_x,
    })
}

/// A coefficient the way a person writes it: at most three figures that
/// matter, no trailing zeros. The sketch is read off a hand-drawn line; four
/// decimals would claim more than it knows.
fn number(value: f64) -> String {
    let digits = match value.abs() {
        size if size >= 100.0 => 0,
        size if size >= 10.0 => 1,
        size if size >= 0.1 => 2,
        _ => 3,
    };
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text
    }
}

/// `2 * x^2 - x + 3` from `[(2, "x^2"), (-1, "x"), (3, "")]`: terms that round
/// to nothing are left out, a factor of one goes without saying, and a minus
/// is a minus.
fn sum(terms: &[(f64, &str)]) -> String {
    let mut out = String::new();
    for (factor, name) in terms {
        let size = number(factor.abs());
        if size == "0" {
            continue;
        }
        out.push_str(match (out.is_empty(), *factor < 0.0) {
            (true, true) => "-",
            (true, false) => "",
            (false, true) => " - ",
            (false, false) => " + ",
        });
        match (size.as_str(), *name) {
            (_, "") => out.push_str(&size),
            ("1", name) => out.push_str(name),
            (size, name) => {
                out.push_str(size);
                out.push_str(" * ");
                out.push_str(name);
            }
        }
    }
    if out.is_empty() {
        out.push('0');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_line_is_representable() {
        let p: Vec<_> = (0..10).map(|i| Vec2::new(2.0, f64::from(i))).collect();
        match fit_curve(&p, CurveKind::Line).unwrap() {
            FittedCurve::Line { a, b, c, .. } => {
                assert!((a * 2.0 + c).abs() < 1e-9);
                assert!(b.abs() < 1e-9);
            }
            _ => panic!(),
        }
    }
    #[test]
    fn quadratic_and_circle_recover_parameters() {
        let p: Vec<_> = (-20..=20)
            .map(|i| {
                let x = f64::from(i) / 10.0;
                Vec2::new(x, 2.0 * x * x - 3.0 * x + 4.0)
            })
            .collect();
        match fit_curve(&p, CurveKind::Parabola).unwrap() {
            FittedCurve::Parabola { a, b, c, .. } => {
                assert!((a - 2.0).abs() < 1e-9);
                assert!((b + 3.0).abs() < 1e-9);
                assert!((c - 4.0).abs() < 1e-9);
            }
            _ => panic!(),
        }
        let p: Vec<_> = (0..=100)
            .map(|i| {
                let t = f64::from(i) * std::f64::consts::TAU / 100.0;
                Vec2::new(2.0 + 3.0 * t.cos(), -1.0 + 3.0 * t.sin())
            })
            .collect();
        match fit_curve(&p, CurveKind::Circle).unwrap() {
            FittedCurve::Circle {
                center,
                radius,
                closed,
                ..
            } => {
                assert!((center.x - 2.0).abs() < 1e-9);
                assert!((center.y + 1.0).abs() < 1e-9);
                assert!((radius - 3.0).abs() < 1e-9);
                assert!(closed);
            }
            _ => panic!(),
        }
    }
    #[test]
    fn noisy_sine_and_exponential_recover_curves() {
        let sine_points: Vec<_> = (0..100)
            .map(|i| {
                let x = i as f64 * 0.08;
                Vec2::new(
                    x,
                    2.0 * (1.3 * x + 0.4).sin() + 0.7 + 0.005 * (i as f64 * 1.7).sin(),
                )
            })
            .collect();
        match fit_curve(&sine_points, CurveKind::Sine).unwrap() {
            FittedCurve::Sine {
                amplitude,
                frequency,
                phase,
                offset,
                ..
            } => {
                assert!((amplitude - 2.0).abs() < 0.02, "{amplitude}");
                assert!((frequency - 1.3).abs() < 0.02, "{frequency}");
                assert!((phase - 0.4).abs() < 0.05, "{phase}");
                assert!((offset - 0.7).abs() < 0.02, "{offset}");
            }
            _ => panic!(),
        }
        let exp_points: Vec<_> = (0..100)
            .map(|i| {
                let x = i as f64 * 0.04;
                Vec2::new(
                    x,
                    1.8 * (0.55 * x).exp() + 2.0 + 0.002 * (i as f64 * 1.7).sin(),
                )
            })
            .collect();
        match fit_curve(&exp_points, CurveKind::Exponential).unwrap() {
            FittedCurve::Exponential { a, k, offset, .. } => {
                assert!((a - 1.8).abs() < 0.03, "{a}");
                assert!((k - 0.55).abs() < 0.01, "{k}");
                assert!((offset - 2.0).abs() < 0.03, "{offset}");
            }
            _ => panic!(),
        }
    }
    #[test]
    fn equations_read_like_handwriting() {
        assert_eq!(
            sum(&[(2.0, "x^2"), (-1.0, "x"), (3.0, "")]),
            "2 * x^2 - x + 3"
        );
        assert_eq!(sum(&[(-0.00002, "x"), (0.33172, "")]), "0.33");
        assert_eq!(
            sum(&[(-0.4249, "x^2"), (0.0, "x"), (-12.34, "")]),
            "-0.42 * x^2 - 12.3"
        );
        assert_eq!(sum(&[(0.0, "x"), (0.0001, "")]), "0");
        assert_eq!(sum(&[(1.0, "x"), (-1.0, "")]), "x - 1");
        assert_eq!(number(0.0123), "0.012");
        assert_eq!(number(250.4), "250");
        assert_eq!(number(-0.0001), "0");
    }

    #[test]
    fn selection_sampling_and_markup() {
        let points: Vec<_> = (0..80)
            .map(|i| {
                let x = i as f64 / 10.0;
                Vec2::new(x, 2.0 * x + 1.0 + 0.01 * (i as f64).sin())
            })
            .collect();
        let report = fit_best(
            &points,
            &[
                CurveKind::Line,
                CurveKind::Parabola,
                CurveKind::Sine,
                CurveKind::Exponential,
            ],
        )
        .unwrap();
        assert!(matches!(report.curve, FittedCurve::Line { .. }));
        let samples = report.curve.sample_points(9);
        assert_eq!(samples.len(), 9);
        assert!(report.curve.to_math_markup().starts_with("{{m: "));
        assert!(report.curve.to_math_markup().ends_with("}}"));
        assert!(report.confidence > 0.99);
    }
    #[test]
    fn handles_preserve_and_move_curves() {
        let curves = [
            FittedCurve::Line {
                a: 0.0,
                b: 1.0,
                c: 0.0,
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(2.0, 0.0),
            },
            FittedCurve::Parabola {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                min_x: -1.0,
                max_x: 1.0,
            },
            FittedCurve::Circle {
                center: Vec2::new(1.0, 2.0),
                radius: 2.0,
                start_angle: 0.0,
                end_angle: 1.0,
                closed: false,
            },
            FittedCurve::Sine {
                amplitude: 2.0,
                frequency: 1.0,
                phase: 0.2,
                offset: 1.0,
                min_x: 0.0,
                max_x: 6.0,
            },
            FittedCurve::Exponential {
                a: 2.0,
                k: 0.5,
                offset: 1.0,
                min_x: 0.0,
                max_x: 4.0,
            },
        ];
        for curve in curves {
            for handle in curve.handles() {
                let unchanged = curve.apply_handle(handle.id, handle.position);
                let before = curve.sample_points(20);
                let after = unchanged.sample_points(20);
                assert_eq!(before.len(), after.len());
                for (a, b) in before.iter().zip(after.iter()) {
                    assert!((a.x - b.x).hypot(a.y - b.y) < 1e-8, "{curve:?}");
                }
            }
            let h = curve.handles()[0];
            assert_ne!(
                curve,
                curve.apply_handle(h.id, Vec2::new(h.position.x, h.position.y + 0.2))
            );
        }
    }
    #[test]
    fn rejects_degenerate_and_nonfinite() {
        assert!(fit_curve(&[Vec2::new(0.0, 0.0); 3], CurveKind::Circle).is_none());
        assert!(fit_curve(&[Vec2::new(f64::NAN, 0.0); 3], CurveKind::Line).is_none());
    }
}
