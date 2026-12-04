//! Coastlines and borders: the embedded Natural Earth data and its file format.
//!
//! A coast file is the magic `TMC1` followed by a zlib stream. The stream
//! holds two sections, land rings then border lines. Each section is a varint
//! count of parts; each part is a varint count of points, then each point as
//! zigzag varint deltas of longitude and latitude from the part's previous
//! point, in units of 1e-4 degree (about 11 m).

use std::io::{Read, Write};
use std::sync::OnceLock;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::Error;

const MAGIC: &[u8; 4] = b"TMC1";

/// Degrees per stored unit.
pub const UNIT: f64 = 1e-4;

/// A sequence of points in stored units, `[lon, lat]`.
pub type Part = Vec<[i32; 2]>;

/// Land polygons and land borders at one resolution.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coast {
    /// Rings of land polygons, holes included. Fill them with the even-odd rule.
    pub land: Vec<Part>,
    /// Country borders on land, as open lines.
    pub borders: Vec<Part>,
}

/// The resolutions shipped with the crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Natural Earth 1:10m.
    Fine,
    /// Natural Earth 1:50m.
    Coarse,
}

static FINE: OnceLock<Coast> = OnceLock::new();
static COARSE: OnceLock<Coast> = OnceLock::new();

/// The embedded coast at a resolution, decoded on first use.
pub fn embedded(resolution: Resolution) -> &'static Coast {
    let (cell, bytes): (_, &[u8]) = match resolution {
        Resolution::Fine => (&FINE, include_bytes!("../data/coast-10m.bin")),
        Resolution::Coarse => (&COARSE, include_bytes!("../data/coast-50m.bin")),
    };
    cell.get_or_init(|| decode(bytes).expect("the embedded coast file is valid"))
}

/// Encode a coast into the file format.
pub fn encode(coast: &Coast) -> Vec<u8> {
    let mut body = Vec::new();
    for section in [&coast.land, &coast.borders] {
        put_varint(&mut body, section.len() as u64);
        for part in section {
            put_varint(&mut body, part.len() as u64);
            let mut last = [0i32; 2];
            for point in part {
                for axis in 0..2 {
                    put_varint(&mut body, zigzag(point[axis] - last[axis]));
                }
                last = *point;
            }
        }
    }
    let mut out = MAGIC.to_vec();
    let mut encoder = ZlibEncoder::new(&mut out, Compression::best());
    encoder
        .write_all(&body)
        .expect("writing to a Vec cannot fail");
    encoder.finish().expect("writing to a Vec cannot fail");
    out
}

/// Decode a coast file.
pub fn decode(bytes: &[u8]) -> Result<Coast, Error> {
    let bad = |why: &str| Error::Coast(why.to_owned());
    let body = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| bad("missing TMC1 magic"))?;
    let mut raw = Vec::new();
    ZlibDecoder::new(body)
        .read_to_end(&mut raw)
        .map_err(|error| bad(&format!("bad zlib stream: {error}")))?;
    let mut cursor = raw.as_slice();
    let mut section = || -> Result<Vec<Part>, Error> {
        let count = get_varint(&mut cursor).ok_or_else(|| bad("truncated part count"))?;
        let mut parts = Vec::with_capacity(count.min(1 << 20) as usize);
        for _ in 0..count {
            let len = get_varint(&mut cursor).ok_or_else(|| bad("truncated point count"))?;
            let mut part = Vec::with_capacity(len.min(1 << 24) as usize);
            let mut last = [0i32; 2];
            for _ in 0..len {
                for value in &mut last {
                    let delta = get_varint(&mut cursor).ok_or_else(|| bad("truncated point"))?;
                    *value = value.wrapping_add(unzigzag(delta));
                }
                part.push(last);
            }
            parts.push(part);
        }
        Ok(parts)
    };
    let land = section()?;
    let borders = section()?;
    if !cursor.is_empty() {
        return Err(bad("trailing bytes"));
    }
    Ok(Coast { land, borders })
}

fn zigzag(value: i32) -> u64 {
    ((value << 1) ^ (value >> 31)) as u32 as u64
}

fn unzigzag(value: u64) -> i32 {
    let value = value as u32;
    ((value >> 1) as i32) ^ -((value & 1) as i32)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn get_varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coast_survives_encoding() {
        let coast = Coast {
            land: vec![vec![[-1_800_000, -900_000], [1_800_000, 899_999], [3, -4]]],
            borders: vec![vec![], vec![[i32::MAX / 4, i32::MIN / 4]]],
        };
        assert_eq!(decode(&encode(&coast)).unwrap(), coast);
    }

    #[test]
    fn a_truncated_file_is_an_error() {
        let bytes = encode(&Coast {
            land: vec![vec![[1, 2]]],
            borders: vec![],
        });
        assert!(decode(&bytes[..bytes.len() - 3]).is_err());
        assert!(decode(b"nope").is_err());
    }

    #[test]
    fn the_embedded_coasts_hold_the_continents() {
        for resolution in [Resolution::Fine, Resolution::Coarse] {
            let coast = embedded(resolution);
            assert!(coast.land.len() > 1000, "{resolution:?}");
            assert!(coast.borders.len() > 100, "{resolution:?}");
            // Callao, 77.15°W 12.05°S, lies on the South American ring.
            let near = coast.land.iter().flatten().any(|&[lon, lat]| {
                (f64::from(lon) * UNIT + 77.15).abs() < 0.1
                    && (f64::from(lat) * UNIT + 12.05).abs() < 0.1
            });
            assert!(near, "{resolution:?}");
        }
    }
}
