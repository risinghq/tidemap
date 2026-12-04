//! A grid drawn as an image over the map area.

use crate::colour::Scale;
use crate::grid::Grid;
use crate::map::Map;

/// Pixels per inch of grid images in the SVG.
pub const DPI: f64 = 200.0;

/// An RGBA image covering the map's bounding box, transparent outside the
/// region and where the grid has no value.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Colour each pixel by the grid's value at the point the pixel's centre
/// projects back to.
pub fn draw(map: &Map, grid: &Grid, scale: &Scale, opacity: f64) -> Image {
    let width = (map.width / 25.4 * DPI).round().max(1.0) as u32;
    let height = (map.height / 25.4 * DPI).round().max(1.0) as u32;
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    for (row, line) in rgba.chunks_exact_mut(width as usize * 4).enumerate() {
        let py = map.origin[1] + (row as f64 + 0.5) / height as f64 * map.height;
        for (column, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let px = map.origin[0] + (column as f64 + 0.5) / width as f64 * map.width;
            let colour = map
                .unpage(px, py)
                .and_then(|[lon, lat]| grid.sample(lon, lat))
                .and_then(|value| scale.colour(f64::from(value)));
            if let Some([r, g, b]) = colour {
                pixel.copy_from_slice(&[r, g, b, alpha]);
            }
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

impl Image {
    /// The image as a PNG file.
    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder
            .write_header()
            .expect("writing to a Vec cannot fail");
        writer
            .write_image_data(&self.rgba)
            .expect("the buffer matches the header");
        writer.finish().expect("writing to a Vec cannot fail");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::tests::synthetic;
    use crate::map::Projection;
    use crate::spec::{Beyond, ProjectionSpec, Ramp, Region};

    #[test]
    fn pixels_take_the_colour_of_the_grid_beneath() {
        let region = Region {
            west: 270.0,
            east: 290.0,
            south: -20.0,
            north: 0.0,
        };
        let map = Map::new(
            Projection::new(ProjectionSpec::PlateCarree, region),
            region,
            25.4,
        );
        // Values rise west to east, and the eastern quarter has none.
        let grid = synthetic([-90.0, -70.0, -20.0, 0.0], [21, 21], 0.01, |lon, _| {
            (lon < -75.0).then_some(lon + 90.0)
        });
        let ramp = Ramp::Colours(vec!["#000000".into(), "#ffffff".into()]);
        let scale = Scale::new(&ramp, [0.0, 15.0], Beyond::Clamp, Beyond::Clamp).unwrap();
        let image = draw(&map, &grid, &scale, 1.0);
        assert_eq!([image.width, image.height], [200, 200]);
        let pixel = |x: usize, y: usize| &image.rgba[(y * 200 + x) * 4..][..4];
        // Pixel centres sit 0.05° east of the grid's columns, so the value
        // under column k is 0.1·k + 0.05.
        assert_eq!(pixel(0, 100), [1, 1, 1, 255]);
        assert_eq!(pixel(100, 100), [171, 171, 171, 255]);
        assert_eq!(pixel(199, 100)[3], 0);
        assert!(image.png().starts_with(b"\x89PNG"));
    }
}
