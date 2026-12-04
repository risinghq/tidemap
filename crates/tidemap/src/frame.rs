//! The map's outline, edge ticks and labels, graticule, and colour bars.

use crate::Error;
use crate::layers::Legend;
use crate::map::Map;
use crate::spec::{Anchor, Font, Frame};
use crate::svg::{self, MM_PER_PT, Svg, num};

/// What an edge shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Bare,
    Ticks,
    Labels,
}

/// The four edges as GMT's frame string names them, such as `WSen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sides {
    pub west: Edge,
    pub east: Edge,
    pub south: Edge,
    pub north: Edge,
}

impl Sides {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut sides = Self {
            west: Edge::Bare,
            east: Edge::Bare,
            south: Edge::Bare,
            north: Edge::Bare,
        };
        for c in text.chars() {
            let edge = if c.is_ascii_uppercase() {
                Edge::Labels
            } else {
                Edge::Ticks
            };
            let slot = match c.to_ascii_uppercase() {
                'W' => &mut sides.west,
                'E' => &mut sides.east,
                'S' => &mut sides.south,
                'N' => &mut sides.north,
                _ => {
                    return Err(Error::Spec(format!(
                        "the frame sides {text:?} hold {c:?}; use W, E, S, N"
                    )));
                }
            };
            *slot = edge;
        }
        Ok(sides)
    }
}

/// Space around the map for the frame's ticks and labels, in mm.
#[derive(Debug, Clone, Copy)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

const LABELLED_TICK: f64 = 1.8;
const TICK: f64 = 1.0;
const GAP: f64 = 0.8;
const BARE: f64 = 3.0;

/// Margins wide enough for labels like `160°W` at the frame's font size.
pub fn margins(sides: Sides, font_pt: f64) -> Margins {
    let size = font_pt * MM_PER_PT;
    // A label is about 3.2 font sizes wide and one high.
    let wide = LABELLED_TICK + GAP + 3.2 * size + 1.0;
    let high = LABELLED_TICK + GAP + size + 1.0;
    // A label at a corner reaches half its own size past the next edge.
    let beside_lon = sides.south == Edge::Labels || sides.north == Edge::Labels;
    let beside_lat = sides.west == Edge::Labels || sides.east == Edge::Labels;
    let side = |edge: Edge, labelled: f64, overhang: bool, half: f64| match edge {
        Edge::Labels => labelled,
        _ if overhang => half,
        _ => BARE,
    };
    Margins {
        left: side(sides.west, wide, beside_lon, 1.6 * size + 1.0),
        right: side(sides.east, wide, beside_lon, 1.6 * size + 1.0),
        top: side(sides.north, high, beside_lat, 0.5 * size + BARE),
        bottom: side(sides.south, high, beside_lat, 0.5 * size + BARE),
    }
}

/// The outline, with ticks and labels on the edges that ask for them.
pub fn draw(svg: &mut Svg, map: &Map, frame: &Frame, sides: Sides) -> Result<(), Error> {
    let positive = |v: f64| v > 0.0 && v.is_finite();
    if !positive(frame.annotate) || frame.tick.is_some_and(|tick| !positive(tick)) {
        return Err(Error::Spec(
            "the frame's annotate and tick must be positive".to_owned(),
        ));
    }
    let pen = r##" fill="none" stroke="#000000" stroke-width="0.353" stroke-linejoin="miter""##;
    svg.push(&format!(
        r#"<path d="{}"{pen}/>"#,
        svg::path([map.outline.as_slice()], true)
    ));
    let centre = centroid(&map.outline);
    let region = map.region;
    let font = Font {
        size_pt: frame.font_pt,
        bold: false,
        color: "#000000".to_owned(),
    };
    let size = frame.font_pt * MM_PER_PT;
    let mut ticks = Vec::new();
    let edges = [
        (
            sides.west,
            Side::West,
            region.west,
            [region.south, region.north],
        ),
        (
            sides.east,
            Side::East,
            region.east,
            [region.south, region.north],
        ),
        (
            sides.south,
            Side::South,
            region.south,
            [region.west, region.east],
        ),
        (
            sides.north,
            Side::North,
            region.north,
            [region.west, region.east],
        ),
    ];
    for (edge, side, fixed, span) in edges {
        if edge == Edge::Bare {
            continue;
        }
        let at = |v: f64| match side {
            Side::West | Side::East => [fixed, v],
            Side::South | Side::North => [v, fixed],
        };
        let steps = [Some(frame.annotate), frame.tick];
        for (labelled, step) in steps
            .into_iter()
            .enumerate()
            .filter_map(|(k, s)| s.map(|s| (k == 0, s)))
        {
            for value in multiples(span, step) {
                if !labelled && is_multiple(value, frame.annotate) {
                    continue;
                }
                let [lon, lat] = at(value);
                let Some((point, normal)) = edge_normal(map, [lon, lat], side, centre) else {
                    continue;
                };
                let length = if labelled { LABELLED_TICK } else { TICK };
                ticks.push([
                    point,
                    [point[0] + normal[0] * length, point[1] + normal[1] * length],
                ]);
                if labelled && edge == Edge::Labels {
                    let reach = LABELLED_TICK + GAP;
                    let mut spot = [point[0] + normal[0] * reach, point[1] + normal[1] * reach];
                    let (anchor, text) = match side {
                        Side::West => (Anchor::End, latitude(lat)),
                        Side::East => (Anchor::Start, latitude(lat)),
                        Side::South => {
                            spot[1] += 0.37 * size;
                            (Anchor::Middle, longitude(lon))
                        }
                        Side::North => {
                            spot[1] -= 0.35 * size;
                            (Anchor::Middle, longitude(lon))
                        }
                    };
                    svg.push(&svg::text(spot, &text, &font, anchor, 0.0)?);
                }
            }
        }
    }
    svg.push(&format!(
        r#"<path d="{}"{pen}/>"#,
        svg::path(ticks.iter().map(|tick| tick.as_slice()), false)
    ));
    Ok(())
}

#[derive(Clone, Copy)]
enum Side {
    West,
    East,
    South,
    North,
}

/// A point on an edge and the unit normal there pointing out of the map.
fn edge_normal(
    map: &Map,
    [lon, lat]: [f64; 2],
    side: Side,
    centre: [f64; 2],
) -> Option<([f64; 2], [f64; 2])> {
    let point = map.page(lon, lat)?;
    const NUDGE: f64 = 0.01;
    let (a, b) = match side {
        Side::West | Side::East => (map.page(lon, lat - NUDGE)?, map.page(lon, lat + NUDGE)?),
        Side::South | Side::North => (map.page(lon - NUDGE, lat)?, map.page(lon + NUDGE, lat)?),
    };
    let tangent = [b[0] - a[0], b[1] - a[1]];
    let length = tangent[0].hypot(tangent[1]);
    if length == 0.0 {
        return None;
    }
    let mut normal = [tangent[1] / length, -tangent[0] / length];
    if normal[0] * (point[0] - centre[0]) + normal[1] * (point[1] - centre[1]) < 0.0 {
        normal = [-normal[0], -normal[1]];
    }
    Some((point, normal))
}

fn centroid(points: &[[f64; 2]]) -> [f64; 2] {
    let n = points.len().max(1) as f64;
    let sum = points
        .iter()
        .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
    [sum[0] / n, sum[1] / n]
}

/// Multiples of `step` from `span[0]` to `span[1]`.
fn multiples(span: [f64; 2], step: f64) -> Vec<f64> {
    let first = (span[0] / step - 1e-9).ceil() as i64;
    let last = (span[1] / step + 1e-9).floor() as i64;
    (first..=last).map(|k| k as f64 * step).collect()
}

fn is_multiple(value: f64, step: f64) -> bool {
    let ratio = value / step;
    (ratio - ratio.round()).abs() < 1e-9
}

/// A longitude as `80°W`, `180°` or `0°`, east of Greenwich up to 180.
fn longitude(lon: f64) -> String {
    let lon = 180.0 - (180.0 - lon).rem_euclid(360.0);
    let degrees = svg::decimal(lon.abs());
    match lon {
        _ if lon.abs() < 1e-9 || (lon.abs() - 180.0).abs() < 1e-9 => format!("{degrees}°"),
        _ if lon < 0.0 => format!("{degrees}°W"),
        _ => format!("{degrees}°E"),
    }
}

/// A latitude as `10°S`, `0°` or `20°N`.
fn latitude(lat: f64) -> String {
    let degrees = svg::decimal(lat.abs());
    match lat {
        _ if lat.abs() < 1e-9 => "0°".to_owned(),
        _ if lat < 0.0 => format!("{degrees}°S"),
        _ => format!("{degrees}°N"),
    }
}

/// Meridians and parallels at the labelled ticks.
pub fn graticule(svg: &mut Svg, map: &Map, frame: &Frame) -> Result<(), Error> {
    let Some(pen) = &frame.graticule else {
        return Ok(());
    };
    let region = map.region;
    let mut lines = Vec::new();
    let along = |[a, b]: [f64; 2]| -> Vec<f64> {
        let steps = ((b - a) / 0.5).ceil().max(1.0) as usize;
        (0..=steps)
            .map(|k| a + (b - a) * k as f64 / steps as f64)
            .collect()
    };
    for lon in multiples([region.west, region.east], frame.annotate) {
        lines.push(
            along([region.south, region.north])
                .into_iter()
                .filter_map(|lat| map.page(lon, lat))
                .collect(),
        );
    }
    for lat in multiples([region.south, region.north], frame.annotate) {
        lines.push(
            along([region.west, region.east])
                .into_iter()
                .filter_map(|lon| map.page(lon, lat))
                .collect(),
        );
    }
    let lines: Vec<Vec<[f64; 2]>> = lines;
    svg.push(&format!(
        r#"<path d="{}"{}/>"#,
        svg::path(lines.iter().map(Vec::as_slice), false),
        svg::stroke(pen)?
    ));
    Ok(())
}

const BAR_GAP: f64 = 4.0;
const BAR_HEIGHT: f64 = 3.0;
const BAR_WIDTH: f64 = 0.6;
const BAR_FONT_PT: f64 = 8.0;

/// A colour bar centred under the map with its top at `top`; returns the
/// height it takes.
pub fn colour_bar(svg: &mut Svg, map: &Map, top: f64, legend: &Legend) -> Result<f64, Error> {
    let width = map.width * BAR_WIDTH;
    let left = map.origin[0] + (map.width - width) / 2.0;
    let y = top + BAR_GAP;
    let id = svg.id("ramp");
    let last = legend.scale.colours.len() - 1;
    let stops: String = legend
        .scale
        .colours
        .iter()
        .enumerate()
        .map(|(k, &rgb)| {
            format!(
                r#"<stop offset="{}" stop-color="{}"/>"#,
                num(k as f64 / last as f64),
                crate::colour::hex(rgb)
            )
        })
        .collect();
    svg.def(&format!(
        r#"<linearGradient id="{id}" x1="0" x2="1" y1="0" y2="0">{stops}</linearGradient>"#
    ));
    svg.push(&format!(
        r##"<rect x="{}" y="{}" width="{}" height="{BAR_HEIGHT}" fill="url(#{id})" stroke="#000000" stroke-width="0.25"/>"##,
        num(left),
        num(y),
        num(width)
    ));
    let size = BAR_FONT_PT * MM_PER_PT;
    let font = Font {
        size_pt: BAR_FONT_PT,
        bold: false,
        color: "#000000".to_owned(),
    };
    let [lo, hi] = legend.scale.range;
    let mut ticks = Vec::new();
    for value in multiples([lo, hi], nice_step(hi - lo)) {
        let x = left + (value - lo) / (hi - lo) * width;
        ticks.push([[x, y + BAR_HEIGHT], [x, y + BAR_HEIGHT + TICK]]);
        let at = [x, y + BAR_HEIGHT + TICK + 0.37 * size + 0.3];
        svg.push(&svg::text(
            at,
            &svg::decimal(value),
            &font,
            Anchor::Middle,
            0.0,
        )?);
    }
    svg.push(&format!(
        r##"<path d="{}" stroke="#000000" stroke-width="0.25"/>"##,
        svg::path(ticks.iter().map(|tick| tick.as_slice()), false)
    ));
    let label_y = y + BAR_HEIGHT + TICK + size + 1.5 + 0.5 * size;
    svg.push(&svg::text(
        [left + width / 2.0, label_y],
        &legend.label,
        &font,
        Anchor::Middle,
        0.0,
    )?);
    Ok(label_y + size - top)
}

/// A step of 1, 2 or 5 times a power of ten giving about five ticks.
fn nice_step(span: f64) -> f64 {
    let raw = span / 5.0;
    let power = 10f64.powf(raw.log10().floor());
    let ratio = raw / power;
    let factor = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|&f| f >= ratio - 1e-9)
        .unwrap_or(10.0);
    factor * power
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_read_like_gmt() {
        let sides = Sides::parse("WSen").unwrap();
        assert_eq!(
            sides,
            Sides {
                west: Edge::Labels,
                east: Edge::Ticks,
                south: Edge::Labels,
                north: Edge::Ticks
            }
        );
        assert!(Sides::parse("WSx").is_err());
    }

    #[test]
    fn labels_name_the_hemisphere() {
        assert_eq!(longitude(280.0), "80°W");
        assert_eq!(longitude(-80.0), "80°W");
        assert_eq!(longitude(180.0), "180°");
        assert_eq!(longitude(360.0), "0°");
        assert_eq!(longitude(140.0), "140°E");
        assert_eq!(longitude(12.5), "12.5°E");
        assert_eq!(latitude(-10.0), "10°S");
        assert_eq!(latitude(0.0), "0°");
        assert_eq!(latitude(60.0), "60°N");
    }

    #[test]
    fn ticks_fall_on_multiples() {
        assert_eq!(multiples([120.0, 300.0], 20.0).len(), 10);
        assert_eq!(
            multiples([-65.0, 61.0], 20.0),
            [-60.0, -40.0, -20.0, 0.0, 20.0, 40.0, 60.0]
        );
        assert_eq!(nice_step(3.0), 1.0);
        assert_eq!(nice_step(24.0), 5.0);
        assert_eq!(nice_step(100.0), 20.0);
    }
}
