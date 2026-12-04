//! Contour lines by marching squares.

use std::collections::{HashMap, VecDeque};

use crate::grid::Grid;
use crate::spec::ContourLabel;

/// A contour line at one level, in longitude and latitude.
#[derive(Debug, Clone)]
pub struct Line {
    pub level: f64,
    pub points: Vec<[f64; 2]>,
}

/// More levels than this means the interval is wrong for the grid.
const MAX_LEVELS: usize = 1000;

/// The levels at multiples of `interval` inside the grid's values.
pub fn levels(grid: &Grid, interval: f64) -> Result<Vec<f64>, String> {
    if interval.is_nan() || interval <= 0.0 {
        return Err(format!("the contour interval {interval} is not positive"));
    }
    let Some([lo, hi]) = grid.extent() else {
        return Ok(Vec::new());
    };
    let first = (f64::from(lo) / interval).ceil() as i64;
    let last = (f64::from(hi) / interval).floor() as i64;
    let count = (last - first + 1).max(0) as usize;
    if count > MAX_LEVELS {
        return Err(format!(
            "an interval of {interval} gives {count} contour levels"
        ));
    }
    Ok((first..=last).map(|k| k as f64 * interval).collect())
}

/// The lines of every level. A cell with a corner that has no value is
/// skipped, so lines end at gaps.
pub fn trace(grid: &Grid, levels: &[f64]) -> Vec<Line> {
    levels
        .iter()
        .flat_map(|&level| {
            stitch(grid, &segments(grid, level), level)
                .into_iter()
                .map(move |points| Line { level, points })
        })
        .collect()
}

/// A cell edge: horizontal edges are even, vertical ones odd.
type Edge = usize;

fn horizontal(grid: &Grid, i: usize, j: usize) -> Edge {
    2 * (j * grid.header.width + i)
}

fn vertical(grid: &Grid, i: usize, j: usize) -> Edge {
    2 * (j * grid.header.width + i) + 1
}

/// Where the level crosses an edge, in longitude and latitude.
fn crossing(grid: &Grid, edge: Edge, level: f64) -> [f64; 2] {
    let cell = edge / 2;
    let (i, j) = (cell % grid.header.width, cell / grid.header.width);
    let (i2, j2) = if edge.is_multiple_of(2) {
        (i + 1, j)
    } else {
        (i, j + 1)
    };
    let (a, b) = (f64::from(grid.at(i, j)), f64::from(grid.at(i2, j2)));
    let t = ((level - a) / (b - a)).clamp(0.0, 1.0);
    [
        grid.lon(i) + (grid.lon(i2) - grid.lon(i)) * t,
        grid.lat(j) + (grid.lat(j2) - grid.lat(j)) * t,
    ]
}

/// The pieces of the level in each cell, as pairs of crossed edges.
fn segments(grid: &Grid, level: f64) -> Vec<[Edge; 2]> {
    let (width, height) = (grid.header.width, grid.header.height);
    let mut out = Vec::new();
    for j in 0..height - 1 {
        for i in 0..width - 1 {
            let corners = [
                grid.at(i, j),
                grid.at(i + 1, j),
                grid.at(i + 1, j + 1),
                grid.at(i, j + 1),
            ];
            if corners.iter().any(|v| v.is_nan()) {
                continue;
            }
            let above = corners.map(|v| f64::from(v) >= level);
            // Top, right, bottom and left, each between two corners in turn.
            let edges = [
                horizontal(grid, i, j),
                vertical(grid, i + 1, j),
                horizontal(grid, i, j + 1),
                vertical(grid, i, j),
            ];
            let crossed: Vec<Edge> = (0..4)
                .filter(|&k| above[k] != above[(k + 1) % 4])
                .map(|k| edges[k])
                .collect();
            match crossed.as_slice() {
                [a, b] => out.push([*a, *b]),
                [top, right, bottom, left] => {
                    // A saddle: the cell's mean decides which diagonal joins.
                    let mean = corners.iter().map(|&v| f64::from(v)).sum::<f64>() / 4.0;
                    if above[0] == (mean >= level) {
                        out.extend([[*top, *right], [*bottom, *left]]);
                    } else {
                        out.extend([[*left, *top], [*right, *bottom]]);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Join segments that share an edge into lines. A closed line ends where
/// it started.
fn stitch(grid: &Grid, segments: &[[Edge; 2]], level: f64) -> Vec<Vec<[f64; 2]>> {
    let mut at: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (index, pair) in segments.iter().enumerate() {
        for &edge in pair {
            at.entry(edge).or_default().push(index);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut lines = Vec::new();
    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut chain = VecDeque::from(segments[start].to_vec());
        for forward in [true, false] {
            loop {
                let end = if forward {
                    chain[chain.len() - 1]
                } else {
                    chain[0]
                };
                let Some(next) = at[&end].iter().copied().find(|&s| !used[s]) else {
                    break;
                };
                used[next] = true;
                let [a, b] = segments[next];
                let far = if a == end { b } else { a };
                if forward {
                    chain.push_back(far);
                } else {
                    chain.push_front(far);
                }
            }
        }
        lines.push(
            chain
                .into_iter()
                .map(|edge| crossing(grid, edge, level))
                .collect(),
        );
    }
    lines
}

/// The text of a level's label: integers without decimals, others with up
/// to two.
pub fn label(level: f64, style: &ContourLabel) -> String {
    let value = level / style.divide;
    let number = if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!("{number}{}", style.suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::tests::synthetic;

    fn cone() -> Grid {
        // Height falls 1 per degree from a peak of 5 at (0, 0).
        synthetic([-6.0, 6.0, -6.0, 6.0], [49, 49], 0.001, |lon, lat| {
            Some((5.0 - lon.hypot(lat)).max(0.0) + 1.0)
        })
    }

    #[test]
    fn a_cone_gives_one_closed_circle_per_level() {
        let grid = cone();
        assert_eq!(levels(&grid, 2.0).unwrap(), [2.0, 4.0, 6.0]);
        let lines = trace(&grid, &[2.0, 4.0]);
        assert_eq!(lines.len(), 2);
        for line in &lines {
            let radius = 6.0 - line.level;
            assert_eq!(line.points.first(), line.points.last(), "closed");
            for [lon, lat] in &line.points {
                assert!((lon.hypot(*lat) - radius).abs() < 0.03, "{lon} {lat}");
            }
        }
    }

    #[test]
    fn lines_end_at_gaps() {
        let grid = synthetic([0.0, 4.0, 0.0, 4.0], [5, 5], 0.001, |lon, lat| {
            (lon < 3.5 || lat > 2.5).then_some(lon)
        });
        let lines = trace(&grid, &[1.5]);
        assert_eq!(lines.len(), 1);
        let points = &lines[0].points;
        assert_ne!(points.first(), points.last());
        assert!(points.iter().all(|p| (p[0] - 1.5).abs() < 1e-9));
    }

    #[test]
    fn labels_drop_needless_decimals() {
        let style = |divide: f64, suffix: &str| ContourLabel {
            divide,
            suffix: suffix.to_owned(),
            size_pt: 8.0,
        };
        assert_eq!(label(7200.0, &style(3600.0, "h")), "2h");
        assert_eq!(label(0.25, &style(1.0, " m")), "0.25 m");
        assert_eq!(label(0.5, &style(1.0, "")), "0.5");
        assert!(levels(&cone(), 0.0).is_err());
        assert!(levels(&cone(), 1e-6).is_err());
    }
}
