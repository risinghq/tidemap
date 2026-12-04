//! Grids: quantised little-endian u16 values with a JSON header beside them.
//!
//! `NAME.u16` holds `width × height` values in rows from north to south.
//! `NAME.json` holds `west`, `east`, `south`, `north` (cell centres), `width`,
//! `height`, `scale`, an optional `offset`, `nodata` and `unit`. A stored
//! value `v` other than `nodata` means `v × scale + offset`.

use std::path::Path;

use serde::Deserialize;

use crate::Error;

#[derive(Debug, Clone, Deserialize)]
pub struct Header {
    pub west: f64,
    pub east: f64,
    pub south: f64,
    pub north: f64,
    pub width: usize,
    pub height: usize,
    pub scale: f64,
    #[serde(default)]
    pub offset: f64,
    pub nodata: u16,
    #[serde(default)]
    pub unit: String,
}

/// A grid's values, NaN where it has none.
#[derive(Debug, Clone)]
pub struct Grid {
    pub header: Header,
    /// Rows from north to south.
    pub values: Vec<f32>,
}

impl Grid {
    /// Read `stem.json` and `stem.u16`.
    pub fn read(stem: &Path) -> Result<Self, Error> {
        let with = |extension: &str| {
            let mut name = stem.as_os_str().to_owned();
            name.push(extension);
            std::path::PathBuf::from(name)
        };
        let header_path = with(".json");
        let text = std::fs::read_to_string(&header_path)
            .map_err(|error| Error::io(&header_path, error))?;
        let header: Header = serde_json::from_str(&text)
            .map_err(|error| Error::Grid(format!("{}: {error}", header_path.display())))?;
        let data_path = with(".u16");
        let bytes = std::fs::read(&data_path).map_err(|error| Error::io(&data_path, error))?;
        Self::from_bytes(header, &bytes)
            .map_err(|why| Error::Grid(format!("{}: {why}", data_path.display())))
    }

    /// A grid from its header and the bytes of its `.u16` file.
    pub fn from_bytes(header: Header, bytes: &[u8]) -> Result<Self, String> {
        let count = header.width * header.height;
        if header.width < 2 || header.height < 2 {
            return Err(format!(
                "a {}×{} grid is too small",
                header.width, header.height
            ));
        }
        if bytes.len() != count * 2 {
            return Err(format!("{} bytes for {count} values", bytes.len()));
        }
        if !(header.east > header.west && header.north > header.south) {
            return Err("the bounds are empty".to_owned());
        }
        let values = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                let raw = u16::from_le_bytes(pair);
                if raw == header.nodata {
                    f32::NAN
                } else {
                    (f64::from(raw) * header.scale + header.offset) as f32
                }
            })
            .collect();
        Ok(Self { header, values })
    }

    /// Degrees between columns and between rows.
    pub fn spacing(&self) -> [f64; 2] {
        let h = &self.header;
        [
            (h.east - h.west) / (h.width - 1) as f64,
            (h.north - h.south) / (h.height - 1) as f64,
        ]
    }

    /// The value at column `i`, row `j` from the north.
    pub fn at(&self, i: usize, j: usize) -> f32 {
        self.values[j * self.header.width + i]
    }

    /// Longitude of column `i`.
    pub fn lon(&self, i: usize) -> f64 {
        self.header.west + i as f64 * self.spacing()[0]
    }

    /// Latitude of row `j`, counted from the north.
    pub fn lat(&self, j: usize) -> f64 {
        self.header.north - j as f64 * self.spacing()[1]
    }

    /// The value at a point, interpolated between the four nearest cells, or
    /// the nearest of them that has a value when any lacks one. The point may
    /// lie half a cell past the outer centres. Its longitude may be off by any
    /// multiple of 360°.
    pub fn sample(&self, lon: f64, lat: f64) -> Option<f32> {
        let h = &self.header;
        let [dx, dy] = self.spacing();
        let lon = h.west - dx / 2.0 + (lon - h.west + dx / 2.0).rem_euclid(360.0);
        let fx = (lon - h.west) / dx;
        let fy = (h.north - lat) / dy;
        let (w, ht) = (h.width as f64, h.height as f64);
        if !(-0.5..=w - 0.5).contains(&fx) || !(-0.5..=ht - 0.5).contains(&fy) {
            return None;
        }
        let fx = fx.clamp(0.0, w - 1.0);
        let fy = fy.clamp(0.0, ht - 1.0);
        let i = (fx.floor() as usize).min(h.width - 2);
        let j = (fy.floor() as usize).min(h.height - 2);
        let (tx, ty) = ((fx - i as f64) as f32, (fy - j as f64) as f32);
        let corners = [
            (self.at(i, j), (1.0 - tx) * (1.0 - ty), tx + ty),
            (self.at(i + 1, j), tx * (1.0 - ty), 1.0 - tx + ty),
            (self.at(i, j + 1), (1.0 - tx) * ty, tx + 1.0 - ty),
            (self.at(i + 1, j + 1), tx * ty, 2.0 - tx - ty),
        ];
        if corners.iter().all(|corner| !corner.0.is_nan()) {
            return Some(
                corners
                    .iter()
                    .map(|&(value, weight, _)| value * weight)
                    .sum(),
            );
        }
        corners
            .iter()
            .filter(|corner| !corner.0.is_nan())
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|corner| corner.0)
    }

    /// The finite values' least and greatest.
    pub fn extent(&self) -> Option<[f32; 2]> {
        let mut finite = self.values.iter().copied().filter(|v| !v.is_nan());
        let first = finite.next()?;
        Some(finite.fold([first, first], |[lo, hi], v| [lo.min(v), hi.max(v)]))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A grid of `f(lon, lat)` over a box, quantised at `scale`.
    pub fn synthetic(
        [west, east, south, north]: [f64; 4],
        [width, height]: [usize; 2],
        scale: f64,
        f: impl Fn(f64, f64) -> Option<f64>,
    ) -> Grid {
        let header = Header {
            west,
            east,
            south,
            north,
            width,
            height,
            scale,
            offset: 0.0,
            nodata: u16::MAX,
            unit: "m".to_owned(),
        };
        let mut bytes = Vec::new();
        for j in 0..height {
            let lat = north - j as f64 * (north - south) / (height - 1) as f64;
            for i in 0..width {
                let lon = west + i as f64 * (east - west) / (width - 1) as f64;
                let raw = f(lon, lat).map_or(u16::MAX, |v| (v / scale).round() as u16);
                bytes.extend(raw.to_le_bytes());
            }
        }
        Grid::from_bytes(header, &bytes).unwrap()
    }

    #[test]
    fn a_grid_reads_from_its_files() {
        let dir = std::env::temp_dir().join(format!("tidemap-grid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let header = r#"{"west": 280, "east": 282, "south": -13, "north": -12,
            "width": 3, "height": 2, "scale": 0.5, "offset": -10, "nodata": 65535,
            "unit": "m", "order": "rows from north to south"}"#;
        std::fs::write(dir.join("h.json"), header).unwrap();
        let raw: Vec<u8> = [0u16, 1, 2, 3, 65535, 40]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        std::fs::write(dir.join("h.u16"), raw).unwrap();
        let grid = Grid::read(&dir.join("h")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(grid.at(0, 0), -10.0);
        assert_eq!(grid.at(2, 0), -9.0);
        assert!(grid.at(1, 1).is_nan());
        assert_eq!(grid.at(2, 1), 10.0);
        assert_eq!(grid.header.unit, "m");
    }

    #[test]
    fn sampling_interpolates_and_wraps_longitude() {
        let grid = synthetic([280.0, 284.0, -14.0, -10.0], [5, 5], 0.001, |lon, lat| {
            Some(lon - 270.0 + (lat + 20.0))
        });
        // A plane is interpolated exactly, at either name of the longitude.
        for lon in [281.3, 281.3 - 360.0, 281.3 + 720.0] {
            let value = grid.sample(lon, -11.6).unwrap();
            assert!((value - 19.7).abs() < 2e-3, "{lon}: {value}");
        }
        assert!(grid.sample(284.4, -12.0).is_some());
        assert!(grid.sample(284.6, -12.0).is_none());
        assert!(grid.sample(282.0, -9.0).is_none());
    }

    #[test]
    fn sampling_beside_a_gap_takes_the_nearest_value() {
        let grid = synthetic([0.0, 1.0, 0.0, 1.0], [2, 2], 1.0, |lon, lat| {
            (lon + lat > 0.5).then_some(lon * 10.0 + lat * 100.0)
        });
        // The south-west corner has no value; near it the nearest valued
        // corner is taken, never a blend with the gap.
        assert_eq!(grid.sample(0.1, 0.4), Some(100.0));
        assert_eq!(grid.sample(0.4, 0.1), Some(10.0));
        assert!((grid.sample(0.9, 0.9).unwrap() - 110.0).abs() < 1e-9);
    }
}
