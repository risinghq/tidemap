//! PNG and PDF from the SVG that [`render_svg`](crate::render_svg) writes.
//!
//! Both read the SVG with the Liberation Sans fonts built in, so text looks
//! the same on every machine.

use resvg::{tiny_skia, usvg};

use crate::Error;

/// Pixels per inch in the PNG unless asked otherwise.
pub const DPI: f64 = 300.0;

/// SVG lengths in mm convert to pixels at this many per inch.
const SVG_DPI: f64 = 96.0;

/// The SVG as a PNG at `dpi`, on white.
pub fn png(svg: &str, dpi: f64) -> Result<Vec<u8>, Error> {
    if !(dpi > 0.0 && dpi <= 2400.0) {
        return Err(Error::Output(format!("dpi {dpi} is outside 0 to 2400")));
    }
    let tree = parse(svg)?;
    let scale = (dpi / SVG_DPI) as f32;
    let size = tree.size();
    let (width, height) = (
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    );
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| Error::Output(format!("cannot make a {width}x{height} image")))?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|why| Error::Output(why.to_string()))
}

/// The SVG as a one-page PDF with vector paths and embedded fonts.
pub fn pdf(svg: &str) -> Result<Vec<u8>, Error> {
    let tree = parse(svg)?;
    svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions::default(),
    )
    .map_err(|why| Error::Output(why.to_string()))
}

fn parse(svg: &str) -> Result<usvg::Tree, Error> {
    let mut options = usvg::Options::default();
    let fonts = options.fontdb_mut();
    fonts.load_font_data(include_bytes!("../data/fonts/LiberationSans-Regular.ttf").to_vec());
    fonts.load_font_data(include_bytes!("../data/fonts/LiberationSans-Bold.ttf").to_vec());
    fonts.set_sans_serif_family("Liberation Sans");
    options.font_family = "Liberation Sans".to_owned();
    usvg::Tree::from_str(svg, &options).map_err(|why| Error::Output(why.to_string()))
}
