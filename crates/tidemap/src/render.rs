//! A whole map from its spec.

use std::path::Path;

use crate::Error;
use crate::frame::{self, Sides};
use crate::layers;
use crate::map::{Map, Projection};
use crate::spec::{Anchor, Font, Spec};
use crate::svg::{self, MM_PER_PT, Svg};

const TITLE_PT: f64 = 12.0;

/// The map as an SVG document. Grid and contour paths are read relative to
/// `base`.
pub fn render_svg(spec: &Spec, base: &Path) -> Result<String, Error> {
    check(spec)?;
    let sides = Sides::parse(&spec.frame.sides)?;
    let margins = frame::margins(sides, spec.frame.font_pt);
    let title = if spec.title.is_some() {
        TITLE_PT * MM_PER_PT + 4.0
    } else {
        0.0
    };
    let projection = Projection::new(spec.projection, spec.region);
    let map =
        Map::new(projection, spec.region, spec.width_mm).moved([margins.left, margins.top + title]);

    let mut svg = Svg::default();
    let clip = svg.id("map");
    svg.def(&format!(
        r#"<clipPath id="{clip}"><path d="{}"/></clipPath>"#,
        svg::path([map.outline.as_slice()], true)
    ));
    svg.push(&format!(r##"<g clip-path="url(#{clip})">"##));
    let mut legends = Vec::new();
    for layer in &spec.layers {
        legends.extend(layers::draw(&mut svg, &map, layer, base)?);
    }
    frame::graticule(&mut svg, &map, &spec.frame)?;
    svg.push("</g>");
    frame::draw(&mut svg, &map, &spec.frame, sides)?;

    let mut bottom = map.origin[1] + map.height + margins.bottom;
    for legend in &legends {
        bottom += frame::colour_bar(&mut svg, &map, bottom, legend)?;
    }
    let width = margins.left + map.width + margins.right;
    if let Some(text) = &spec.title {
        let font = Font {
            size_pt: TITLE_PT,
            bold: true,
            color: "#000000".to_owned(),
        };
        let at = [
            margins.left + map.width / 2.0,
            2.0 + TITLE_PT * MM_PER_PT * 0.5,
        ];
        svg.push(&svg::text(at, text, &font, Anchor::Middle, 0.0)?);
    }
    let height = bottom + if legends.is_empty() { 0.0 } else { 2.0 };
    Ok(svg.finish(width, height))
}

fn check(spec: &Spec) -> Result<(), Error> {
    let region = spec.region;
    let finite = [
        spec.width_mm,
        region.west,
        region.east,
        region.south,
        region.north,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !finite || spec.width_mm <= 0.0 {
        return Err(Error::Spec(
            "width_mm and the region must be finite, and width_mm positive".to_owned(),
        ));
    }
    if region.east <= region.west || region.east - region.west > 360.0 {
        return Err(Error::Spec(format!(
            "the region runs west {} to east {}; east must exceed west by at most 360",
            region.west, region.east
        )));
    }
    if !(-90.0 <= region.south && region.south < region.north && region.north <= 90.0) {
        return Err(Error::Spec(format!(
            "the region runs south {} to north {}; need -90 <= south < north <= 90",
            region.south, region.north
        )));
    }
    Ok(())
}
