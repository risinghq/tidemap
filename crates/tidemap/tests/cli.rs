//! The `tidemap render` command, from a spec and grid on disk to each format.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh directory holding a travel-time grid that grows with distance
/// from (-77.5, -12), and a spec drawing every layer kind over it.
fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tidemap-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (width, height) = (91, 64);
    let mut bytes = Vec::with_capacity(width * height * 2);
    for j in 0..height {
        let lat = 61.0 - 126.0 * j as f64 / (height - 1) as f64;
        for i in 0..width {
            let lon = 120.0 + 180.0 * i as f64 / (width - 1) as f64 - 360.0;
            let hours = (lon + 77.5).hypot(lat + 12.0) / 6.0;
            let value: u16 = if hours > 20.0 {
                u16::MAX
            } else {
                (hours / 0.01).round() as u16
            };
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    fs::write(dir.join("ttt.u16"), bytes).unwrap();
    fs::write(
        dir.join("ttt.json"),
        format!(
            r#"{{"west": 120, "east": 300, "south": -65, "north": 61, "width": {width},
                "height": {height}, "scale": 0.01, "nodata": 65535, "unit": "h"}}"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("map.json"),
        r##"{
          "projection": {"kind": "mercator"},
          "region": {"west": 120, "east": 300, "south": -65, "north": 61},
          "width_mm": 160,
          "title": "Travel time",
          "layers": [
            {"kind": "grid", "path": "ttt", "ramp": "arrival", "range": [0, 20], "legend": "Arrival (h)"},
            {"kind": "coast", "land": "#bdbdbd", "shore": {"width_pt": 0.25}},
            {"kind": "contours", "path": "ttt", "interval": 2, "pen": {"dash": [2, 2]}, "label": {"suffix": "h"}},
            {"kind": "markers", "shape": "triangle", "fill": "#d7191c",
             "points": [{"lon": -77.15, "lat": -12.07, "label": "Callao"}]},
            {"kind": "beachball", "lon": -77.5, "lat": -12, "at": [-95, -25],
             "strike": 329, "dip": 14, "rake": 98, "label": "Mw 8.5"},
            {"kind": "text", "lon": -150, "lat": 0, "text": "PACIFIC OCEAN"}
          ],
          "frame": {"annotate": 20, "tick": 10, "sides": "WSne"}
        }"##,
    )
    .unwrap();
    dir
}

fn render(spec: &Path, out: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tidemap"))
        .args([
            "render".as_ref(),
            spec.as_os_str(),
            "-o".as_ref(),
            out.as_os_str(),
            "--dpi".as_ref(),
            "72".as_ref(),
        ])
        .output()
        .unwrap()
}

#[test]
fn a_spec_renders_to_svg_png_and_pdf() {
    let dir = fixture("formats");
    let spec = dir.join("map.json");
    for (file, magic) in [
        ("map.svg", &b"<svg"[..]),
        ("map.png", b"\x89PNG"),
        ("map.pdf", b"%PDF"),
    ] {
        let out = render(&spec, &dir.join(file));
        assert!(
            out.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let bytes = fs::read(dir.join(file)).unwrap();
        assert!(bytes.starts_with(magic), "{file} starts {:?}", &bytes[..8]);
    }
    let svg = fs::read_to_string(dir.join("map.svg")).unwrap();
    for part in [
        "Travel time",
        "Callao",
        "Mw 8.5",
        "PACIFIC OCEAN",
        "Arrival (h)",
        "80°W",
        "20°S",
        ">4h<",
        "linearGradient",
        "data:image/png;base64,",
    ] {
        assert!(svg.contains(part), "the SVG lacks {part:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bad_spec_fails_with_a_message() {
    let dir = fixture("bad");
    let spec = dir.join("map.json");
    let text = fs::read_to_string(&spec)
        .unwrap()
        .replace(r#""east": 300, "south""#, r#""east": 100, "south""#);
    fs::write(&spec, text).unwrap();
    let out = render(&spec, &dir.join("map.svg"));
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("east must exceed west"));
    let out = render(&dir.join("map.json"), &dir.join("map.gif"));
    assert!(!out.status.success());
    fs::remove_dir_all(dir).unwrap();
}
