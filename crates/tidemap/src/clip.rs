//! Clipping in longitude and latitude against the region.

use crate::spec::Region;

/// The part of a closed ring inside the region, by Sutherland–Hodgman. Where
/// the ring leaves the region the result runs along the region's edge.
pub fn polygon(ring: &[[f64; 2]], region: Region) -> Vec<[f64; 2]> {
    let mut points = ring.to_vec();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    for side in SIDES {
        if points.is_empty() {
            break;
        }
        let mut out = Vec::with_capacity(points.len() + 4);
        for (k, &b) in points.iter().enumerate() {
            let a = points[(k + points.len() - 1) % points.len()];
            let (a_in, b_in) = (side.inside(a, region), side.inside(b, region));
            if b_in {
                if !a_in {
                    out.push(side.cut(a, b, region));
                }
                out.push(b);
            } else if a_in {
                out.push(side.cut(a, b, region));
            }
        }
        points = out;
    }
    points
}

/// The pieces of a line inside the region, by Liang–Barsky on each segment.
pub fn polyline(line: &[[f64; 2]], region: Region) -> Vec<Vec<[f64; 2]>> {
    let mut pieces: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut open = false;
    for pair in line.windows(2) {
        let Some([a, b]) = segment(pair[0], pair[1], region) else {
            open = false;
            continue;
        };
        if open {
            pieces.last_mut().expect("an open piece exists").push(b);
        } else {
            pieces.push(vec![a, b]);
        }
        // The next segment continues this piece only if this one ended
        // where it did, inside the region.
        open = b == pair[1];
    }
    pieces
}

/// The part of the segment from `a` to `b` inside the region.
fn segment(a: [f64; 2], b: [f64; 2], region: Region) -> Option<[[f64; 2]; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let limits = [
        (-d[0], a[0] - region.west),
        (d[0], region.east - a[0]),
        (-d[1], a[1] - region.south),
        (d[1], region.north - a[1]),
    ];
    for (p, q) in limits {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    let at = |t: f64| {
        if t == 0.0 {
            a
        } else if t == 1.0 {
            b
        } else {
            [a[0] + d[0] * t, a[1] + d[1] * t]
        }
    };
    Some([at(t0), at(t1)])
}

#[derive(Clone, Copy)]
enum Side {
    West,
    East,
    South,
    North,
}

const SIDES: [Side; 4] = [Side::West, Side::East, Side::South, Side::North];

impl Side {
    fn inside(self, [lon, lat]: [f64; 2], region: Region) -> bool {
        match self {
            Side::West => lon >= region.west,
            Side::East => lon <= region.east,
            Side::South => lat >= region.south,
            Side::North => lat <= region.north,
        }
    }

    /// Where the segment crosses this side's line.
    fn cut(self, a: [f64; 2], b: [f64; 2], region: Region) -> [f64; 2] {
        let (axis, value) = match self {
            Side::West => (0, region.west),
            Side::East => (0, region.east),
            Side::South => (1, region.south),
            Side::North => (1, region.north),
        };
        let t = (value - a[axis]) / (b[axis] - a[axis]);
        let mut point = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        point[axis] = value;
        point
    }
}

/// Whether a point lies inside a closed ring on the longitude-latitude
/// plane, by the even-odd rule.
pub fn contains(ring: &[[f64; 2]], [lon, lat]: [f64; 2]) -> bool {
    let mut inside = false;
    for (k, &b) in ring.iter().enumerate() {
        let a = ring[(k + ring.len() - 1) % ring.len()];
        if (a[1] > lat) != (b[1] > lat) {
            let cross = a[0] + (lat - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if lon < cross {
                inside = !inside;
            }
        }
    }
    inside
}

/// Extra points so no step is longer than `step` degrees in either axis.
pub fn densify(points: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(points.len());
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let span = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
        let parts = (span / step).ceil().max(1.0) as usize;
        for k in 0..parts {
            let t = k as f64 / parts as f64;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out.extend(points.last());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Region = Region {
        west: 0.0,
        east: 10.0,
        south: 0.0,
        north: 10.0,
    };

    fn area(ring: &[[f64; 2]]) -> f64 {
        let n = ring.len();
        (0..n)
            .map(|k| {
                let [a, b] = [ring[k], ring[(k + 1) % n]];
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            / 2.0
    }

    #[test]
    fn a_ring_is_cut_to_the_region() {
        let square = [
            [-5.0, -5.0],
            [5.0, -5.0],
            [5.0, 5.0],
            [-5.0, 5.0],
            [-5.0, -5.0],
        ];
        let inside = polygon(&square, BOX);
        assert!((area(&inside) - 25.0).abs() < 1e-9);
        assert!(polygon(&[[20.0, 20.0], [30.0, 20.0], [30.0, 30.0]], BOX).is_empty());
    }

    #[test]
    fn a_line_leaving_and_coming_back_gives_two_pieces() {
        let line = [
            [-1.0, 5.0],
            [5.0, 5.0],
            [5.0, 15.0],
            [8.0, 15.0],
            [8.0, 5.0],
            [9.0, 5.0],
        ];
        let pieces = polyline(&line, BOX);
        assert_eq!(
            pieces,
            [
                vec![[0.0, 5.0], [5.0, 5.0], [5.0, 10.0]],
                vec![[8.0, 10.0], [8.0, 5.0], [9.0, 5.0]]
            ]
        );
        assert!(polyline(&[[11.0, 0.0], [11.0, 9.0]], BOX).is_empty());
    }

    #[test]
    fn densify_keeps_the_ends_and_bounds_the_step() {
        let out = densify(&[[0.0, 0.0], [2.0, 0.0], [2.0, 0.1]], 0.5);
        assert_eq!(out.len(), 6);
        assert_eq!(out.first(), Some(&[0.0, 0.0]));
        assert_eq!(out.last(), Some(&[2.0, 0.1]));
    }
}
