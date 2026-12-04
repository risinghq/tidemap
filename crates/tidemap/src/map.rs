//! Projections and the placement of the projected region on the page.

use crate::clip;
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

    /// Whether a hemisphere about the centre has a finite outline: only the
    /// azimuthal projection has one.
    pub fn is_azimuthal(&self) -> bool {
        self.kind == Kind::Azimuthal
    }
}

/// The projected radius of the horizon 90° from an azimuthal centre.
const HORIZON: f64 = std::f64::consts::SQRT_2;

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
    /// Whether the map is the hemisphere about an azimuthal centre, so the
    /// outline is the horizon circle.
    pub hemisphere: bool,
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
            hemisphere: false,
        };
        map.outline = projected.iter().map(|&[x, y]| map.to_page(x, y)).collect();
        map
    }

    /// The hemisphere about an azimuthal projection's centre, `width` mm
    /// across. Its region is the whole globe, split at the centre's
    /// antimeridian, and the horizon bounds what it shows.
    pub fn hemisphere(projection: Projection, width: f64) -> Self {
        let lon0 = projection.lon0;
        let scale = width / (2.0 * HORIZON);
        let mut map = Self {
            projection,
            region: Region {
                west: lon0 - 180.0,
                east: lon0 + 180.0,
                south: -90.0,
                north: 90.0,
            },
            scale,
            left: -HORIZON,
            top: HORIZON,
            origin: [0.0, 0.0],
            width,
            height: width,
            outline: Vec::new(),
            hemisphere: true,
        };
        const STEPS: usize = 720;
        map.outline = (0..=STEPS)
            .map(|k| {
                let t = std::f64::consts::TAU * k as f64 / STEPS as f64;
                map.to_page(HORIZON * t.cos(), HORIZON * t.sin())
            })
            .collect();
        map
    }

    /// Whether projected coordinates lie on the shown side of the horizon.
    fn visible(&self, x: f64, y: f64) -> bool {
        !self.hemisphere || x.hypot(y) <= HORIZON + 1e-12
    }

    /// Projected coordinates, with a point beyond the horizon moved in along
    /// its azimuth onto it. None only for the antipode.
    fn held(&self, [lon, lat]: [f64; 2]) -> Option<[f64; 2]> {
        let [x, y] = self.projection.forward(lon, lat)?;
        let rho = x.hypot(y);
        Some(if self.hemisphere && rho > HORIZON {
            [x * HORIZON / rho, y * HORIZON / rho]
        } else {
            [x, y]
        })
    }

    /// The page lines of a line in longitude and latitude, its longitudes
    /// taken as given, cut where it passes the horizon.
    pub fn lines(&self, line: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
        let seen = |[lon, lat]: [f64; 2]| {
            let [x, y] = self.projection.forward(lon, lat)?;
            self.visible(x, y).then(|| self.to_page(x, y))
        };
        let mut pieces = Vec::new();
        let mut open: Option<Vec<[f64; 2]>> = None;
        for (k, &point) in line.iter().enumerate() {
            match (seen(point), open.as_mut()) {
                (Some(at), Some(piece)) => piece.push(at),
                (Some(at), None) => {
                    let mut piece = Vec::new();
                    if k > 0 {
                        piece.extend(self.horizon_between(point, line[k - 1]));
                    }
                    piece.push(at);
                    open = Some(piece);
                }
                (None, Some(piece)) => {
                    piece.extend(self.horizon_between(line[k - 1], point));
                    pieces.extend(open.take());
                }
                (None, None) => {}
            }
        }
        pieces.extend(open);
        pieces.retain(|piece| piece.len() > 1);
        pieces
    }

    /// The page point where the straight step in longitude and latitude from
    /// the shown point `from` to the hidden point `to` meets the horizon.
    fn horizon_between(&self, from: [f64; 2], to: [f64; 2]) -> Option<[f64; 2]> {
        let shown = |[lon, lat]: [f64; 2]| {
            self.projection
                .forward(lon, lat)
                .is_some_and(|[x, y]| self.visible(x, y))
        };
        let (mut near, mut far) = (from, to);
        for _ in 0..48 {
            let middle = [(near[0] + far[0]) / 2.0, (near[1] + far[1]) / 2.0];
            if shown(middle) {
                near = middle;
            } else {
                far = middle;
            }
        }
        let [x, y] = self.projection.forward(near[0], near[1])?;
        Some(self.to_page(x, y))
    }

    /// Page outlines whose even-odd fill is the inside of a closed ring in
    /// longitude and latitude: the side its outline bounds on a
    /// longitude-latitude plane, as Natural Earth draws land.
    ///
    /// On a hemisphere the ring's hidden stretches run along the horizon at
    /// the azimuths they pass, which keeps its winding about every shown
    /// point. The projection turns inside out about the antipode, so a ring
    /// around it also gets the horizon, which swaps inside and outside.
    pub fn area(&self, ring: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
        if !self.hemisphere {
            return vec![
                ring.iter()
                    .filter_map(|&[lon, lat]| self.page(lon, lat))
                    .collect(),
            ];
        }
        let mut held: Vec<[f64; 2]> = Vec::with_capacity(ring.len());
        let mut last: Option<([f64; 2], [f64; 2])> = None;
        for &point in ring {
            let Some(at) = self.held(point) else {
                continue;
            };
            match last {
                Some((before, from)) => self.follow(before, from, point, at, 0, &mut held),
                None => held.push(at),
            }
            last = Some((point, at));
        }
        let mut outlines = vec![held.iter().map(|&[x, y]| self.to_page(x, y)).collect()];
        let antipode = [
            self.projection.lon0 + 180.0,
            -self.projection.sin_lat0.asin().to_degrees(),
        ];
        let around = [-360.0, 0.0, 360.0]
            .iter()
            .any(|turn| clip::contains(ring, [antipode[0] + turn, antipode[1]]));
        if around {
            outlines.push(self.outline.clone());
        }
        outlines
    }

    /// Push the held points from `from` to `to`, the held images of `a` and
    /// `b`, adding points between them until a stretch on the horizon turns
    /// by at most a degree, so its chord stays on the circle.
    fn follow(
        &self,
        a: [f64; 2],
        from: [f64; 2],
        b: [f64; 2],
        to: [f64; 2],
        depth: u32,
        out: &mut Vec<[f64; 2]>,
    ) {
        const MAX_TURN: f64 = 0.0175;
        let on_horizon = |[x, y]: [f64; 2]| x.hypot(y) >= HORIZON - 1e-9;
        let turn = (from[0] * to[1] - from[1] * to[0])
            .atan2(from[0] * to[0] + from[1] * to[1])
            .abs();
        if depth < 48 && (on_horizon(from) || on_horizon(to)) && turn > MAX_TURN {
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if let Some(at) = self.held(middle) {
                self.follow(a, from, middle, at, depth + 1, out);
                self.follow(middle, at, b, to, depth + 1, out);
                return;
            }
        }
        out.push(to);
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
    /// 360° of longitude puts it there. None outside the region or beyond the
    /// horizon.
    pub fn place(&self, lon: f64, lat: f64) -> Option<[f64; 2]> {
        let lon = self.into_region(lon, lat)?;
        let [x, y] = self.projection.forward(lon, lat)?;
        self.visible(x, y).then(|| self.to_page(x, y))
    }

    /// Longitude and latitude at a page position, with the longitude moved
    /// into the region. None outside the region or beyond the horizon.
    pub fn unpage(&self, px: f64, py: f64) -> Option<[f64; 2]> {
        let x = (px - self.origin[0]) / self.scale + self.left;
        let y = self.top - (py - self.origin[1]) / self.scale;
        if !self.visible(x, y) {
            return None;
        }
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

    /// A hemisphere about 0° 0°, 100 mm across, centred on the page at 50 50.
    fn hemisphere() -> Map {
        let projection = Projection::new(ProjectionSpec::Azimuthal { lon: 0.0, lat: 0.0 }, PACIFIC);
        Map::hemisphere(projection, 100.0)
    }

    fn from_centre([x, y]: [f64; 2]) -> f64 {
        (x - 50.0).hypot(y - 50.0)
    }

    #[test]
    fn a_line_stops_at_the_horizon() {
        let equator: Vec<[f64; 2]> = (-60..=120).map(|lon| [f64::from(lon), 0.0]).collect();
        let pieces = hemisphere().lines(&equator);
        assert_eq!(pieces.len(), 1);
        let end = *pieces[0].last().unwrap();
        assert!((from_centre(end) - 50.0).abs() < 1e-6, "{end:?}");
    }

    #[test]
    fn a_ring_around_the_antipode_also_gets_the_horizon() {
        let map = hemisphere();
        let square = |lon: f64| -> Vec<[f64; 2]> {
            let corners = [
                [lon - 10.0, -10.0],
                [lon + 10.0, -10.0],
                [lon + 10.0, 10.0],
                [lon - 10.0, 10.0],
                [lon - 10.0, -10.0],
            ];
            clip::densify(&corners, 0.5)
        };
        let near = map.area(&square(0.0));
        assert_eq!(near.len(), 1);
        assert!(near[0].iter().all(|&p| from_centre(p) < 50.0));
        // Hidden behind the globe: its outline runs once round the horizon,
        // and the horizon added for the antipode cancels it.
        let far = map.area(&square(180.0));
        assert_eq!(far.len(), 2);
        assert!(far[0].iter().all(|&p| (from_centre(p) - 50.0).abs() < 1e-6));
        let turned: f64 = far[0]
            .windows(2)
            .map(|pair| {
                let [a, b] = [pair[0], pair[1]];
                let [ax, ay, bx, by] = [a[0] - 50.0, a[1] - 50.0, b[0] - 50.0, b[1] - 50.0];
                (ax * by - ay * bx).atan2(ax * bx + ay * by)
            })
            .sum();
        assert!(
            (turned.abs() - std::f64::consts::TAU).abs() < 1e-6,
            "{turned}"
        );
    }
}
