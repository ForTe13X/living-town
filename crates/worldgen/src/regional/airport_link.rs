//! Ground service between county approach gateways and fitted airport terminals.
mod ends;
mod route;

use std::collections::BTreeMap;

use super::{
    COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION, RegionalWorld, airport::AirportTerminal,
};
use crate::{ChunkCoord, Point, Terrain, Tile};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AirportLinkSurface {
    Turnout,
    Walk,
    Boarding,
    Crossing,
    Shelter,
    Marker,
}

impl AirportLinkSurface {
    fn terrain(self) -> Terrain {
        match self {
            Self::Turnout | Self::Crossing => Terrain::Road,
            _ => Terrain::Pavement,
        }
    }

    const fn blocks(self) -> bool {
        matches!(self, Self::Shelter | Self::Marker)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportLinkShelter {
    /// Ground centre and outward-facing direction of the fitted waiting shelter.
    pub anchor: Point,
    pub facing: [i32; 2],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportLinkStop {
    pub boarding: Point,
    pub destination: Point,
    pub lane_index: usize,
    pub forward: [i32; 2],
    pub marker: Point,
    pub shelter: Option<AirportLinkShelter>,
    /// Cardinal walk from the door contact to the existing public destination.
    pub walk: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirportLinkGeometryPose {
    pub position: [f32; 2],
    pub forward: [f32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportLinkGatewayHandoff {
    /// Index into the existing shuttle circuit, on a straight county approach.
    pub lane_index: usize,
    pub point: Point,
    /// Exact center for joining another fitted route, in world millimetres.
    pub position_mm: [i32; 2],
    /// Unit vehicle direction multiplied by 1,000, in world X and Y.
    pub forward_mm: [i32; 2],
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportLinkGatewayHandoffs {
    /// Contacts in the vehicle's driving direction from the gateway berth.
    pub departure: Vec<AirportLinkGatewayHandoff>,
    /// Contacts leading to the gateway berth in the vehicle's driving direction.
    pub arrival: Vec<AirportLinkGatewayHandoff>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportLinkLine {
    pub id: Point,
    pub airport: Point,
    pub municipality: u32,
    /// Gateway followed by the airport curb.
    pub stops: [AirportLinkStop; 2],
    /// Stable metre addresses at approximately one-metre intervals.
    pub lane: Vec<Point>,
    positions_mm: Vec<[i32; 2]>,
    gateway_handoffs: AirportLinkGatewayHandoffs,
}

impl AirportLinkLine {
    pub fn gateway_handoffs(&self) -> &AirportLinkGatewayHandoffs {
        &self.gateway_handoffs
    }

    pub fn lane_position_mm(&self, index: usize) -> [i32; 2] {
        self.positions_mm[index % self.positions_mm.len()]
    }

    pub fn pose(&self, index: usize, fraction: f32) -> AirportLinkGeometryPose {
        let len = self.positions_mm.len();
        let index = index % len;
        let fraction = fraction.clamp(0., 1.);
        let a = self.positions_mm[index];
        let b = self.positions_mm[(index + 1) % len];
        let position = [0, 1].map(|axis| {
            ((f64::from(a[axis]) + f64::from(b[axis] - a[axis]) * f64::from(fraction)) / 1000.)
                as f32
        });
        let tangent = |index: usize| {
            let start = self.positions_mm[(index + len - 1) % len];
            let end = self.positions_mm[(index + 1) % len];
            let [x, y] = [0, 1].map(|axis| (end[axis] - start[axis]) as f32);
            let magnitude = x.hypot(y);
            [x / magnitude, y / magnitude]
        };
        let before = tangent(index);
        let after = tangent((index + 1) % len);
        let [x, y] = [0, 1].map(|axis| before[axis] + (after[axis] - before[axis]) * fraction);
        let magnitude = x.hypot(y);
        AirportLinkGeometryPose {
            position,
            forward: [x / magnitude, y / magnitude],
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct AirportLinkAtlas {
    lines: BTreeMap<Point, AirportLinkLine>,
    cells: BTreeMap<ChunkCoord, BTreeMap<Point, AirportLinkSurface>>,
    turnout_soil: BTreeMap<Point, Terrain>,
}

impl AirportLinkAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let candidates: Vec<_> = world
            .airports()
            .par_iter()
            .filter_map(|airport| ends::fit(world, airport))
            .collect();
        let mut fitted = Self::default();
        for (line, surfaces) in candidates {
            if surfaces
                .keys()
                .any(|&point| fitted.surface(point).is_some())
            {
                continue;
            }
            for (point, role) in surfaces {
                if world.version() >= COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION
                    && role == AirportLinkSurface::Turnout
                {
                    let terrain = world.tile(point).terrain;
                    if matches!(terrain, Terrain::Grass | Terrain::Sand) {
                        fitted.turnout_soil.insert(point, terrain);
                    }
                }
                fitted
                    .cells
                    .entry(point.chunk())
                    .or_default()
                    .insert(point, role);
            }
            fitted.lines.insert(line.id, line);
        }
        fitted
    }

    fn surface(&self, point: Point) -> Option<AirportLinkSurface> {
        self.cells.get(&point.chunk())?.get(&point).copied()
    }

    pub(super) fn tile(&self, point: Point, elevation: u16) -> Option<Tile> {
        Some(Tile {
            terrain: self.surface(point)?.terrain(),
            feature: None,
            elevation: elevation.min(255) as u8,
        })
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.surface(point).is_some_and(AirportLinkSurface::blocks)
    }
}

impl RegionalWorld {
    pub fn airport_links(&self) -> impl Iterator<Item = &AirportLinkLine> {
        self.airport_links.lines.values()
    }

    pub fn airport_link(&self, id: Point) -> Option<&AirportLinkLine> {
        self.airport_links.lines.get(&id)
    }

    pub fn airport_link_surface_at(&self, point: Point) -> Option<AirportLinkSurface> {
        self.airport_links.surface(point)
    }

    /// Ground finish behind the fitted turnout, before the airport link paved it.
    pub fn airport_link_soil_at(&self, point: Point) -> Option<Terrain> {
        self.airport_links.turnout_soil.get(&point).copied()
    }

    pub fn airport_link_blocks_at(&self, point: Point) -> bool {
        self.airport_links.blocks(point)
    }
}
