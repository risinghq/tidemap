//! Colours and colour ramps.

use crate::Error;
use crate::spec::{self, Beyond};

pub type Rgb = [u8; 3];

/// Built-in ramps, low to high. All are ColorBrewer schemes (Cynthia Brewer,
/// Apache-2.0), chosen to read in greyscale and for red-green colour blindness.
const RAMPS: &[(&str, &[Rgb])] = &[
    // RdYlBu reversed: wave height.
    (
        "height",
        &[
            [44, 123, 182],
            [171, 217, 233],
            [255, 255, 191],
            [253, 174, 97],
            [215, 25, 28],
        ],
    ),
    // RdPu reversed: arrival time, early dark.
    (
        "arrival",
        &[
            [73, 0, 106],
            [174, 1, 126],
            [247, 104, 161],
            [252, 197, 192],
            [255, 247, 243],
        ],
    ),
    // Blues reversed: depth below sea level, deep dark.
    (
        "ocean",
        &[
            [8, 48, 107],
            [33, 113, 181],
            [107, 174, 214],
            [198, 219, 239],
            [247, 251, 255],
        ],
    ),
];

/// Parse `#rrggbb`, `#rgb`, or one of a few names.
pub fn parse(text: &str) -> Result<Rgb, Error> {
    let bad = || Error::Spec(format!("unknown colour {text:?}"));
    let named = match text {
        "black" => Some([0, 0, 0]),
        "white" => Some([255, 255, 255]),
        "red" => Some([255, 0, 0]),
        "blue" => Some([0, 0, 255]),
        "gray" | "grey" => Some([128, 128, 128]),
        "lightgray" | "lightgrey" => Some([211, 211, 211]),
        _ => None,
    };
    if let Some(rgb) = named {
        return Ok(rgb);
    }
    let hex = text.strip_prefix('#').ok_or_else(bad)?;
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    match digits.as_slice() {
        [r, g, b] => Ok([r * 17, g * 17, b * 17]),
        [r1, r2, g1, g2, b1, b2] => Ok([r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2]),
        _ => Err(bad()),
    }
}

/// `#rrggbb` for SVG.
pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour ramp spread over a range of values.
#[derive(Debug, Clone)]
pub struct Scale {
    pub colours: Vec<Rgb>,
    pub range: [f64; 2],
    pub below: Beyond,
    pub above: Beyond,
}

impl Scale {
    pub fn new(
        ramp: &spec::Ramp,
        range: [f64; 2],
        below: Beyond,
        above: Beyond,
    ) -> Result<Self, Error> {
        let colours = match ramp {
            spec::Ramp::Named(name) => RAMPS
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, colours)| colours.to_vec())
                .ok_or_else(|| {
                    let names: Vec<_> = RAMPS.iter().map(|(name, _)| *name).collect();
                    Error::Spec(format!(
                        "unknown ramp {name:?}; known: {}",
                        names.join(", ")
                    ))
                })?,
            spec::Ramp::Colours(list) => list.iter().map(|c| parse(c)).collect::<Result<_, _>>()?,
        };
        if colours.len() < 2 {
            return Err(Error::Spec("a ramp needs two colours or more".to_owned()));
        }
        if range[1].is_nan() || range[0].is_nan() || range[1] <= range[0] {
            return Err(Error::Spec(format!("the range {range:?} is empty")));
        }
        Ok(Self {
            colours,
            range,
            below,
            above,
        })
    }

    /// The colour of a value; None when it shows nothing.
    pub fn colour(&self, value: f64) -> Option<Rgb> {
        let [lo, hi] = self.range;
        let t = (value - lo) / (hi - lo);
        if t < 0.0 && self.below == Beyond::Clear || t > 1.0 && self.above == Beyond::Clear {
            return None;
        }
        Some(self.at(t.clamp(0.0, 1.0)))
    }

    /// The colour at a fraction of the ramp, linear between stops.
    pub fn at(&self, t: f64) -> Rgb {
        let last = self.colours.len() - 1;
        let position = t * last as f64;
        let index = (position.floor() as usize).min(last - 1);
        let f = position - index as f64;
        let [a, b] = [self.colours[index], self.colours[index + 1]];
        std::array::from_fn(|k| {
            (f64::from(a[k]) + (f64::from(b[k]) - f64::from(a[k])) * f).round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_from_hex_and_names() {
        assert_eq!(parse("#4d4d4d").unwrap(), [77, 77, 77]);
        assert_eq!(parse("#fa0").unwrap(), [255, 170, 0]);
        assert_eq!(parse("white").unwrap(), [255, 255, 255]);
        assert!(parse("#12345").is_err());
        assert!(parse("teal").is_err());
    }

    #[test]
    fn a_scale_interpolates_and_handles_values_beyond_it() {
        let ramp = spec::Ramp::Colours(vec!["#000000".into(), "#ffffff".into()]);
        let scale = Scale::new(&ramp, [0.0, 2.0], Beyond::Clamp, Beyond::Clear).unwrap();
        assert_eq!(scale.colour(1.0), Some([128, 128, 128]));
        assert_eq!(scale.colour(-5.0), Some([0, 0, 0]));
        assert_eq!(scale.colour(2.0), Some([255, 255, 255]));
        assert_eq!(scale.colour(2.1), None);
        let height = Scale::new(
            &spec::Ramp::Named("height".into()),
            [0.0, 1.0],
            Beyond::Clamp,
            Beyond::Clamp,
        )
        .unwrap();
        assert_eq!(height.colour(0.5), Some([255, 255, 191]));
        assert!(
            Scale::new(
                &spec::Ramp::Named("jet".into()),
                [0.0, 1.0],
                Beyond::Clamp,
                Beyond::Clamp
            )
            .is_err()
        );
    }
}
