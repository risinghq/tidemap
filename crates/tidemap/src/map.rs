//! Projections and the placement of the projected region on the page.

use crate::spec::{ProjectionSpec, Region};

/// A map projection of the unit sphere. Longitudes and latitudes are degrees.
#[derive(Debug, Clone, Copy)]
pub struct Projection {
    kind: Kind,
    /// Central longitude.
    lon0: f64,
    sin_lat0: f64,
    cos_lat0: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Mercator,
    PlateCarree,
    Azimuthal,
}

/// Mercator stretches latitude without bound; points past this are held at it.
const MERCATOR_LIMIT: f64 = 89.5;

impl Projection {
    /// The projection for a spec. Cylindrical projections centre on the
    /// region's middle meridian.
    pub fn new(spec: ProjectionSpec, region: Region) -> Self {
        let middle = (region.west + region.east) / 2.0;
        let (kind, lon0, lat0) = match spec {
            ProjectionSpec::Mercator => (Kind::Mercator, middle, 0.0),
            ProjectionSpec::PlateCarree => (Kind::PlateCarree, middle, 0.0),
            ProjectionSpec::Azimuthal { lon, lat } => (Kind::Azimuthal, lon, lat),
        };
        let (sin_lat0, cos_lat0) = lat0.to_radians().sin_cos();
        Self {
            kind,
            lon0,
            sin_lat0,
            cos_lat0,
        }
    }

    /// Projected coordinates, y north. Cylindrical projections do not wrap
    /// longitude: a point 190° east of the centre lands past the right edge.
    /// None for the azimuthal centre's antipode.
    pub fn forward(&self, lon: f64, lat: f64) -> Option<[f64; 2]> {
        let dlon = (lon - self.lon0).to_radians();
        match self.kind {
            Kind::PlateCarree => Some([dlon, lat.to_radians()]),
            Kind::Mercator => {
                let lat = lat.clamp(-MERCATOR_LIMIT, MERCATOR_LIMIT).to_radians();
                let y = (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln();
                Some([dlon, y])
            }
            Kind::Azimuthal => {
                let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
                let (sin_dlon, cos_dlon) = dlon.sin_cos();
                let cos_c = self.sin_lat0 * sin_lat + self.cos_lat0 * cos_lat * cos_dlon;
                if cos_c <= -1.0 + 1e-12 {
                    return None;
                }
                let k = (2.0 / (1.0 + cos_c)).sqrt();
                Some([
                    k * cos_lat * sin_dlon,
                    k * (self.cos_lat0 * sin_lat - self.sin_lat0 * cos_lat * cos_dlon),
                ])
            }
        }
    }

    /// Longitude and latitude of projected coordinates; the longitude is near
    /// the central meridian. None outside the projection's domain.
    pub fn inverse(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        match self.kind {
            Kind::PlateCarree => {
                let lat = y.to_degrees();
                (lat.abs() <= 90.0).then(|| [self.lon0 + x.to_degrees(), lat])
            }
            Kind::Mercator => Some([
                self.lon0 + x.to_degrees(),
                (2.0 * y.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees(),
            ]),
            Kind::Azimuthal => {
                let rho = x.hypot(y);
                if rho > 2.0 {
                    return None;
                }
                if rho < 1e-15 {
                    return Some([self.lon0, self.sin_lat0.asin().to_degrees()]);
                }
                let c = 2.0 * (rho / 2.0).asin();
                let (sin_c, cos_c) = c.sin_cos();
                let lat = (cos_c * self.sin_lat0 + y * sin_c * self.cos_lat0 / rho)
                    .clamp(-1.0, 1.0)
                    .asin();
                let dlon =
                    (x * sin_c).atan2(rho * self.cos_lat0 * cos_c - y * self.sin_lat0 * sin_c);
                Some([self.lon0 + dlon.to_degrees(), lat.to_degrees()])
            }
        }
    }

    /// Whether straight lines in longitude and latitude bend on the map, so
    /// long edges need extra points.
    pub fn curves(&self) -> bool {
        self.kind == Kind::Azimuthal
    }
}

/// The region projected onto the page. Page units are millimetres, y down.
#[derive(Debug, Clone)]
pub struct Map {
    pub projection: Projection,
    pub region: Region,
    /// Millimetres per projected unit.
    scale: f64,
    /// Projected x of the left edge and y of the top edge.
    left: f64,
    top: f64,
    /// Page position of the map's top-left corner.
    pub origin: [f64; 2],
    pub width: f64,
    pub height: f64,
    /// The region's outline on the page, closed.
    pub outline: Vec<[f64; 2]>,
}

impl Map {
    /// Place the region so its projected bounds are `width` mm wide.
    pub fn new(projection: Projection, region: Region, width: f64) -> Self {
        let edge = edge_points(region);
        let projected: Vec<[f64; 2]> = edge
            .iter()
            .filter_map(|&[lon, lat]| projection.forward(lon, lat))
            .collect();
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &[x, y] in &projected {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        let scale = width / (x1 - x0);
        let mut map = Self {
            projection,
            region,
            scale,
            left: x0,
            top: y1,
            origin: [0.0, 0.0],
            width,
            height: (y1 - y0) * scale,
            outline: Vec::new(),
        };
        map.outline = projected.iter().map(|&[x, y]| map.to_page(x, y)).collect();
        map
    }

    /// Move the map's top-left corner to `origin` on the page.
    pub fn moved(mut self, origin: [f64; 2]) -> Self {
        let [dx, dy] = [origin[0] - self.origin[0], origin[1] - self.origin[1]];
        for point in &mut self.outline {
            point[0] += dx;
            point[1] += dy;
        }
        self.origin = origin;
        self
    }

    fn to_page(&self, x: f64, y: f64) -> [f64; 2] {
        [
            self.origin[0] + (x - self.left) * self.scale,
            self.origin[1] + (self.top - y) * self.scale,
        ]
    }

    /// Page position of a point, taking its longitude as given.
    pub fn page(&self, lon: f64, lat: f64) -> Option<[f64; 2]> {
        let [x, y] = self.projection.forward(lon, lat)?;
        Some(self.to_page(x, y))
    }

    /// Page position of a point inside the region, at whatever multiple of
    /// 360° of longitude puts it there. None outside the region.
    pub fn place(&self, lon: f64, lat: f64) -> Option<[f64; 2]> {
        let lon = self.into_region(lon, lat)?;
        self.page(lon, lat)
    }

    /// Longitude and latitude at a page position, with the longitude moved
    /// into the region. None outside the region.
    pub fn unpage(&self, px: f64, py: f64) -> Option<[f64; 2]> {
        let x = (px - self.origin[0]) / self.scale + self.left;
        let y = self.top - (py - self.origin[1]) / self.scale;
        let [lon, lat] = self.projection.inverse(x, y)?;
        Some([self.into_region(lon, lat)?, lat])
    }

    /// The longitude equal to `lon` modulo 360 inside the region.
    pub fn into_region(&self, lon: f64, lat: f64) -> Option<f64> {
        const SLACK: f64 = 1e-9;
        let region = self.region;
        if lat < region.south - SLACK || lat > region.north + SLACK {
            return None;
        }
        let lon = region.west + (lon - region.west + SLACK).rem_euclid(360.0) - SLACK;
        (lon <= region.east + SLACK).then_some(lon)
    }

    /// Millimetres on the page per degree of latitude at the region's middle,
    /// a measure of how fine the map is.
    pub fn mm_per_degree(&self) -> f64 {
        let region = self.region;
        let lon = (region.west + region.east) / 2.0;
        let lat = (region.south + region.north) / 2.0;
        match (self.page(lon, lat - 0.5), self.page(lon, lat + 0.5)) {
            (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]),
            _ => self.width / (region.east - region.west),
        }
    }
}

/// The region's boundary in longitude and latitude, counter-clockwise from
/// the south-west corner, dense enough to draw curved.
pub fn edge_points(region: Region) -> Vec<[f64; 2]> {
    let Region {
        west,
        east,
        south,
        north,
    } = region;
    let mut out = Vec::new();
    let corners = [
        [west, south],
        [east, south],
        [east, north],
        [west, north],
        [west, south],
    ];
    for pair in corners.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let span = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
        let steps = (span / 0.25).ceil().max(1.0) as usize;
        for step in 0..steps {
            let t = step as f64 / steps as f64;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out.push(corners[4]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACIFIC: Region = Region {
        west: 120.0,
        east: 300.0,
        south: -65.0,
        north: 61.0,
    };

    #[test]
    fn every_projection_inverts_its_forward() {
        let specs = [
            ProjectionSpec::Mercator,
            ProjectionSpec::PlateCarree,
            ProjectionSpec::Azimuthal {
                lon: 210.0,
                lat: -10.0,
            },
        ];
        for spec in specs {
            let projection = Projection::new(spec, PACIFIC);
            for lon in [125.0, 182.5, 210.0, 284.0, 299.0] {
                for lat in [-64.0, -12.0, 0.0, 33.3, 60.0] {
                    let [x, y] = projection.forward(lon, lat).unwrap();
                    let [lon2, lat2] = projection.inverse(x, y).unwrap();
                    let dlon = (lon2 - lon + 180.0).rem_euclid(360.0) - 180.0;
                    assert!(
                        dlon.abs() < 1e-9 && (lat2 - lat).abs() < 1e-9,
                        "{spec:?} {lon} {lat}"
                    );
                }
            }
        }
    }

    #[test]
    fn lambert_azimuthal_keeps_area() {
        // A 1° cell at the centre and one 60° away cover the same projected
        // area once the latitude's shrinking of the cell is taken out.
        let projection = Projection::new(ProjectionSpec::Azimuthal { lon: 0.0, lat: 0.0 }, PACIFIC);
        let area = |lon: f64, lat: f64| {
            let d = 1e-3;
            let a = projection.forward(lon, lat).unwrap();
            let b = projection.forward(lon + d, lat).unwrap();
            let c = projection.forward(lon, lat + d).unwrap();
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            cross.abs() / lat.to_radians().cos()
        };
        let ratio = area(60.0, 20.0) / area(0.0, 0.0);
        assert!((ratio - 1.0).abs() < 1e-5, "{ratio}");
    }

    #[test]
    fn a_page_point_maps_back_into_the_region() {
        let projection = Projection::new(ProjectionSpec::Mercator, PACIFIC);
        let map = Map::new(projection, PACIFIC, 160.0).moved([10.0, 5.0]);
        let page = map.place(-77.0, -12.0).unwrap();
        let [lon, lat] = map.unpage(page[0], page[1]).unwrap();
        assert!((lon - 283.0).abs() < 1e-9 && (lat + 12.0).abs() < 1e-9);
        assert!(map.place(20.0, 0.0).is_none());
        let corner = map.place(120.0, 61.0).unwrap();
        assert!((corner[0] - 10.0).abs() < 1e-9 && (corner[1] - 5.0).abs() < 1e-9);
    }
}
