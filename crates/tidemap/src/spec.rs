//! The map description a caller writes as JSON.

use serde::Deserialize;

/// A whole map: projection, region, size, layers drawn in order, and frame.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub projection: ProjectionSpec,
    /// None shows the whole hemisphere about an azimuthal projection's
    /// centre, inside a circle with no edge ticks or labels, as GMT draws
    /// `-JA` over a longitude-latitude region.
    #[serde(default)]
    pub region: Option<Region>,
    /// Width of the map area, without the frame's labels.
    pub width_mm: f64,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub frame: Frame,
    #[serde(default)]
    pub title: Option<String>,
}

/// A longitude-latitude box in degrees. `east` may exceed 180, as in
/// 120 to 300 for the whole Pacific; it must exceed `west`.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub west: f64,
    pub east: f64,
    pub south: f64,
    pub north: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ProjectionSpec {
    Mercator,
    PlateCarree,
    /// Lambert azimuthal equal-area about a centre.
    Azimuthal {
        lon: f64,
        lat: f64,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Layer {
    Grid(GridLayer),
    Contours(ContourLayer),
    Coast(CoastLayer),
    Markers(MarkerLayer),
    Beachball(BeachballLayer),
    Text(TextLayer),
}

/// A grid drawn as colour.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridLayer {
    /// Path of the grid without its extension; `.u16` and `.json` are added.
    /// Relative paths are taken from the spec file's directory.
    pub path: String,
    pub ramp: Ramp,
    /// Values mapped to the ramp's first and last colours.
    pub range: [f64; 2],
    #[serde(default)]
    pub below: Beyond,
    #[serde(default)]
    pub above: Beyond,
    #[serde(default = "one")]
    pub opacity: f64,
    /// Draws a colour bar under the map with this label.
    #[serde(default)]
    pub legend: Option<String>,
}

/// Colours spread evenly over a range: a built-in name or a list of `#rrggbb`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Ramp {
    Named(String),
    Colours(Vec<String>),
}

/// What a value outside the range shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Beyond {
    /// The nearest end colour.
    #[default]
    Clamp,
    /// Nothing.
    Clear,
}

/// Contour lines of a grid.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourLayer {
    pub path: String,
    /// Distance between levels; levels are its multiples.
    pub interval: f64,
    #[serde(default)]
    pub pen: Pen,
    #[serde(default)]
    pub label: Option<ContourLabel>,
}

/// Labels on contour lines: the level divided by `divide`, then `suffix`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourLabel {
    #[serde(default = "one")]
    pub divide: f64,
    #[serde(default)]
    pub suffix: String,
    #[serde(default = "label_pt")]
    pub size_pt: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoastLayer {
    /// Land fill; none leaves land unfilled.
    #[serde(default)]
    pub land: Option<String>,
    /// Water fill, drawn under the land.
    #[serde(default)]
    pub water: Option<String>,
    #[serde(default = "shore")]
    pub shore: Option<Pen>,
    #[serde(default)]
    pub borders: Option<Pen>,
    #[serde(default)]
    pub resolution: CoastResolution,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoastResolution {
    /// 10m for maps finer than about 0.05° per mm, else 50m.
    #[default]
    Auto,
    #[serde(rename = "10m")]
    Fine,
    #[serde(rename = "50m")]
    Coarse,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkerLayer {
    #[serde(default)]
    pub shape: Shape,
    #[serde(default = "marker_mm")]
    pub size_mm: f64,
    #[serde(default = "black")]
    pub fill: String,
    #[serde(default)]
    pub pen: Option<Pen>,
    #[serde(default)]
    pub label: Font,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    #[default]
    Circle,
    Triangle,
    Square,
    Diamond,
    Cross,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub lon: f64,
    pub lat: f64,
    #[serde(default)]
    pub label: Option<String>,
}

/// A double-couple focal mechanism, lower hemisphere.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeachballLayer {
    /// The epicentre.
    pub lon: f64,
    pub lat: f64,
    /// Where the ball is drawn, if not on the epicentre; a line joins them.
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    /// Strike, dip and rake in degrees (Aki and Richards).
    pub strike: f64,
    pub dip: f64,
    pub rake: f64,
    #[serde(default = "ball_mm")]
    pub size_mm: f64,
    #[serde(default = "black")]
    pub fill: String,
    #[serde(default)]
    pub pen: Pen,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextLayer {
    pub lon: f64,
    pub lat: f64,
    pub text: String,
    #[serde(default)]
    pub font: Font,
    #[serde(default)]
    pub anchor: Anchor,
    #[serde(default)]
    pub angle: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    Start,
    #[default]
    Middle,
    End,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Font {
    #[serde(default = "label_pt")]
    pub size_pt: f64,
    #[serde(default)]
    pub bold: bool,
    #[serde(default = "black")]
    pub color: String,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            size_pt: label_pt(),
            bold: false,
            color: black(),
        }
    }
}

/// A line style.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pen {
    #[serde(default = "half")]
    pub width_pt: f64,
    #[serde(default = "black")]
    pub color: String,
    /// Dash and gap lengths in points.
    #[serde(default)]
    pub dash: Option<Vec<f64>>,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            width_pt: half(),
            color: black(),
            dash: None,
        }
    }
}

/// Ticks and labels on the map's edges.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// Degrees between labelled ticks.
    #[serde(default = "annotate")]
    pub annotate: f64,
    /// Degrees between unlabelled ticks; none draws only labelled ones.
    #[serde(default)]
    pub tick: Option<f64>,
    /// Edges as GMT writes them: an upper-case letter of W, E, S, N ticks and
    /// labels that edge, a lower-case one only ticks it.
    #[serde(default = "sides")]
    pub sides: String,
    /// Draws the meridians and parallels at the labelled ticks.
    #[serde(default)]
    pub graticule: Option<Pen>,
    #[serde(default = "frame_pt")]
    pub font_pt: f64,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            annotate: annotate(),
            tick: None,
            sides: sides(),
            graticule: None,
            font_pt: frame_pt(),
        }
    }
}

fn one() -> f64 {
    1.0
}
fn half() -> f64 {
    0.5
}
fn label_pt() -> f64 {
    8.0
}
fn frame_pt() -> f64 {
    9.0
}
fn marker_mm() -> f64 {
    3.0
}
fn ball_mm() -> f64 {
    6.0
}
fn annotate() -> f64 {
    10.0
}
fn sides() -> String {
    "WSen".to_owned()
}
fn black() -> String {
    "#000000".to_owned()
}
fn shore() -> Option<Pen> {
    Some(Pen::default())
}
