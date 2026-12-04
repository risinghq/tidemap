//! Drawing each kind of layer onto the map.

use std::path::Path;

use base64::Engine;

use crate::Error;
use crate::beachball;
use crate::clip;
use crate::coast::{self, Resolution};
use crate::colour::Scale;
use crate::contour;
use crate::grid::Grid;
use crate::map::Map;
use crate::raster;
use crate::spec::{
    Anchor, BeachballLayer, CoastLayer, CoastResolution, ContourLayer, Font, GridLayer, Layer,
    MarkerLayer, Pen, Region, Shape, TextLayer,
};
use crate::svg::{self, MM_PER_PT, Svg, num};

/// A colour bar to draw under the map.
pub struct Legend {
    pub scale: Scale,
    pub label: String,
}

/// Draw one layer. A grid layer with a legend returns it.
pub fn draw(svg: &mut Svg, map: &Map, layer: &Layer, base: &Path) -> Result<Option<Legend>, Error> {
    match layer {
        Layer::Grid(layer) => return grid(svg, map, layer, base),
        Layer::Contours(layer) => contours(svg, map, layer, base)?,
        Layer::Coast(layer) => coast(svg, map, layer)?,
        Layer::Markers(layer) => markers(svg, map, layer)?,
        Layer::Beachball(layer) => ball(svg, map, layer)?,
        Layer::Text(layer) => text(svg, map, layer)?,
    }
    Ok(None)
}

fn grid(svg: &mut Svg, map: &Map, layer: &GridLayer, base: &Path) -> Result<Option<Legend>, Error> {
    let grid = Grid::read(&base.join(&layer.path))?;
    let scale = Scale::new(&layer.ramp, layer.range, layer.below, layer.above)?;
    let image = raster::draw(map, &grid, &scale, layer.opacity);
    let data = base64::engine::general_purpose::STANDARD.encode(image.png());
    svg.push(&format!(
        r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" href="data:image/png;base64,{data}"/>"#,
        num(map.origin[0]),
        num(map.origin[1]),
        num(map.width),
        num(map.height)
    ));
    Ok(layer.legend.as_ref().map(|label| Legend {
        scale,
        label: label.clone(),
    }))
}

/// Contour lines shorter than this on the page carry no label.
const LABELLED_MM: f64 = 25.0;

fn contours(svg: &mut Svg, map: &Map, layer: &ContourLayer, base: &Path) -> Result<(), Error> {
    let grid = Grid::read(&base.join(&layer.path))?;
    let levels = contour::levels(&grid, layer.interval).map_err(Error::Spec)?;
    // Move the grid by whole turns so it sits over the region, then draw it
    // as it lies; the clip path trims what falls outside.
    let h = &grid.header;
    let middle = |a: f64, b: f64| (a + b) / 2.0;
    let shift = 360.0
        * ((middle(map.region.west, map.region.east) - middle(h.west, h.east)) / 360.0).round();
    let mut lines = Vec::new();
    for line in contour::trace(&grid, &levels) {
        let points: Vec<[f64; 2]> = line
            .points
            .iter()
            .map(|&[lon, lat]| [lon + shift, lat])
            .collect();
        for page in map.lines(&points) {
            lines.push((line.level, page));
        }
    }
    svg.push(&format!(
        r#"<path d="{}"{}/>"#,
        svg::path(lines.iter().map(|(_, page)| page.as_slice()), false),
        svg::stroke(&layer.pen)?
    ));
    let Some(style) = &layer.label else {
        return Ok(());
    };
    let font = Font {
        size_pt: style.size_pt,
        bold: false,
        color: layer.pen.color.clone(),
    };
    for (level, page) in &lines {
        let content = contour::label(*level, style);
        let half = [
            svg::text_length(&content, &font) / 2.0,
            font.size_pt * svg::MM_PER_PT / 2.0,
        ];
        let on_map = |p: [f64; 2]| map.unpage(p[0], p[1]).is_some();
        let Some((at, angle)) = label_place(page, half, on_map) else {
            continue;
        };
        let element = svg::text(at, &content, &font, Anchor::Middle, angle)?;
        svg.push(&element.replacen(
            "<text ",
            r##"<text stroke="#ffffff" stroke-width="0.6" stroke-linejoin="round" paint-order="stroke" "##,
            1,
        ));
    }
    Ok(())
}

/// Places tried on each side of a line's middle, as fractions of its length.
const LABEL_SLIDE: [f64; 9] = [0.0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.35, 0.4];

/// Where a long line carries its label: the point nearest the line's middle
/// whose label box, `half` its length and height either way, has every corner
/// on the map, so the frame never cuts it. With the point comes the direction
/// of the line there in degrees counter-clockwise, turned to read left to
/// right.
fn label_place(
    page: &[[f64; 2]],
    half: [f64; 2],
    on_map: impl Fn([f64; 2]) -> bool,
) -> Option<([f64; 2], f64)> {
    let step = |k: usize| (page[k + 1][0] - page[k][0]).hypot(page[k + 1][1] - page[k][1]);
    let length: f64 = (0..page.len() - 1).map(step).sum();
    if length < LABELLED_MM {
        return None;
    }
    let fits = |(at, angle): ([f64; 2], f64)| {
        let (sin, cos) = angle.to_radians().sin_cos();
        // Along the text and across it, on a page whose y points down.
        let along = [cos * half[0], -sin * half[0]];
        let across = [sin * half[1], cos * half[1]];
        [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .iter()
            .all(|&(a, b)| {
                on_map([
                    at[0] + a * along[0] + b * across[0],
                    at[1] + a * along[1] + b * across[1],
                ])
            })
    };
    LABEL_SLIDE
        .iter()
        .flat_map(|&slide| [0.5 - slide, 0.5 + slide])
        .filter_map(|fraction| point_along(page, fraction * length))
        .find(|&place| fits(place))
}

/// The point `distance` along a line and the line's direction there, turned
/// to read left to right.
fn point_along(page: &[[f64; 2]], distance: f64) -> Option<([f64; 2], f64)> {
    let step = |k: usize| (page[k + 1][0] - page[k][0]).hypot(page[k + 1][1] - page[k][1]);
    let mut walked = 0.0;
    for k in 0..page.len() - 1 {
        let next = walked + step(k);
        if next >= distance {
            let t = (distance - walked) / step(k).max(f64::MIN_POSITIVE);
            let [a, b] = [page[k], page[k + 1]];
            let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let mut angle = (a[1] - b[1]).atan2(b[0] - a[0]).to_degrees();
            if angle > 90.0 {
                angle -= 180.0;
            } else if angle < -90.0 {
                angle += 180.0;
            }
            return Some((at, angle));
        }
        walked = next;
    }
    None
}

/// Maps finer than this many mm per degree use the 1:10m coast.
const FINE_MM_PER_DEGREE: f64 = 20.0;

/// Curved projections bend straight lines; points this many degrees apart
/// draw them smooth.
const CURVE_STEP: f64 = 0.5;

fn coast(svg: &mut Svg, map: &Map, layer: &CoastLayer) -> Result<(), Error> {
    let resolution = match layer.resolution {
        CoastResolution::Fine => Resolution::Fine,
        CoastResolution::Coarse => Resolution::Coarse,
        CoastResolution::Auto if map.mm_per_degree() >= FINE_MM_PER_DEGREE => Resolution::Fine,
        CoastResolution::Auto => Resolution::Coarse,
    };
    let data = coast::embedded(resolution);
    let degrees = |part: &coast::Part| -> Vec<[f64; 2]> {
        part.iter()
            .map(|&[lon, lat]| [f64::from(lon) * coast::UNIT, f64::from(lat) * coast::UNIT])
            .collect()
    };
    let dense = |points: Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        if map.projection.curves() {
            clip::densify(&points, CURVE_STEP)
        } else {
            points
        }
    };
    // A region map cuts lines at its edges in longitude and latitude; a
    // hemisphere takes them whole and cuts them at the horizon.
    let pieces = |line: &[[f64; 2]]| -> Vec<Vec<[f64; 2]>> {
        if map.hemisphere {
            map.lines(&dense(line.to_vec()))
        } else {
            clipped(line, map.region)
                .into_iter()
                .flat_map(|piece| map.lines(&dense(piece)))
                .collect()
        }
    };
    if let Some(water) = &layer.water {
        svg.push(&format!(
            r#"<path d="{}" fill="{}"/>"#,
            svg::path([map.outline.as_slice()], true),
            svg::colour(water)?
        ));
    }
    let rings: Vec<Vec<[f64; 2]>> = data.land.iter().map(degrees).collect();
    if let Some(land) = &layer.land {
        let mut areas = Vec::new();
        for ring in &rings {
            if map.hemisphere {
                areas.extend(map.area(&dense(ring.clone())));
                continue;
            }
            for shifted in shifts(ring, map.region) {
                let mut inside = clip::polygon(&shifted, map.region);
                if inside.len() >= 3 {
                    inside.push(inside[0]);
                    areas.extend(map.area(&dense(inside)));
                }
            }
        }
        svg.push(&format!(
            r#"<path d="{}" fill="{}" fill-rule="evenodd"/>"#,
            svg::path(areas.iter().map(Vec::as_slice), true),
            svg::colour(land)?
        ));
    }
    if let Some(pen) = &layer.shore {
        let mut shore = Vec::new();
        for ring in &rings {
            let mut closed = ring.clone();
            if closed.first() != closed.last() {
                closed.push(closed[0]);
            }
            for piece in split_at_seams(&closed) {
                shore.extend(pieces(&piece));
            }
        }
        stroke_lines(svg, &shore, pen)?;
    }
    if let Some(pen) = &layer.borders {
        let borders: Vec<Vec<[f64; 2]>> = data
            .borders
            .iter()
            .flat_map(|part| pieces(&degrees(part)))
            .collect();
        stroke_lines(svg, &borders, pen)?;
    }
    Ok(())
}

fn stroke_lines(svg: &mut Svg, lines: &[Vec<[f64; 2]>], pen: &Pen) -> Result<(), Error> {
    svg.push(&format!(
        r#"<path d="{}"{}/>"#,
        svg::path(lines.iter().map(Vec::as_slice), false),
        svg::stroke(pen)?
    ));
    Ok(())
}

/// The copies of a line moved by whole turns that may overlap the region.
fn shifts(points: &[[f64; 2]], region: Region) -> Vec<Vec<[f64; 2]>> {
    let (mut west, mut east) = (f64::MAX, f64::MIN);
    for point in points {
        west = west.min(point[0]);
        east = east.max(point[0]);
    }
    [-360.0, 0.0, 360.0]
        .into_iter()
        .filter(|turn| west + turn <= region.east && east + turn >= region.west)
        .map(|turn| points.iter().map(|&[lon, lat]| [lon + turn, lat]).collect())
        .collect()
}

/// The pieces of a line inside the region, at every shift.
fn clipped(points: &[[f64; 2]], region: Region) -> Vec<Vec<[f64; 2]>> {
    shifts(points, region)
        .iter()
        .flat_map(|shifted| clip::polyline(shifted, region))
        .collect()
}

/// A ring split where it runs along a cut in the data rather than a shore:
/// the antimeridian, where Natural Earth divides land that crosses it, and
/// the south pole, which closes Antarctica.
fn split_at_seams(ring: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let on_antimeridian = |lon: f64| {
        let r = (lon - 180.0).rem_euclid(360.0);
        r < 1e-6 || r > 360.0 - 1e-6
    };
    let seam = |a: [f64; 2], b: [f64; 2]| {
        on_antimeridian(a[0]) && on_antimeridian(b[0]) || a[1] <= -89.99 && b[1] <= -89.99
    };
    let mut pieces = vec![vec![ring[0]]];
    for pair in ring.windows(2) {
        if seam(pair[0], pair[1]) {
            pieces.push(vec![pair[1]]);
        } else {
            pieces.last_mut().expect("there is a piece").push(pair[1]);
        }
    }
    pieces.retain(|piece| piece.len() > 1);
    pieces
}

fn markers(svg: &mut Svg, map: &Map, layer: &MarkerLayer) -> Result<(), Error> {
    let fill = svg::colour(&layer.fill)?;
    let outline = match &layer.pen {
        Some(pen) => svg::stroke(pen)?.replacen(r#" fill="none""#, "", 1),
        None => String::new(),
    };
    let r = layer.size_mm / 2.0;
    for point in &layer.points {
        let Some([x, y]) = map.place(point.lon, point.lat) else {
            continue;
        };
        let shape = match layer.shape {
            Shape::Circle => format!(r#"<circle cx="{}" cy="{}" r="{}""#, num(x), num(y), num(r)),
            Shape::Square => format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}""#,
                num(x - r),
                num(y - r),
                num(2.0 * r),
                num(2.0 * r)
            ),
            Shape::Triangle => {
                // Equilateral, its centroid on the point.
                let corners = [
                    [x, y - r],
                    [x + r * 0.866, y + r * 0.5],
                    [x - r * 0.866, y + r * 0.5],
                ];
                format!(r#"<path d="{}""#, svg::path([corners.as_slice()], true))
            }
            Shape::Diamond => {
                let corners = [[x, y - r], [x + r, y], [x, y + r], [x - r, y]];
                format!(r#"<path d="{}""#, svg::path([corners.as_slice()], true))
            }
            Shape::Cross => {
                let arms = [[[x - r, y], [x + r, y]], [[x, y - r], [x, y + r]]];
                let pen = layer.pen.clone().unwrap_or_else(|| Pen {
                    color: layer.fill.clone(),
                    ..Pen::default()
                });
                svg.push(&format!(
                    r#"<path d="{}"{}/>"#,
                    svg::path(arms.iter().map(|arm| arm.as_slice()), false),
                    svg::stroke(&pen)?
                ));
                label(svg, [x, y], r, point.label.as_deref(), &layer.label)?;
                continue;
            }
        };
        svg.push(&format!(r#"{shape} fill="{fill}"{outline}/>"#));
        label(svg, [x, y], r, point.label.as_deref(), &layer.label)?;
    }
    Ok(())
}

/// A marker's label, to its right.
fn label(
    svg: &mut Svg,
    [x, y]: [f64; 2],
    r: f64,
    text: Option<&str>,
    font: &Font,
) -> Result<(), Error> {
    if let Some(text) = text {
        svg.label([x + r + 0.8, y], text, font, Anchor::Start, 0.0)?;
    }
    Ok(())
}

/// The radius of the dot on an epicentre drawn away from its ball.
const EPICENTRE_MM: f64 = 0.6;

fn ball(svg: &mut Svg, map: &Map, layer: &BeachballLayer) -> Result<(), Error> {
    let Some(epicentre) = map.place(layer.lon, layer.lat) else {
        return Ok(());
    };
    let centre = match layer.at {
        Some([lon, lat]) => map.place(lon, lat).ok_or_else(|| {
            Error::Spec(format!(
                "the beachball at {lon}, {lat} is outside the region"
            ))
        })?,
        None => epicentre,
    };
    let stroke = svg::stroke(&layer.pen)?;
    let pen_colour = svg::colour(&layer.pen.color)?;
    if layer.at.is_some() {
        svg.push(&format!(
            r#"<path d="{}"{stroke}/>"#,
            svg::path([[epicentre, centre].as_slice()], false)
        ));
        svg.push(&format!(
            r#"<circle cx="{}" cy="{}" r="{EPICENTRE_MM}" fill="{pen_colour}"/>"#,
            num(epicentre[0]),
            num(epicentre[1])
        ));
    }
    let r = layer.size_mm / 2.0;
    let place = |points: &Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        points
            .iter()
            .map(|p| [centre[0] + p[0] * r, centre[1] + p[1] * r])
            .collect()
    };
    let drawn = beachball::ball(layer.strike, layer.dip, layer.rake);
    let filled: Vec<Vec<[f64; 2]>> = drawn.filled.iter().map(place).collect();
    let planes: Vec<Vec<[f64; 2]>> = drawn.planes.iter().map(place).collect();
    let (cx, cy, radius) = (num(centre[0]), num(centre[1]), num(r));
    svg.push(&format!(
        r##"<circle cx="{cx}" cy="{cy}" r="{radius}" fill="#ffffff"/>"##
    ));
    svg.push(&format!(
        r#"<path d="{}" fill="{}"/>"#,
        svg::path(filled.iter().map(Vec::as_slice), true),
        svg::colour(&layer.fill)?
    ));
    svg.push(&format!(
        r#"<path d="{}"{stroke}/>"#,
        svg::path(planes.iter().map(Vec::as_slice), false)
    ));
    svg.push(&format!(
        r#"<circle cx="{cx}" cy="{cy}" r="{radius}"{stroke}/>"#
    ));
    if let Some(text) = &layer.label {
        let font = Font::default();
        let above = [
            centre[0],
            centre[1] - r - 0.6 - 0.35 * font.size_pt * MM_PER_PT,
        ];
        svg.label(above, text, &font, Anchor::Middle, 0.0)?;
    }
    Ok(())
}

fn text(svg: &mut Svg, map: &Map, layer: &TextLayer) -> Result<(), Error> {
    if let Some(at) = map.place(layer.lon, layer.lat) {
        svg.label(at, &layer.text, &layer.font, layer.anchor, layer.angle)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seams_split_a_ring_but_shores_do_not() {
        // Land east of the antimeridian down to the pole, as Natural Earth
        // stores Antarctica's western half.
        let ring = [
            [-180.0, -90.0],
            [-180.0, -80.0],
            [-170.0, -75.0],
            [-160.0, -78.0],
            [-160.0, -90.0],
            [-180.0, -90.0],
        ];
        let pieces = split_at_seams(&ring);
        assert_eq!(
            pieces,
            [vec![
                [-180.0, -80.0],
                [-170.0, -75.0],
                [-160.0, -78.0],
                [-160.0, -90.0]
            ]]
        );
    }

    #[test]
    fn a_long_line_is_labelled_at_its_middle_reading_left_to_right() {
        let leftward = [[40.0, 10.0], [20.0, 10.0], [0.0, 10.0]];
        let anywhere = |_: [f64; 2]| true;
        assert_eq!(
            label_place(&leftward, [3.0, 1.5], anywhere),
            Some(([20.0, 10.0], 0.0))
        );
        assert!(label_place(&[[0.0, 0.0], [10.0, 0.0]], [3.0, 1.5], anywhere).is_none());
    }

    #[test]
    fn a_label_moves_up_its_line_until_the_frame_no_longer_cuts_it() {
        // A line running down off the bottom of a map whose frame is y = 40;
        // its middle sits on the frame.
        let downward = [[10.0, 0.0], [10.0, 80.0]];
        let above_frame = |p: [f64; 2]| p[1] <= 40.0;
        let (at, angle) = label_place(&downward, [3.0, 1.5], above_frame).unwrap();
        assert_eq!(angle, -90.0);
        assert!(at[1] + 3.0 <= 40.0, "label reaches {}", at[1] + 3.0);
        assert!(
            at[1] > 30.0,
            "label moved further than it needed to: {at:?}"
        );
    }

    #[test]
    fn a_line_with_no_room_for_its_label_carries_none() {
        let along_frame = [[0.0, 40.0], [60.0, 40.0]];
        let above_frame = |p: [f64; 2]| p[1] <= 40.0;
        assert!(label_place(&along_frame, [3.0, 1.5], above_frame).is_none());
    }
}
