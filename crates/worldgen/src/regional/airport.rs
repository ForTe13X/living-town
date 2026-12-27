//! Road-fed public terminals and airfields with separate landside and apron circulation.
mod interior;
mod site;

use std::collections::BTreeSet;

use super::RegionalWorld;
use crate::{BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile, storeys::FloorCellKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AirportTier {
    Municipal,
    Regional,
}

impl AirportTier {
    pub const fn half_width(self) -> i32 {
        match self {
            Self::Municipal => 18,
            Self::Regional => 26,
        }
    }

    pub const fn half_width_for(self, real_scale_buildings: bool) -> i32 {
        if real_scale_buildings {
            match self {
                // Municipal 61 m frontage (E175); Regional 105 m frontage spanning dual 737-800s (83.8 m).
                Self::Municipal => 30,
                Self::Regional => 52,
            }
        } else {
            self.half_width()
        }
    }

    pub const fn depth(self) -> i32 {
        match self {
            Self::Municipal => 24,
            Self::Regional => 30,
        }
    }

    pub const fn depth_for(self, real_scale_buildings: bool) -> i32 {
        if real_scale_buildings {
            match self {
                Self::Municipal => 30,
                Self::Regional => 40,
            }
        } else {
            self.depth()
        }
    }

    pub const fn runway_for(self, real_scale_transit: bool) -> (i32, i32) {
        if real_scale_transit {
            match self {
                // Sized for Embraer E175 STD regional jets (Municipal) and Boeing 737-800 / A320neo (Regional).
                Self::Municipal => (1600, 30),
                Self::Regional => (2200, 45),
            }
        } else {
            self.runway()
        }
    }

    pub const fn runway(self) -> (i32, i32) {
        match self {
            Self::Municipal => (1080, 24),
            Self::Regional => (1500, 30),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportContact {
    pub point: Point,
    pub stand: Point,
    pub facing: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AirportFixtureKind {
    CheckIn,
    Claim,
    Bench,
    Gate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportFixture {
    pub point: Point,
    pub facing: u8,
    pub kind: AirportFixtureKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportBounds {
    pub min: Point,
    pub max: Point,
}

impl AirportBounds {
    fn between(a: Point, b: Point) -> Self {
        Self {
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn contains(self, p: Point) -> bool {
        (self.min.x..=self.max.x).contains(&p.x) && (self.min.y..=self.max.y).contains(&p.y)
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    fn in_chunk(self, coord: ChunkCoord) -> bool {
        let origin = coord.origin();
        self.intersects(Self::between(origin, super::end_of_chunk(origin)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportRunway {
    pub bounds: AirportBounds,
    pub start: Point,
    pub end: Point,
    pub width_metres: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AirportSurface {
    Drive,
    Curb,
    Walk,
    Apron,
    Taxiway,
    Runway,
    Terminal(FloorCellKind),
}

impl AirportSurface {
    fn tile(self, elevation_m: u16) -> Tile {
        let (terrain, feature) = match self {
            Self::Drive => (Terrain::Road, None),
            Self::Curb | Self::Walk | Self::Apron | Self::Taxiway | Self::Runway => {
                (Terrain::Pavement, None)
            }
            Self::Terminal(FloorCellKind::Door) => (Terrain::Floor, Some(Feature::Door)),
            Self::Terminal(FloorCellKind::Wall) => (Terrain::Floor, Some(Feature::Wall)),
            Self::Terminal(_) => (Terrain::Floor, None),
        };
        Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportTerminal {
    pub id: Point,
    pub terminal: BuildingPlan,
    pub tier: AirportTier,
    pub municipality: u32,
    pub inward: [i32; 2],
    pub road_join: Point,
    /// The complete walk between the retained road shoulder and public entrance.
    pub public_walk: Vec<Point>,
    pub check_in: AirportContact,
    pub gate: AirportContact,
    pub claim: AirportContact,
    pub arrival: Point,
    pub doors: Vec<Point>,
    pub fixtures: Vec<AirportFixture>,
    pub apron: AirportBounds,
    /// Ground contacts of marked stands, clear of the terminal frontage.
    pub stands: Vec<Point>,
    pub runway: AirportRunway,
    bounds: AirportBounds,
    terminal_bounds: AirportBounds,
    drives: Vec<AirportBounds>,
    curb: AirportBounds,
    forecourt: AirportBounds,
    walks: Vec<AirportBounds>,
    taxiway: AirportBounds,
    blocked: BTreeSet<Point>,
}

impl AirportTerminal {
    /// Actual generated half-width in metres (`18/26` on `<= v216`, `30/52` on `v217+`).
    pub fn half_width(&self) -> i32 {
        let a = self.local(self.terminal_bounds.min);
        let b = self.local(self.terminal_bounds.max);
        a.x.abs().max(b.x.abs())
    }

    /// Actual generated depth in metres (`24/30` on `<= v216`, `30/40` on `v217+`).
    pub fn depth(&self) -> i32 {
        let a = self.local(self.terminal_bounds.min);
        let b = self.local(self.terminal_bounds.max);
        a.y.max(b.y)
    }

    pub fn terminal_bounds(&self) -> AirportBounds {
        self.terminal_bounds
    }

    pub fn apron_bounds(&self) -> AirportBounds {
        self.apron
    }

    pub fn taxiway_bounds(&self) -> AirportBounds {
        self.taxiway
    }

    pub fn local(&self, point: Point) -> Point {
        Frame {
            origin: self.id,
            inward: self.inward,
        }
        .local(point)
    }

    pub fn at(&self, x: i32, z: i32) -> Point {
        Frame {
            origin: self.id,
            inward: self.inward,
        }
        .at(x, z)
    }

    pub fn surface(&self, point: Point) -> Option<AirportSurface> {
        use AirportSurface::*;
        if !self.bounds.contains(point) {
            return None;
        }
        if self.terminal_bounds.contains(point) {
            let floor = self.terminal.resolved_storeys.as_ref()?.floor(0)?;
            return floor.cell(point).map(Terminal);
        }
        if self.runway.bounds.contains(point) {
            Some(Runway)
        } else if self.apron.contains(point) {
            Some(Apron)
        } else if self.taxiway.contains(point) {
            Some(Taxiway)
        } else if self.forecourt.contains(point)
            || self.walks.iter().any(|bounds| bounds.contains(point))
        {
            Some(Walk)
        } else if self.curb.contains(point) {
            Some(Curb)
        } else if self.drives.iter().any(|bounds| bounds.contains(point)) {
            Some(Drive)
        } else {
            None
        }
    }

    fn blocks(&self, point: Point, role: AirportSurface) -> bool {
        self.blocked.contains(&point)
            || matches!(
                role,
                AirportSurface::Apron | AirportSurface::Runway | AirportSurface::Taxiway
            )
    }
}

#[derive(Clone, Copy)]
struct Frame {
    origin: Point,
    inward: [i32; 2],
}

impl Frame {
    fn at(self, x: i32, z: i32) -> Point {
        let [a, b] = self.inward;
        Point::new(self.origin.x + b * x + a * z, self.origin.y - a * x + b * z)
    }

    fn local(self, point: Point) -> Point {
        let x = point.x - self.origin.x;
        let z = point.y - self.origin.y;
        let [a, b] = self.inward;
        Point::new(x * b - z * a, x * a + z * b)
    }

    fn facing(self, [x, z]: [i32; 2]) -> u8 {
        let at = self.at(x, z);
        crate::geom::facing_between(self.origin, at).unwrap_or(0)
    }

    fn bounds(self, x: (i32, i32), z: (i32, i32)) -> AirportBounds {
        AirportBounds::between(self.at(x.0, z.0), self.at(x.1, z.1))
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct AirportAtlas {
    sites: Vec<AirportTerminal>,
}

impl AirportAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        Self {
            sites: site::fit(world),
        }
    }

    pub(super) fn tile(&self, point: Point, elevation: u16) -> Option<Tile> {
        self.at(point).map(|(_, surface)| surface.tile(elevation))
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.at(point)
            .is_some_and(|(site, surface)| site.blocks(point, surface))
    }

    fn at(&self, point: Point) -> Option<(&AirportTerminal, AirportSurface)> {
        self.sites
            .iter()
            .find_map(|site| Some((site, site.surface(point)?)))
    }

    pub(super) fn append_buildings(&self, coord: ChunkCoord, output: &mut Vec<BuildingPlan>) {
        output.extend(
            self.sites
                .iter()
                .filter(|site| site.terminal_bounds.in_chunk(coord))
                .map(|site| site.terminal.clone()),
        );
    }
}

impl RegionalWorld {
    pub fn airports(&self) -> &[AirportTerminal] {
        &self.airports.sites
    }

    pub fn airport(&self, id: Point) -> Option<&AirportTerminal> {
        self.airports().iter().find(|site| site.id == id)
    }

    pub fn airport_at(&self, point: Point) -> Option<(&AirportTerminal, AirportSurface)> {
        self.airports.at(point)
    }

    pub fn airports_in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &AirportTerminal> {
        self.airports()
            .iter()
            .filter(move |site| site.bounds.in_chunk(coord))
    }
}
