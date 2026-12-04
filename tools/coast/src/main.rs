//! Convert Natural Earth land polygons and land border lines (GeoJSON) into a
//! tidemap coast file.
//!
//! Usage: `tidemap-coast LAND.geojson BORDERS.geojson OUT.bin`

use std::process::ExitCode;

use serde_json::Value;
use tidemap::coast::{Coast, Part, UNIT, encode};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [land, borders, out] = args.as_slice() else {
        eprintln!("usage: tidemap-coast LAND.geojson BORDERS.geojson OUT.bin");
        return ExitCode::from(2);
    };
    match run(land, borders, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tidemap-coast: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(land: &str, borders: &str, out: &str) -> Result<(), String> {
    let coast = Coast {
        land: parts(&read(land)?, &["Polygon", "MultiPolygon"])?,
        borders: parts(&read(borders)?, &["LineString", "MultiLineString"])?,
    };
    let bytes = encode(&coast);
    std::fs::write(out, &bytes).map_err(|error| format!("{out}: {error}"))?;
    let points: usize = coast.land.iter().chain(&coast.borders).map(Vec::len).sum();
    println!(
        "{out}: {} rings, {} lines, {points} points, {} bytes",
        coast.land.len(),
        coast.borders.len(),
        bytes.len()
    );
    Ok(())
}

fn read(path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))
}

/// Every ring or line of the features' geometries, quantised.
fn parts(collection: &Value, kinds: &[&str]) -> Result<Vec<Part>, String> {
    let features = collection["features"]
        .as_array()
        .ok_or("not a FeatureCollection")?;
    let mut out = Vec::new();
    for feature in features {
        let geometry = &feature["geometry"];
        let kind = geometry["type"].as_str().unwrap_or_default();
        if !kinds.contains(&kind) {
            return Err(format!("unexpected geometry {kind:?}"));
        }
        let depth = match kind {
            "LineString" => 0,
            "Polygon" | "MultiLineString" => 1,
            _ => 2,
        };
        collect(&geometry["coordinates"], depth, &mut out)?;
    }
    Ok(out)
}

fn collect(value: &Value, depth: usize, out: &mut Vec<Part>) -> Result<(), String> {
    let items = value.as_array().ok_or("coordinates are not an array")?;
    if depth > 0 {
        return items
            .iter()
            .try_for_each(|item| collect(item, depth - 1, out));
    }
    let mut part: Part = Vec::with_capacity(items.len());
    for position in items {
        let lon = position[0].as_f64().ok_or("bad longitude")?;
        let lat = position[1].as_f64().ok_or("bad latitude")?;
        let point = [(lon / UNIT).round() as i32, (lat / UNIT).round() as i32];
        if part.last() != Some(&point) {
            part.push(point);
        }
    }
    if part.len() >= 2 {
        out.push(part);
    }
    Ok(())
}
