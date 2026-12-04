# tidemap

`tidemap` draws maps for tsunami and earthquake reports: a grid in colour, its
contours, coasts and borders, station markers, focal mechanisms and text,
inside a frame with labelled edges and colour bars. You describe the map in
JSON. It writes SVG you can edit or put in a web page, PNG for a report, or
PDF with vector paths and embedded fonts. It is one binary with the coasts
and fonts built in: you need neither GMT nor Ghostscript.

## Install

```bash
uv tool install tidemap
```

`pipx install tidemap`, `pip install tidemap` and `cargo install tidemap` work
too.

## Use

```bash
tidemap render map.json -o map.svg
tidemap render map.json -o map.png --dpi 300
tidemap render map.json -o map.pdf
```

The output's extension picks the format; PNG defaults to 300 dpi. Grid paths
in the spec are relative to the spec's folder.
[examples/pacific.json](examples/pacific.json) draws arrival times over the
Pacific. Its grid is made up: a wave at a uniform 200 m/s from off Lima.

```json
{
  "projection": {"kind": "mercator"},
  "region": {"west": 120, "east": 300, "south": -65, "north": 61},
  "width_mm": 160,
  "title": "Tsunami travel time",
  "layers": [
    {"kind": "grid", "path": "ttt", "ramp": "arrival", "range": [0, 24], "legend": "Arrival time (h)"},
    {"kind": "coast", "land": "#bdbdbd", "shore": {"width_pt": 0.25}},
    {"kind": "contours", "path": "ttt", "interval": 2, "pen": {"dash": [2, 2]}, "label": {"suffix": "h"}},
    {"kind": "markers", "shape": "triangle", "fill": "#d7191c",
     "points": [{"lon": -77.15, "lat": -12.07, "label": "Callao"}]},
    {"kind": "beachball", "lon": -77.5, "lat": -12, "at": [-95, -25],
     "strike": 329, "dip": 14, "rake": 98, "label": "Mw 8.5"},
    {"kind": "text", "lon": -150, "lat": 0, "text": "PACIFIC OCEAN"}
  ],
  "frame": {"annotate": 20, "tick": 10, "sides": "WSne"}
}
```

## The spec

- `projection`: `mercator`, `plate-carree`, or `azimuthal` (Lambert
  azimuthal equal-area) with a centre `lon` and `lat`.
- `region`: `west`, `east`, `south` and `north` in degrees. `east` may pass
  180, as in 120 to 300 for the whole Pacific. An `azimuthal` map may leave
  it out to show the whole hemisphere about its centre, inside a circle with
  no edge ticks or labels.
- `width_mm`: the width of the map area. The projection sets the height.
- `layers`, drawn in order. Grids, contours and coasts are cut at the map's
  edge; a marker, beachball or text is drawn whole, labels too, when its
  point is on the map, and the page grows to hold a label that passes it:
  - `grid`: a grid in colour. `ramp` is a built-in name (`height`,
    `arrival` or `ocean`) or a list of colours, spread over `range`.
    `below` and `above` choose `clamp` or `clear` for values outside it.
    `legend` adds a colour bar under the map.
  - `contours`: lines at multiples of `interval`, with an optional `label`
    (`divide`, `suffix`, `size_pt`).
  - `coast`: Natural Earth land and borders, at 1:10m on fine maps and 1:50m
    on coarse ones unless `resolution` says which. `land`, `water`, `shore`
    and `borders` are each optional.
  - `markers`: points drawn as a `circle`, `triangle`, `square`, `diamond`
    or `cross`, each with an optional label.
  - `beachball`: a double-couple mechanism from strike, dip and rake (Aki and
    Richards), on the lower hemisphere in equal-area projection. `at` draws
    it away from the epicentre with a line back.
  - `text`: a label at a point, with `font`, `anchor` and `angle`.
- `frame`: labelled ticks every `annotate` degrees, plain ticks every
  `tick`, and `sides` as GMT writes them: `WSen` labels the west and south
  edges and only ticks the east and north. `graticule` takes a pen and draws
  the meridians and parallels at the labelled ticks.
- `title`: a line above the map.

A pen is `width_pt`, `color` and an optional `dash` in points. A font is
`size_pt`, `bold` and `color`.

### Grids

A grid is two files with one stem. `NAME.u16` holds little-endian unsigned
16-bit values, row by row from north to south. `NAME.json` describes them:

```json
{"west": 120, "east": 300, "south": -65, "north": 61, "width": 181, "height": 127,
 "scale": 0.01, "offset": 0, "nodata": 65535, "unit": "h"}
```

The bounds are the centres of the corner cells. A value is
`raw * scale + offset`, and `nodata` marks a cell with no value.

## Library

The `tidemap` crate is both the command and a library. `tidemap::render_svg`
takes a `Spec` and returns the SVG, and `tidemap::output` turns the SVG into
PNG or PDF. Without default features the library draws only SVG and does not
build resvg or svg2pdf. The API is at [docs.rs](https://docs.rs/tidemap).

## Development

```bash
mise run check   # fmt, clippy, docs and tests, as CI runs them
```

`mise run coast DIR` rebuilds the embedded coasts from the Natural Earth
GeoJSON files in `DIR`.

## Licence

tidemap is licensed under the Apache License 2.0; see [LICENSE](LICENSE). The
coasts and borders come from [Natural Earth](https://www.naturalearthdata.com),
which is in the public domain. The built-in fonts are Liberation Sans, under
the SIL Open Font License (`crates/tidemap/data/fonts/OFL.txt`). The colour
ramps are ColorBrewer schemes by Cynthia Brewer, under the Apache License 2.0.
