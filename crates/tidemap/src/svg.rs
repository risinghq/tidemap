//! Writing SVG. Page units are millimetres; sizes given in points are
//! converted here.

use std::fmt::Write;

use crate::Error;
use crate::colour;
use crate::spec::{Anchor, Font, Pen};

/// Millimetres per typographic point.
pub const MM_PER_PT: f64 = 25.4 / 72.0;

/// The font stack on the root; the embedded Liberation Sans comes first so
/// PNG and PDF output match a browser that has it.
const FONT_FAMILY: &str = "Liberation Sans, Helvetica, Arial, sans-serif";

/// An SVG document being written.
#[derive(Default)]
pub struct Svg {
    defs: String,
    body: String,
    ids: usize,
    /// The box that labels added by [`Svg::label`] cover, as left, top,
    /// right and bottom.
    ink: Option<[f64; 4]>,
}

/// White space kept past a label that grows the page.
const INK_MARGIN: f64 = 1.0;

impl Svg {
    /// A fresh id for a definition.
    pub fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    /// Add an element to the definitions.
    pub fn def(&mut self, element: &str) {
        self.defs.push_str(element);
        self.defs.push('\n');
    }

    /// Add an element to the drawing, above what is there.
    pub fn push(&mut self, element: &str) {
        self.body.push_str(element);
        self.body.push('\n');
    }

    /// Add a text element, as [`text`] writes it, and grow the page to hold
    /// it.
    pub fn label(
        &mut self,
        at: [f64; 2],
        content: &str,
        font: &Font,
        anchor: Anchor,
        angle: f64,
    ) -> Result<(), Error> {
        self.push(&text(at, content, font, anchor, angle)?);
        let size = font.size_pt * MM_PER_PT;
        let long = text_length(content, font);
        let start = match anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => -long / 2.0,
            Anchor::End => -long,
        };
        // A turned label is held by the circle its unturned box turns in.
        let reach = (start.abs().max((start + long).abs())).hypot(size / 2.0);
        let ink = if angle == 0.0 {
            [
                at[0] + start,
                at[1] - size / 2.0,
                at[0] + start + long,
                at[1] + size / 2.0,
            ]
        } else {
            [at[0] - reach, at[1] - reach, at[0] + reach, at[1] + reach]
        };
        self.ink = Some(match self.ink {
            Some(box_) => [
                box_[0].min(ink[0]),
                box_[1].min(ink[1]),
                box_[2].max(ink[2]),
                box_[3].max(ink[3]),
            ],
            None => ink,
        });
        Ok(())
    }

    /// The document, `width` by `height` mm, grown on any side where a label
    /// passes it.
    pub fn finish(self, width: f64, height: f64) -> String {
        let [x0, y0, x1, y1] = match self.ink {
            Some([a, b, c, d]) => [
                (a - INK_MARGIN).min(0.0),
                (b - INK_MARGIN).min(0.0),
                (c + INK_MARGIN).max(width),
                (d + INK_MARGIN).max(height),
            ],
            None => [0.0, 0.0, width, height],
        };
        let (w, h) = (num(x1 - x0), num(y1 - y0));
        let (x, y) = (num(x0), num(y0));
        let mut out = String::new();
        writeln!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="{x} {y} {w} {h}" font-family="{FONT_FAMILY}">"#
        )
        .expect("writing to a String cannot fail");
        if !self.defs.is_empty() {
            out.push_str("<defs>\n");
            out.push_str(&self.defs);
            out.push_str("</defs>\n");
        }
        out.push_str(&self.body);
        out.push_str("</svg>\n");
        out
    }
}

/// A number with at most three decimals, which is a micrometre on the page.
pub fn num(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A value for a reader: whole numbers bare, others to two decimals.
pub fn decimal(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        return num(value.round());
    }
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Text made safe for element content and attribute values.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Path data for lines through page points, each closed with `Z` if asked.
pub fn path<'a>(lines: impl IntoIterator<Item = &'a [[f64; 2]]>, closed: bool) -> String {
    let mut out = String::new();
    for line in lines {
        let Some((first, rest)) = line.split_first() else {
            continue;
        };
        write!(out, "M{} {}", num(first[0]), num(first[1]))
            .expect("writing to a String cannot fail");
        for point in rest {
            write!(out, "L{} {}", num(point[0]), num(point[1]))
                .expect("writing to a String cannot fail");
        }
        if closed {
            out.push('Z');
        }
    }
    out
}

/// A colour as `#rrggbb`, checked.
pub fn colour(text: &str) -> Result<String, Error> {
    Ok(colour::hex(colour::parse(text)?))
}

/// Stroke attributes for a pen, with no fill.
pub fn stroke(pen: &Pen) -> Result<String, Error> {
    let mut out = format!(
        r#" fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round""#,
        colour(&pen.color)?,
        num(pen.width_pt * MM_PER_PT)
    );
    if let Some(dash) = &pen.dash {
        if dash.is_empty()
            || dash.iter().any(|d| d.is_nan() || *d < 0.0)
            || dash.iter().all(|d| *d == 0.0)
        {
            return Err(Error::Spec(format!(
                "the dash {dash:?} is not a list of lengths"
            )));
        }
        let lengths: Vec<String> = dash.iter().map(|d| num(d * MM_PER_PT)).collect();
        write!(out, r#" stroke-dasharray="{}""#, lengths.join(" "))
            .expect("writing to a String cannot fail");
    }
    Ok(out)
}

/// The estimated length of a line of text in mm; no font metrics are read, so
/// it is an average glyph width times the character count.
pub fn text_length(content: &str, font: &Font) -> f64 {
    let size = font.size_pt * MM_PER_PT;
    content.chars().count() as f64 * size * if font.bold { 0.68 } else { 0.62 }
}

/// A text element at a page point, its baseline moved so `anchor` is the
/// text's middle height. `angle` is degrees counter-clockwise.
pub fn text(
    at: [f64; 2],
    content: &str,
    font: &Font,
    anchor: Anchor,
    angle: f64,
) -> Result<String, Error> {
    let size = font.size_pt * MM_PER_PT;
    let anchor = match anchor {
        Anchor::Start => "start",
        Anchor::Middle => "middle",
        Anchor::End => "end",
    };
    let mut out = format!(
        r#"<text x="{}" y="{}" font-size="{}" fill="{}" text-anchor="{anchor}""#,
        num(at[0]),
        num(at[1] + 0.35 * size),
        num(size),
        colour(&font.color)?
    );
    if font.bold {
        out.push_str(r#" font-weight="bold""#);
    }
    if angle != 0.0 {
        write!(
            out,
            r#" transform="rotate({} {} {})""#,
            num(-angle),
            num(at[0]),
            num(at[1])
        )
        .expect("writing to a String cannot fail");
    }
    write!(out, ">{}</text>", escape(content)).expect("writing to a String cannot fail");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_past_the_edge_grows_the_page() {
        let mut svg = Svg::default();
        svg.label([95.0, 50.0], "MATA", &Font::default(), Anchor::Start, 0.0)
            .unwrap();
        let document = svg.finish(100.0, 100.0);
        let viewbox = document.split(r#"viewBox=""#).nth(1).unwrap();
        let [x, y, w, h]: [f64; 4] = viewbox
            .split('"')
            .next()
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect::<Vec<f64>>()
            .try_into()
            .unwrap();
        assert_eq!([x, y, h], [0.0, 0.0, 100.0]);
        assert!(x + w > 95.0 + 4.0 * 8.0 * MM_PER_PT * 0.5, "{w}");
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(2.50049), "2.5");
        assert_eq!(num(-1.23456), "-1.235");
    }

    #[test]
    fn pens_and_text_become_attributes() {
        let pen = Pen {
            width_pt: 0.5,
            color: "gray".to_owned(),
            dash: Some(vec![4.0, 2.0]),
        };
        let attributes = stroke(&pen).unwrap();
        assert!(attributes.contains(r##"stroke="#808080""##), "{attributes}");
        assert!(
            attributes.contains(r#"stroke-dasharray="1.411 0.706""#),
            "{attributes}"
        );
        let bad = Pen {
            dash: Some(vec![]),
            ..pen
        };
        assert!(stroke(&bad).is_err());
        let element = text([1.0, 2.0], "A<B", &Font::default(), Anchor::Start, 90.0).unwrap();
        assert!(
            element.contains("A&lt;B") && element.contains("rotate(-90 1 2)"),
            "{element}"
        );
    }
}
