//! Lower-hemisphere focal mechanism of a double couple, drawn as regions of
//! compressional first motion.
//!
//! Coordinates follow Aki and Richards (2002, §4.2): x₁ north, x₂ east, x₃
//! down. The fault normal and slip vector are
//!
//! n = (−sin δ sin φ, sin δ cos φ, −cos δ)
//! d = (cos λ cos φ + cos δ sin λ sin φ, cos λ sin φ − cos δ sin λ cos φ, −sin δ sin λ)
//!
//! for strike φ, dip δ and rake λ, and the P-wave amplitude along a ray γ is
//! proportional to (γ·n)(γ·d). The fault plane (normal n) and the auxiliary
//! plane (normal d) bound the four quadrants. Rays are drawn on an equal-area
//! (Schmidt) net: a ray at angle θ from straight down lands at radius
//! √2 sin(θ/2) of a unit disc, so the rim is the horizontal.

type V3 = [f64; 3];
type P2 = [f64; 2];

/// Samples along each half circle of a nodal plane or the rim.
const STEPS: usize = 90;

/// A mechanism on the unit disc in page orientation: x east, y south.
#[derive(Debug, Clone)]
pub struct Ball {
    /// The compressional regions, each a closed polygon.
    pub filled: Vec<Vec<P2>>,
    /// The nodal planes' traces inside the disc; a horizontal plane traces
    /// the rim and is left out.
    pub planes: Vec<Vec<P2>>,
}

/// The ball for a strike, dip and rake in degrees.
pub fn ball(strike: f64, dip: f64, rake: f64) -> Ball {
    let (sf, cf) = strike.to_radians().sin_cos();
    let (sd, cd) = dip.to_radians().sin_cos();
    let (sl, cl) = rake.to_radians().sin_cos();
    let n = [-sd * sf, sd * cf, -cd];
    let d = [cl * cf + cd * sl * sf, cl * sf - cd * sl * cf, -sd * sl];
    let amplitude = |g: V3| dot(g, n) * dot(g, d);
    let planes = [Plane::new(n), Plane::new(d)];
    let traces = planes
        .iter()
        .filter(|plane| !plane.horizontal)
        .map(|plane| plane.arc(0.0, std::f64::consts::PI))
        .collect();
    let regions = if planes.iter().any(|plane| plane.horizontal) {
        // The planes are perpendicular, so at most one is horizontal.
        let vertical = planes
            .iter()
            .find(|plane| !plane.horizontal)
            .expect("one plane is not horizontal");
        halves(vertical)
    } else {
        let b = normalize(cross(n, d));
        let b = if b[2] < 0.0 { scale(b, -1.0) } else { b };
        if b[2] < 1e-9 {
            lens(&planes)
        } else {
            quadrants(&planes, b)
        }
    };
    let filled = regions
        .into_iter()
        .filter(|(_, inside)| amplitude(*inside) > 0.0)
        .map(|(polygon, _)| polygon)
        .collect();
    Ball {
        filled,
        planes: traces,
    }
}

/// A nodal plane's trace: the half circle γ(t) = cos t·h + sin t·w for t in
/// [0, π], with h its horizontal direction and w its steepest downward one.
struct Plane {
    h: V3,
    w: V3,
    horizontal: bool,
}

impl Plane {
    fn new(normal: V3) -> Self {
        let horizontal = normal[2].abs() > 1.0 - 1e-12;
        let h = if horizontal {
            [1.0, 0.0, 0.0]
        } else {
            normalize(cross(normal, [0.0, 0.0, 1.0]))
        };
        let w = normalize(cross(normal, h));
        let w = if w[2] < 0.0 { scale(w, -1.0) } else { w };
        Self { h, w, horizontal }
    }

    fn at(&self, t: f64) -> V3 {
        let (s, c) = t.sin_cos();
        [
            c * self.h[0] + s * self.w[0],
            c * self.h[1] + s * self.w[1],
            c * self.h[2] + s * self.w[2],
        ]
    }

    /// The trace from parameter `from` to `to`, both ends included.
    fn arc(&self, from: f64, to: f64) -> Vec<P2> {
        let steps = ((to - from).abs() / std::f64::consts::PI * STEPS as f64)
            .ceil()
            .max(1.0) as usize;
        (0..=steps)
            .map(|k| project(self.at(from + (to - from) * k as f64 / steps as f64)))
            .collect()
    }

    /// The parameter of a ray on this plane.
    fn parameter(&self, g: V3) -> f64 {
        dot(g, self.w).atan2(dot(g, self.h))
    }
}

/// Four quadrants meeting at the null axis `b`, which lies below the rim.
/// Between each two neighbouring rim ends of the planes lies one quadrant,
/// bounded by the rim and by each plane from its end to the crossing.
fn quadrants(planes: &[Plane; 2], b: V3) -> Vec<(Vec<P2>, V3)> {
    let crossing = [planes[0].parameter(b), planes[1].parameter(b)];
    // Each rim end: its angle on the page, its plane and its parameter.
    let mut ends: Vec<(f64, usize, f64)> = (0..2)
        .flat_map(|k| [0.0, std::f64::consts::PI].map(|t| (rim_angle(planes[k].at(t)), k, t)))
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    (0..4)
        .map(|k| {
            let (a0, plane_a, ta) = ends[k];
            let (a1, plane_b, tb) = ends[(k + 1) % 4];
            let a1 = if a1 <= a0 {
                a1 + std::f64::consts::TAU
            } else {
                a1
            };
            let mut polygon = rim(a0, a1);
            polygon.extend(planes[plane_b].arc(tb, crossing[plane_b]));
            polygon.extend(planes[plane_a].arc(crossing[plane_a], ta));
            (polygon, rim_ray((a0 + a1) / 2.0))
        })
        .collect()
}

/// Both planes cross on the rim, along the null axis: a lens between them
/// and one region between each plane and the rim beyond it.
fn lens(planes: &[Plane; 2]) -> Vec<(Vec<P2>, V3)> {
    let [first, second] = planes;
    // The second plane's parameter at the first plane's start.
    let start = if dot(first.h, second.h) > 0.0 {
        0.0
    } else {
        std::f64::consts::PI
    };
    let mut middle = first.arc(0.0, std::f64::consts::PI);
    middle.extend(second.arc(std::f64::consts::PI - start, start));
    let mut regions = vec![(middle, normalize(add(first.w, second.w)))];
    let a0 = rim_angle(first.h);
    for half in [a0, a0 + std::f64::consts::PI] {
        let ray = rim_ray(half + std::f64::consts::FRAC_PI_2);
        // The plane leaning furthest toward this half bounds it.
        let plane = if dot(first.w, ray) > dot(second.w, ray) {
            first
        } else {
            second
        };
        let mut polygon = rim(half, half + std::f64::consts::PI);
        // The rim ray where the half ends is ±h, at parameter 0 or π.
        let from = if dot(plane.h, rim_ray(half + std::f64::consts::PI)) > 0.0 {
            0.0
        } else {
            std::f64::consts::PI
        };
        polygon.extend(plane.arc(from, std::f64::consts::PI - from));
        regions.push((polygon, ray));
    }
    regions
}

/// One plane is horizontal and traces the rim; the other is vertical and
/// splits the disc along a diameter.
fn halves(vertical: &Plane) -> Vec<(Vec<P2>, V3)> {
    let a0 = rim_angle(vertical.h);
    [a0, a0 + std::f64::consts::PI]
        .into_iter()
        .map(|half| {
            let mut polygon = rim(half, half + std::f64::consts::PI);
            polygon.push([0.0, 0.0]);
            let middle = half + std::f64::consts::FRAC_PI_2;
            (polygon, unproject([middle.cos() * 0.5, middle.sin() * 0.5]))
        })
        .collect()
}

/// Points along the rim from page angle `a0` to `a1`, both included.
fn rim(a0: f64, a1: f64) -> Vec<P2> {
    let steps = ((a1 - a0) / std::f64::consts::PI * STEPS as f64)
        .ceil()
        .max(1.0) as usize;
    (0..=steps)
        .map(|k| {
            let a = a0 + (a1 - a0) * k as f64 / steps as f64;
            [a.cos(), a.sin()]
        })
        .collect()
}

/// The page angle of a horizontal ray.
fn rim_angle(g: V3) -> f64 {
    let [x, y] = [g[1], -g[0]];
    y.atan2(x)
}

/// The horizontal ray at a page angle.
fn rim_ray(angle: f64) -> V3 {
    [-angle.sin(), angle.cos(), 0.0]
}

/// A downward ray on the equal-area net.
fn project(g: V3) -> P2 {
    let horizontal = g[0].hypot(g[1]);
    if horizontal < 1e-15 {
        return [0.0, 0.0];
    }
    let theta = g[2].clamp(-1.0, 1.0).acos();
    let r = std::f64::consts::SQRT_2 * (theta / 2.0).sin();
    [r * g[1] / horizontal, -r * g[0] / horizontal]
}

/// The downward ray at a point of the net.
fn unproject([x, y]: P2) -> V3 {
    let r = x.hypot(y);
    if r < 1e-15 {
        return [0.0, 0.0, 1.0];
    }
    let theta = 2.0 * (r / std::f64::consts::SQRT_2).asin();
    let (s, c) = theta.sin_cos();
    [-y / r * s, x / r * s, c]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn normalize(a: V3) -> V3 {
    scale(a, 1.0 / dot(a, a).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(polygon: &[P2]) -> f64 {
        let n = polygon.len();
        ((0..n)
            .map(|k| {
                let [a, b] = [polygon[k], polygon[(k + 1) % n]];
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            / 2.0)
            .abs()
    }

    fn contains(polygon: &[P2], [x, y]: P2) -> bool {
        let n = polygon.len();
        (0..n)
            .filter(|&k| {
                let [a, b] = [polygon[k], polygon[(k + 1) % n]];
                (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            })
            .count()
            % 2
            == 1
    }

    /// Mechanisms covering the generic case, a null axis on the rim, two
    /// vertical planes and a horizontal plane.
    const MECHANISMS: [[f64; 3]; 7] = [
        [30.0, 60.0, 45.0],
        [329.0, 14.0, 98.0],
        [0.0, 45.0, 90.0],
        [0.0, 45.0, -90.0],
        [0.0, 90.0, 0.0],
        [120.0, 0.0, 30.0],
        [200.0, 90.0, 90.0],
    ];

    #[test]
    fn compression_covers_half_the_net() {
        // The compressional rays are half of every hemisphere, and the net
        // keeps area, so the filled regions cover half the disc.
        for [strike, dip, rake] in MECHANISMS {
            let ball = ball(strike, dip, rake);
            let filled: f64 = ball.filled.iter().map(|p| area(p)).sum();
            let half = std::f64::consts::FRAC_PI_2;
            assert!(
                (filled / half - 1.0).abs() < 2e-3,
                "{strike} {dip} {rake}: {filled}"
            );
        }
    }

    #[test]
    fn a_thrust_fills_the_centre_and_a_normal_fault_leaves_it() {
        let centre_filled = |rake| {
            ball(0.0, 45.0, rake)
                .filled
                .iter()
                .any(|p| contains(p, [0.0, 0.0]))
        };
        assert!(centre_filled(90.0));
        assert!(!centre_filled(-90.0));
    }

    #[test]
    fn the_planes_carry_no_amplitude() {
        for [strike, dip, rake] in MECHANISMS {
            let drawn = ball(strike, dip, rake);
            let (sf, cf) = strike.to_radians().sin_cos();
            let (sd, cd) = dip.to_radians().sin_cos();
            let (sl, cl) = rake.to_radians().sin_cos();
            let n = [-sd * sf, sd * cf, -cd];
            let d = [cl * cf + cd * sl * sf, cl * sf - cd * sl * cf, -sd * sl];
            for point in drawn.planes.iter().flatten() {
                let g = unproject(*point);
                assert!(
                    (dot(g, n) * dot(g, d)).abs() < 1e-9,
                    "{strike} {dip} {rake}"
                );
            }
        }
    }

    #[test]
    fn the_net_inverts() {
        for g in [
            [0.0, 0.0, 1.0],
            normalize([1.0, 2.0, 3.0]),
            normalize([-0.3, 0.1, 0.01]),
        ] {
            let back = unproject(project(g));
            assert!((0..3).all(|k| (back[k] - g[k]).abs() < 1e-12), "{g:?}");
        }
    }
}
