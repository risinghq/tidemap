//! A whole map from its spec.

use std::path::Path;

use crate::Error;
use crate::frame::{self, Sides};
use crate::layers;
use crate::map::{Map, Projection};
use crate::spec::{Anchor, Font, Layer, ProjectionSpec, Region, Spec};
use crate::svg::{self, MM_PER_PT, Svg};

const TITLE_PT: f64 = 12.0;

/// The region an azimuthal projection is built over; it ignores it.
const GLOBE: Region = Region {
    west: -180.0,
    east: 180.0,
    south: -90.0,
    north: 90.0,
};

/// The map as an SVG document. Grid and contour paths are read relative to
/// `base`.
pub fn render_svg(spec: &Spec, base: &Path) -> Result<String, Error> {
    check(spec)?;
    // A hemisphere has no straight edges to tick, as in GMT's global view.
    let sides = Sides::parse(if spec.region.is_some() {
        &spec.frame.sides
    } else {
        ""
    })?;
    let margins = frame::margins(sides, spec.frame.font_pt);
    let title = if spec.title.is_some() {
        TITLE_PT * MM_PER_PT + 4.0
    } else {
        0.0
    };
    let map = match spec.region {
        Some(region) => Map::new(
            Projection::new(spec.projection, region),
            region,
            spec.width_mm,
        ),
        None => Map::hemisphere(Projection::new(spec.projection, GLOBE), spec.width_mm),
    }
    .moved([margins.left, margins.top + title]);

    let mut svg = Svg::default();
    let clip = svg.id("map");
    svg.def(&format!(
        r#"<clipPath id="{clip}"><path d="{}"/></clipPath>"#,
        svg::path([map.outline.as_slice()], true)
    ));
    let open = format!(r##"<g clip-path="url(#{clip})">"##);
    let mut legends = Vec::new();
    let mut clipped = false;
    for layer in &spec.layers {
        // As in GMT, a point is drawn whole when its anchor is on the map;
        // grids, contours and coasts are cut at the map's edge.
        let whole = matches!(
            layer,
            Layer::Markers(_) | Layer::Beachball(_) | Layer::Text(_)
        );
        if whole == clipped {
            svg.push(if clipped { "</g>" } else { &open });
            clipped = !clipped;
        }
        legends.extend(layers::draw(&mut svg, &map, layer, base)?);
    }
    if !clipped {
        svg.push(&open);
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
    if !spec.width_mm.is_finite() || spec.width_mm <= 0.0 {
        return Err(Error::Spec(
            "width_mm must be finite and positive".to_owned(),
        ));
    }
    let Some(region) = spec.region else {
        return match spec.projection {
            ProjectionSpec::Azimuthal { .. } => Ok(()),
            _ => Err(Error::Spec(
                "only an azimuthal map may leave out the region".to_owned(),
            )),
        };
    };
    let finite = [region.west, region.east, region.south, region.north]
        .iter()
        .all(|v| v.is_finite());
    if !finite {
        return Err(Error::Spec("the region must be finite".to_owned()));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(json: &str) -> Spec {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn an_azimuthal_map_without_a_region_shows_the_hemisphere() {
        // Callao is 69° from the centre and the second point 170°.
        let svg = render_svg(
            &spec(
                r##"{
                  "projection": {"kind": "azimuthal", "lon": 210, "lat": -10},
                  "width_mm": 100,
                  "layers": [
                    {"kind": "coast", "land": "#bebebe"},
                    {"kind": "markers", "points": [
                      {"lon": -77.17, "lat": -12.07, "label": "CALL"},
                      {"lon": 40, "lat": 10, "label": "FAR"}
                    ]}
                  ],
                  "frame": {"annotate": 20, "tick": 10, "sides": "WSen"}
                }"##,
            ),
            Path::new("."),
        )
        .unwrap();
        assert!(
            svg.contains(r#"width="106mm" height="106mm""#),
            "{}",
            &svg[..200]
        );
        assert!(svg.contains(">CALL<"));
        assert!(!svg.contains(">FAR<"));
        assert!(!svg.contains('°'), "a hemisphere has no edge labels");
    }

    #[test]
    fn only_an_azimuthal_map_may_leave_out_the_region() {
        let error = render_svg(
            &spec(r#"{"projection": {"kind": "mercator"}, "width_mm": 100}"#),
            Path::new("."),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("only an azimuthal map"),
            "{error}"
        );
    }
}
