//! Chunk-owned frontages and planted grounds for connected small streets.

use bevy::prelude::*;
use std::{collections::HashSet, f32::consts::TAU};
use worldgen::design::DesignSchool;
use worldgen::regional::{
    NeighborhoodForecourt, NeighborhoodPark, PARK_PAUSE_COURT_REGION_GENERATOR_VERSION,
    PARK_PLANTING_FIT_REGION_GENERATOR_VERSION, ParkKind, ParkPlant, ParkPlantKind,
    RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION,
    RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION, RegionalWorld, ResidentialWalkCell,
    ResidentialWalkFinish, SOIL_MATERIAL_REGION_GENERATOR_VERSION,
    STITCHED_EDGE_REGION_GENERATOR_VERSION, SURFACE_EDGE_REGION_GENERATOR_VERSION, SettlementTract,
    TractCompound, TractParcel, TractParcelKind, TractTile, UrbanCrossingTile, UrbanDistrict,
};

use super::{
    Batch, CHUNK_SIZE, ChunkCoord, ChunkGeometry, FLOOR, FRAC_PI_2, FacadeFace, ImportedFixture,
    Kit, Lod, PAVEMENT_HEIGHT, Point, RegionalFacade, Role, RoomKind, SIDES, Sandbox, Style,
    Surface, Tint, color, ground, mix_color, unit, visual_sample,
};

#[path = "tract/crossing.rs"]
mod crossing;
#[path = "tract/curbs.rs"]
mod curbs;
#[path = "tract/forecourt.rs"]
mod forecourt;
#[path = "tract/park_court.rs"]
mod park_court;

const SIDE: usize = CHUNK_SIZE as usize;

pub(crate) fn parcel(world: &Sandbox, id: Point) -> Option<&TractParcel> {
    world
        .urban_district_at(id)
        .map(|site| site.parcels.as_slice())
        .or_else(|| {
            world
                .settlement_tract_at(id)
                .map(|site| site.parcels.as_slice())
        })?
        .iter()
        .find(|parcel| parcel.id == id && parcel.kind != TractParcelKind::Commons)
}

enum Site<'a> {
    Tract(&'a SettlementTract),
    Urban(&'a UrbanDistrict, HashSet<Point>),
}

impl Site<'_> {
    fn bounds(&self) -> (Point, Point) {
        match self {
            Self::Tract(site) => (site.min, site.max),
            Self::Urban(site, _) => (site.min, site.max),
        }
    }

    fn tile(&self, point: Point) -> Option<TractTile> {
        match self {
            Self::Tract(site) => site.tile(point),
            Self::Urban(site, _) => site.tile(point),
        }
    }

    fn crossing(&self, point: Point) -> Option<UrbanCrossingTile> {
        match self {
            Self::Tract(_) => None,
            Self::Urban(site, _) => site.crossing_at(point),
        }
    }

    fn civic_crossing_road(&self, point: Point) -> bool {
        matches!(self, Self::Urban(site, _) if site.civic_crossing().is_some_and(|fit| {
            fit.crossing.road_cells().any(|cell| cell == point)
        }))
    }

    fn trade_paving(&self, point: Point) -> Option<&TractCompound> {
        let Self::Tract(site) = self else { return None };
        site.compounds().iter().find(|c| {
            c.covered_landing.binary_search(&point).is_ok()
                || c.service_lane.binary_search(&point).is_ok()
                || c.receiving_apron.binary_search(&point).is_ok()
        })
    }

    fn park(&self, point: Point) -> Option<&NeighborhoodPark> {
        match self {
            Self::Tract(site) => site.park.as_ref(),
            Self::Urban(site, _) => site.park_at(point).or(site.park.as_ref()),
        }
    }

    fn is_pocket_green(&self, park: &NeighborhoodPark) -> bool {
        matches!(self, Self::Urban(site, _) if site.pocket_green().is_some_and(|green| std::ptr::eq(green, park)))
    }

    fn home_walk(&self, point: Point, include_urban: bool) -> Option<&TractParcel> {
        let parcels = match self {
            Self::Tract(site) => &site.parcels,
            Self::Urban(site, _) if include_urban => &site.parcels,
            Self::Urban(..) => return None,
        };
        parcels
            .iter()
            .find(|parcel| parcel.residential_walk_contains(point))
    }

    fn paint(&self, point: Point) -> Option<Vec2> {
        match self {
            Self::Tract(site) => {
                let (across, depth) = local(point, site.access, site.forward);
                (across == 0 && depth > 7 && depth.rem_euclid(8) <= 2).then_some(
                    if site.forward[0] == 0 {
                        Vec2::new(0.085, 1.0)
                    } else {
                        Vec2::new(1.0, 0.085)
                    },
                )
            }
            Self::Urban(_, axis) => {
                if !axis.contains(&point) {
                    return None;
                }
                let x = [-2, -1, 1, 2]
                    .into_iter()
                    .all(|dx| axis.contains(&Point::new(point.x + dx, point.y)));
                let z = [-2, -1, 1, 2]
                    .into_iter()
                    .all(|dz| axis.contains(&Point::new(point.x, point.y + dz)));
                if x == z {
                    return None;
                }
                let (offset, size) = if x {
                    (point.x, Vec2::new(1.0, 0.083))
                } else {
                    (point.y, Vec2::new(0.083, 1.0))
                };
                (offset.rem_euclid(9) <= 2).then_some(size)
            }
        }
    }

    fn lamp_side(&self, point: Point) -> Option<Vec3> {
        match self {
            Self::Tract(site) => {
                let [dx, dz] = site.forward;
                let (across, depth) = local(point, site.access, site.forward);
                let along_curb = across.abs() == 4 && depth.rem_euclid(19) == 11;
                (along_curb
                    && site.tile(Point::new(
                        point.x + dz * across.signum(),
                        point.y - dx * across.signum(),
                    )) == Some(TractTile::Sidewalk))
                .then_some(Vec3::new(dz as f32, 0.0, -dx as f32) * (-across.signum() as f32))
            }
            Self::Urban(_, _) => SIDES.into_iter().find_map(|(dx, dz)| {
                let along = if dx == 0 { point.x } else { point.y };
                (along.rem_euclid(21) == 11
                    && self.tile(Point::new(point.x + dx, point.y + dz)) == Some(TractTile::Street)
                    && self.tile(Point::new(point.x - dx, point.y - dz))
                        == Some(TractTile::Sidewalk))
                .then_some(Vec3::new(dx as f32, 0.0, dz as f32))
            }),
        }
    }
}

pub(super) struct ChunkTract<'a> {
    origin: Point,
    sites: Vec<Site<'a>>,
    tiles: Vec<Option<(usize, TractTile)>>,
    forecourts: Vec<(&'a NeighborhoodForecourt, DesignSchool)>,
    skin: Grounds,
    fitted_parks: bool,
    fitted_home_walks: bool,
    finished_home_walks: bool,
    fitted_soils: bool,
    fitted_turf: bool,
    fitted_courts: bool,
    rounded_curbs: bool,
    joined_walk_edges: bool,
}

impl<'a> ChunkTract<'a> {
    pub(super) fn new(
        coord: ChunkCoord,
        tracts: Vec<&'a SettlementTract>,
        urban: Vec<&'a UrbanDistrict>,
        forecourts: Vec<(&'a NeighborhoodForecourt, DesignSchool)>,
        kit: &Kit,
        version: u32,
    ) -> Self {
        let sites: Vec<_> = tracts
            .into_iter()
            .map(Site::Tract)
            .chain(
                urban
                    .into_iter()
                    .map(|site| Site::Urban(site, site.street_centerline().into_iter().collect())),
            )
            .collect();
        let origin = coord.origin();
        let mut tiles = if sites.is_empty() {
            Vec::new()
        } else {
            vec![None; SIDE * SIDE]
        };
        for (index, site) in sites.iter().enumerate() {
            let (min, max) = site.bounds();
            for y in min.y.max(origin.y)..max.y.min(origin.y + CHUNK_SIZE) {
                for x in min.x.max(origin.x)..max.x.min(origin.x + CHUNK_SIZE) {
                    let point = Point::new(x, y);
                    if let Some(
                        tile @ (TractTile::Street
                        | TractTile::Sidewalk
                        | TractTile::Path
                        | TractTile::Lawn
                        | TractTile::Planting
                        | TractTile::ParkBench { .. }
                        | TractTile::PavilionPost),
                    ) = site.tile(point)
                    {
                        tiles[(y - origin.y) as usize * SIDE + (x - origin.x) as usize] =
                            Some((index, tile));
                    }
                }
            }
        }
        Self {
            origin,
            sites,
            tiles,
            forecourts,
            skin: Grounds::new(kit),
            fitted_parks: version >= PARK_PLANTING_FIT_REGION_GENERATOR_VERSION,
            fitted_home_walks: version >= RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION,
            finished_home_walks: version >= RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION,
            fitted_soils: version >= SOIL_MATERIAL_REGION_GENERATOR_VERSION,
            fitted_turf: super::substrate::uses_fitted_turf(version),
            fitted_courts: version >= PARK_PAUSE_COURT_REGION_GENERATOR_VERSION,
            rounded_curbs: version >= SURFACE_EDGE_REGION_GENERATOR_VERSION,
            joined_walk_edges: version >= STITCHED_EDGE_REGION_GENERATOR_VERSION,
        }
    }

    fn forecourt_at(&self, point: Point) -> Option<(&NeighborhoodForecourt, DesignSchool)> {
        self.forecourts.iter().copied().find(|(court, _)| {
            (court.min.x..court.max.x).contains(&point.x)
                && (court.min.y..court.max.y).contains(&point.y)
        })
    }

    pub(super) fn home_walk_cell(
        &self,
        region: &RegionalWorld,
        point: Point,
    ) -> Option<ResidentialWalkCell> {
        if !self.finished_home_walks || self.tiles.is_empty() {
            return None;
        }
        let x = (point.x - self.origin.x) as usize;
        let z = (point.y - self.origin.y) as usize;
        let (index, TractTile::Path) = self.tiles[z * SIDE + x]? else {
            return None;
        };
        let site = &self.sites[index];
        if site
            .park(point)
            .is_some_and(|park| park.tile(point).is_some())
            || site.trade_paving(point).is_some()
            || self.forecourt_at(point).is_some()
        {
            return None;
        }
        let parcel = site.home_walk(point, true)?;
        if local(point, parcel.approach, parcel.forward).0 != 0 {
            return None;
        }
        let [dx, dz] = parcel.forward;
        let previous = Point::new(point.x + dx, point.y + dz);
        let next = Point::new(point.x - dx, point.y - dz);
        if !(previous == parcel.id || parcel.residential_walk_contains(previous))
            || !(parcel.residential_walk_contains(next)
                || site.tile(next) == Some(TractTile::Sidewalk))
        {
            return None;
        }
        Some(ResidentialWalkCell {
            door: parcel.id,
            previous,
            next,
            finish: ResidentialWalkFinish::for_school(region.design_school_at(parcel.id)),
        })
    }

    pub(super) fn civic_markers(&self, geom: &mut ChunkGeometry, world: &Sandbox) {
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return;
        };
        for site in &self.sites {
            let Site::Urban(district, _) = site else {
                continue;
            };
            let Some(fit) = district.civic_crossing() else {
                continue;
            };
            let path = match region.design_school_at(fit.postal_branch) {
                DesignSchool::ArtDeco => "kits/models/civic189-crossing-deco.glb",
                _ => "kits/models/civic189-crossing-prairie.glb",
            };
            for marker in fit.markers.iter().flatten() {
                if marker.point.chunk().origin() != self.origin {
                    continue;
                }
                let at = ground(marker.point) - ground(self.origin);
                let [dx, dz] = marker.facing;
                geom.outdoor_imports.push(ImportedFixture {
                    path,
                    pose: Transform::from_translation(at)
                        .with_rotation(cardinal_rotation([-dx, -dz])),
                });
            }
        }
    }

    pub(super) fn draw_walk_join(&self, geom: &mut ChunkGeometry, point: Point) {
        if !self.joined_walk_edges {
            return;
        }
        let x = (point.x - self.origin.x) as usize;
        let z = (point.y - self.origin.y) as usize;
        // Called for cells already drawn by this tract.
        let Some((index, TractTile::Lawn)) = self.tiles[z * SIDE + x] else {
            return;
        };
        let joins = self.walk_join_corners(&self.sites[index], point);
        if !joins.contains(&true) {
            return;
        }
        let batch = if geom.habitat_trees {
            geom.ground_surfaces.with(Surface::Concrete)
        } else {
            &mut geom.ground
        };
        let base = Vec3::new(x as f32, 0., z as f32);
        curbs::join_inner(batch, base, self.skin.path, self.skin.curb, joins);
    }

    fn walk_join_corners(&self, site: &Site<'_>, lawn: Point) -> [bool; 4] {
        let in_park = |p| site.park(p).is_some_and(|park| park.tile(p).is_some());
        if site.tile(lawn) != Some(TractTile::Lawn) || in_park(lawn) {
            return [false; 4];
        }
        curbs::inside_corners(lawn, |p| {
            let role = site.tile(p)?;
            if !matches!(role, TractTile::Sidewalk | TractTile::Path)
                || site.crossing(p).is_some()
                || in_park(p)
                || (role == TractTile::Path
                    && (site.home_walk(p, self.finished_home_walks).is_some()
                        || self.forecourt_at(p).is_some()))
                || site.trade_paving(p).is_some()
            {
                return None;
            }
            Some(role)
        })
    }

    pub(super) fn draw(
        &self,
        terrain: &mut Batch,
        decor: &mut Batch,
        lamp_bulbs: &mut Batch,
        lamp_anchors: &mut Vec<Vec3>,
        outdoor: &mut Vec<ImportedFixture>,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        if self.tiles.is_empty() {
            return false;
        }
        let x = (point.x - self.origin.x) as usize;
        let z = (point.y - self.origin.y) as usize;
        let Some((index, tile)) = self.tiles[z * SIDE + x] else {
            return false;
        };
        let site = &self.sites[index];
        let site_park = site.park(point);
        let park = site_park.filter(|park| park.tile(point).is_some());
        let court_park =
            site_park.filter(|park| self.fitted_courts && park.pause_court().is_some());
        let fitted_park = park.filter(|_| self.fitted_parks);
        let pocket_path = park.is_some_and(|park| site.is_pocket_green(park))
            && matches!(tile, TractTile::Path | TractTile::ParkBench { .. });
        let base = Vec3::new(x as f32, 0.0, z as f32);
        let sample = visual_sample(seed, point);
        let paved = matches!(
            tile,
            TractTile::Sidewalk
                | TractTile::Path
                | TractTile::ParkBench { .. }
                | TractTile::PavilionPost
        );
        let at = base + Vec3::Y * if paved { PAVEMENT_HEIGHT } else { 0.0 };
        let skin = &self.skin;
        let crossing = site.crossing(point);
        if let Some(UrbanCrossingTile::Ramp { toward_road }) = crossing
            && tile == TractTile::Sidewalk
        {
            let [dx, dz] = toward_road;
            let side_grade = [-1, 1].map(|side| {
                let next = Point::new(point.x + side * dz, point.y - side * dx);
                (site.crossing(next) != crossing).then(|| match site.tile(next) {
                    Some(TractTile::Sidewalk | TractTile::Path) => PAVEMENT_HEIGHT,
                    _ => 0.0,
                })
            });
            crossing::ramp(terrain, decor, base, toward_road, side_grade, skin, lod);
            return true;
        }
        let tint = match tile {
            TractTile::Street => skin.road,
            TractTile::Sidewalk => skin.walk,
            TractTile::Path | TractTile::ParkBench { .. } | TractTile::PavilionPost => skin.path,
            TractTile::Lawn => skin.lawn,
            TractTile::Planting => skin.bed,
            _ => return false,
        };
        let trade = paved.then(|| site.trade_paving(point)).flatten();
        let home_walk = (self.fitted_home_walks && park.is_none() && tile == TractTile::Path)
            .then(|| site.home_walk(point, self.finished_home_walks))
            .flatten();
        let front = (tile == TractTile::Path)
            .then(|| self.forecourt_at(point))
            .flatten();
        let special_paver = if let Some((court, school)) = front {
            forecourt::paving(terrain, court, point, at, school, sample, lod);
            true
        } else {
            court_park
                .is_some_and(|park| park_court::paving(terrain, park, point, tile, at, sample, lod))
        };
        let covered_curb = if paved && self.joined_walk_edges {
            std::array::from_fn(|side| {
                let (x, z) = SIDES[side];
                let lawn = Point::new(point.x + x, point.y + z);
                curbs::covered_ends(side, self.walk_join_corners(site, lawn))
            })
        } else {
            [[0.; 2]; 4]
        };
        let rounded = self.rounded_curbs
            && matches!(tile, TractTile::Sidewalk | TractTile::Path)
            && crossing.is_none()
            && site.lamp_side(point).is_none()
            && trade.is_none()
            && home_walk.is_none()
            && !pocket_path
            && !special_paver
            && curbs::draw(
                terrain,
                site,
                point,
                at,
                skin,
                tone(tint, 0.975 + 0.05 * unit(sample)),
                covered_curb,
            );
        if special_paver || rounded {
            // Physical paving and joints already cover this signed tile.
        } else if pocket_path {
            pocket_pavers(terrain, at, sample, |dx, dz| {
                site.tile(Point::new(point.x + dx, point.y + dz))
            });
        } else if let Some(compound) = trade {
            let material = if compound.covered_landing.binary_search(&point).is_ok() {
                [0.64, 0.57, 0.48]
            } else {
                [0.58, 0.57, 0.53]
            };
            terrain.surface_top(
                at,
                Vec2::ONE,
                color(material, 0.975 + 0.05 * unit(sample)),
                Surface::Concrete,
            );
        } else if let Some(parcel) = home_walk {
            let (lateral, _) = local(point, parcel.approach, parcel.forward);
            let (surface, tint) = if lateral == 0 || point == parcel.approach {
                (Surface::Concrete, [0.72, 0.70, 0.64])
            } else {
                (Surface::Gravel, [0.61, 0.55, 0.43])
            };
            terrain.surface_top(
                at,
                Vec2::ONE,
                color(tint, 0.98 + 0.04 * unit(sample)),
                surface,
            );
            if lod != Lod::Far && lateral == 0 {
                let rotation = cardinal_rotation(parcel.forward);
                decor.surface_oriented_box(
                    at + rotation * Vec3::new(0.0, 0.003, 0.49),
                    Vec3::new(0.98, 0.006, 0.015),
                    rotation,
                    color([0.47, 0.45, 0.40], 1.0),
                    Surface::Concrete,
                );
            }
        } else if tile == TractTile::Lawn && self.fitted_turf {
            terrain.cut_turf(at, 1.0);
        } else if let Some(park) = fitted_park
            && matches!(tile, TractTile::Planting | TractTile::Lawn)
        {
            if tile == TractTile::Lawn {
                terrain.surface_top(at, Vec2::ONE, tone(tint, 1.27), Surface::Grass);
            } else {
                // Continuous grass underneath a soft organic rounded mulch disc avoids stark
                // 1x1 m rotated square brown dirt rectangles stamped beneath park benches/shrubs.
                terrain.surface_top(at, Vec2::ONE, tone(tint, 1.24), Surface::Grass);
                if self.fitted_soils {
                    let inner_rgb = match park.kind {
                        ParkKind::FormalGarden | ParkKind::NeighborhoodSquare => [0.27, 0.21, 0.15],
                        ParkKind::VillageGreen => [0.29, 0.23, 0.16],
                    };
                    let center = at + Vec3::Y * 0.005;
                    let base_idx = decor.positions.len() as u32;
                    decor.positions.push(center.to_array());
                    decor.normals.push(Vec3::Y.to_array());
                    decor.colors.push(color(inner_rgb, 0.92));
                    const SIDES: u32 = 12;
                    let phase = std::f32::consts::TAU * unit(sample);
                    for i in 0..SIDES {
                        let ang = phase + std::f32::consts::TAU * i as f32 / SIDES as f32;
                        let grain = unit(sample.rotate_left(i * 5));
                        let r = 0.34 + 0.12 * grain;
                        decor.positions.push(
                            (center + Vec3::new(ang.cos() * r, 0.0, ang.sin() * r)).to_array(),
                        );
                        decor.normals.push(Vec3::Y.to_array());
                        decor.colors.push(mix_color(
                            inner_rgb,
                            [0.30, 0.34, 0.22],
                            0.45 + 0.15 * grain,
                        ));
                        decor.indices.extend([
                            base_idx,
                            base_idx + 1 + (i + 1) % SIDES,
                            base_idx + 1 + i,
                        ]);
                    }
                }
            }
        } else {
            terrain.horizontal(at, Vec2::ONE, tone(tint, 0.975 + 0.05 * unit(sample)));
        }
        if tile == TractTile::Street {
            if let Some(UrbanCrossingTile::Road { heading }) = crossing {
                let [dx, dz] = heading;
                let ends = [-1, 1].map(|side| {
                    let next = Point::new(point.x + side * dx, point.y + side * dz);
                    matches!(site.crossing(next), Some(UrbanCrossingTile::Ramp { .. }))
                });
                if site.civic_crossing_road(point) {
                    crossing::civic_bars(decor, at, heading, ends);
                } else {
                    crossing::stripes(decor, at, point, heading, ends, seed);
                }
            } else if let Some(size) = site.paint(point) {
                decor.horizontal(at + Vec3::Y * 0.007, size, skin.paint);
            }
        }
        if paved && !rounded {
            for (side, (nx, nz)) in SIDES.into_iter().enumerate() {
                let next = site.tile(Point::new(point.x + nx, point.y + nz));
                if !matches!(
                    next,
                    Some(
                        TractTile::Sidewalk
                            | TractTile::ParkBench { .. }
                            | TractTile::PavilionPost
                            | TractTile::Path
                            | TractTile::Door
                            | TractTile::Room(_)
                    )
                ) {
                    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                    let edge = |u, v| at + rotation * Vec3::new(u, v, -0.5);
                    let [low, high] = covered_curb[side];
                    let start = 0.5 - high;
                    let end = -0.5 + low;
                    terrain.face(
                        [
                            edge(start, 0.0),
                            edge(start, -PAVEMENT_HEIGHT),
                            edge(end, -PAVEMENT_HEIGHT),
                            edge(end, 0.0),
                        ],
                        skin.curb,
                    );
                }
            }
            if lod != Lod::Far
                && trade.is_none()
                && home_walk.is_none()
                && !pocket_path
                && !special_paver
                && covered_curb == [[0.; 2]; 4]
            {
                terrain.horizontal(at + Vec3::Y * 0.004, Vec2::splat(0.975), tone(tint, 1.035));
            }
        }
        if tile == TractTile::Sidewalk
            && lod != Lod::Far
            && let Some(curb_side) = site.lamp_side(point)
        {
            streetlight(
                decor,
                lamp_bulbs,
                lamp_anchors,
                at + curb_side * 0.12,
                curb_side,
                skin,
            );
        }
        if let TractTile::ParkBench { facing } = tile
            && trade.is_none_or(|c| c.bench != Some(point))
        {
            let rotation = cardinal_rotation(facing);
            if lod != Lod::Far
                && let Some(park) = court_park.filter(|park| park.tile(point).is_some())
            {
                park_court::seat(outdoor, park, point, at, rotation);
            } else {
                super::courts::bench(decor, at, rotation, &skin.seating, lod);
            }
        }
        if let Some(park) = site_park
            && let Some(pavilion) = park.pavilion
            && let Some((_, row)) = pavilion.roof_cell(point)
        {
            park_pavilion(
                decor,
                base,
                cardinal_rotation(pavilion.forward),
                row,
                tile == TractTile::PavilionPost,
                park.kind,
                skin,
            );
        }
        if let Some(park) = fitted_park
            && let Some(shrub) = park
                .plant_at(point)
                .filter(|p| p.kind == ParkPlantKind::Shrub)
        {
            let greens = match park.kind {
                ParkKind::VillageGreen => [0.31, 0.48, 0.29],
                ParkKind::FormalGarden => [0.28, 0.45, 0.28],
                ParkKind::NeighborhoodSquare => [0.34, 0.47, 0.25],
            };
            park_shrub(decor, base, shrub, color(greens, 1.0), lod, sample);
        }
        if tile == TractTile::Planting
            && lod != Lod::Far
            && site_park.is_none_or(|park| !park.has_managed_planting())
        {
            let height = 0.73 + unit(sample >> 8) * 0.62;
            decor.surface_box(
                base + Vec3::Y * height * 0.31,
                Vec3::new(0.11, height * 0.62, 0.11),
                skin.bed,
                Surface::Concrete,
            );
            decor.tapered(
                base + Vec3::Y * height * 0.35,
                Vec3::new(0.92, height * 0.69, 0.92),
                0.38,
                skin.leaf,
            );
        }
        true
    }
}

fn pocket_pavers(
    terrain: &mut Batch,
    at: Vec3,
    sample: u64,
    neighbor: impl Fn(i32, i32) -> Option<TractTile>,
) {
    let brick = color([0.58, 0.42, 0.34], 0.94 + 0.12 * unit(sample));
    let stone = color([0.65, 0.62, 0.55], 0.95 + 0.10 * unit(sample >> 8));
    terrain.surface_top(at, Vec2::ONE, brick, Surface::Brick);
    for (dx, dz) in SIDES {
        if !matches!(
            neighbor(dx, dz),
            Some(TractTile::Lawn | TractTile::Meadow | TractTile::Planting) | None
        ) {
            continue;
        }
        let outward = Vec3::new(dx as f32, 0., dz as f32);
        let strip = if dx == 0 {
            Vec2::new(1.0, 0.095)
        } else {
            Vec2::new(0.095, 1.0)
        };
        terrain.surface_top(
            at + outward * 0.4525 + Vec3::Y * 0.006,
            strip,
            stone,
            Surface::Concrete,
        );
    }
}

pub(super) fn park_shrub(
    decor: &mut Batch,
    base: Vec3,
    plant: &ParkPlant,
    leaves: Tint,
    lod: Lod,
    key: u64,
) {
    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let yaw = f32::from(plant.yaw) * TAU / 256.0;
    let bark = color([0.29, 0.24, 0.16], 1.0);
    for branch in 0..5 {
        let angle = yaw + branch as f32 * TAU / 5.0;
        let outward = Vec3::new(angle.cos(), 0.0, angle.sin());
        let side = Vec3::Y.cross(outward);
        let tip = outward * (radius * 0.55) + Vec3::Y * (height * (0.50 + 0.04 * branch as f32));
        decor.surface_oriented_box(
            base + tip * 0.5,
            Vec3::new(0.021, tip.length(), 0.021),
            Quat::from_rotation_arc(Vec3::Y, tip.normalize()),
            bark,
            Surface::Concrete,
        );
        if lod != Lod::Far {
            for (index, rise) in [0.36, 0.58, 0.80].into_iter().enumerate() {
                let joint = base + tip * rise;
                for sign in [-1.0, 1.0] {
                    let axis = (outward + side * sign * 0.85 + Vec3::Y * 0.2).normalize();
                    let end = joint + axis * (radius * 0.34);
                    let half = joint.lerp(end, 0.52);
                    let wing = Vec3::Y.cross(axis) * (radius * 0.151);
                    let ridge = half + Vec3::Y * 0.014;
                    decor.face(
                        [joint, half - wing, end, ridge],
                        tone(leaves, 0.70 + index as f32 * 0.07),
                    );
                    decor.face([joint, ridge, end, half + wing], tone(leaves, 0.87));
                }
            }
        }
    }
    super::civic::shrub(decor, base, plant, leaves, lod, key);
}

fn cardinal_rotation([dx, dz]: [i32; 2]) -> Quat {
    Quat::from_rotation_y((dx as f32).atan2(dz as f32))
}

fn park_pavilion(
    batch: &mut Batch,
    base: Vec3,
    rotation: Quat,
    row: i32,
    post: bool,
    kind: ParkKind,
    skin: &Grounds,
) {
    let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
    if post {
        batch.surface_box(
            at(0.0, 0.13, 0.0),
            Vec3::new(0.36, 0.26, 0.36),
            skin.curb,
            Surface::Terrazzo,
        );
        batch.surface_box(
            at(0.0, 1.29, 0.0),
            Vec3::new(0.16, 2.30, 0.16),
            skin.timber,
            Surface::Oak,
        );
    }
    if row != 0 {
        batch.surface_oriented_box(
            at(0.0, 2.43, 0.0),
            Vec3::new(1.0, 0.18, 0.16),
            rotation,
            skin.timber,
            Surface::Oak,
        );
    }
    if kind == ParkKind::FormalGarden {
        for offset in [-0.33, 0.0, 0.33] {
            batch.surface_oriented_box(
                at(offset, 2.56, 0.0),
                Vec3::new(0.10, 0.12, 1.0),
                rotation,
                skin.timber,
                Surface::Oak,
            );
        }
        return;
    }

    // Two half panels meet at the ridge even in the chunk containing its center.
    let color = if kind == ParkKind::VillageGreen {
        skin.tile_roof
    } else {
        skin.metal_roof
    };
    for (front, back) in [(-0.5_f32, 0.0_f32), (0.0, 0.5)] {
        let height = |z: f32| 2.78 - 0.26 * (row as f32 + z).abs();
        let lower = [
            at(-0.5, height(front), front),
            at(-0.5, height(back), back),
            at(0.5, height(back), back),
            at(0.5, height(front), front),
        ];
        batch.prism(lower, lower.map(|p| p + Vec3::Y * 0.07), color);
    }
}

fn local(point: Point, origin: Point, [dx, dz]: [i32; 2]) -> (i32, i32) {
    let x = point.x - origin.x;
    let y = point.y - origin.y;
    (x * dz - y * dx, x * dx + y * dz)
}

fn tone(tint: Tint, factor: f32) -> Tint {
    [
        tint[0] * factor,
        tint[1] * factor,
        tint[2] * factor,
        tint[3],
    ]
}

fn streetlight(
    batch: &mut Batch,
    bulbs: &mut Batch,
    anchors: &mut Vec<Vec3>,
    base: Vec3,
    towards: Vec3,
    skin: &Grounds,
) {
    batch.surface_box(
        base + Vec3::Y * 1.68,
        Vec3::new(0.072, 3.36, 0.072),
        skin.curb,
        Surface::Terrazzo,
    );
    batch.surface_box(
        base + Vec3::Y * 0.06,
        Vec3::new(0.16, 0.12, 0.16),
        skin.curb,
        Surface::Terrazzo,
    );
    let arm_center = base + Vec3::Y * 3.36 + towards * 0.04;
    batch.surface_box(
        arm_center,
        Vec3::splat(0.084) + towards.abs() * 0.14,
        skin.curb,
        Surface::Terrazzo,
    );
    let bulb_pos = arm_center + towards * 0.08 - Vec3::Y * 0.05;
    bulbs.box_at(bulb_pos, Vec3::new(0.12, 0.042, 0.12), skin.paint);
    anchors.push(bulb_pos - Vec3::Y * 0.08);
}

struct Grounds {
    road: Tint,
    paint: Tint,
    curb: Tint,
    walk: Tint,
    path: Tint,
    lawn: Tint,
    bed: Tint,
    leaf: Tint,
    timber: Tint,
    tile_roof: Tint,
    metal_roof: Tint,
    seating: super::courts::Palette,
}

impl Grounds {
    fn new(kit: &Kit) -> Self {
        let road = kit.style(Role::Road);
        let floor = kit.style(Role::Floor);
        Self {
            timber: mix_color(kit.style(Role::Chair).color, [0.45, 0.29, 0.16], 0.78),
            tile_roof: mix_color(kit.style(Role::Roof).color, [0.56, 0.27, 0.16], 0.76),
            metal_roof: mix_color(kit.style(Role::Roof).color, [0.23, 0.38, 0.38], 0.81),
            seating: super::courts::Palette::new(worldgen::CourtKind::Garden, kit),
            road: mix_color(road.color, [0.35, 0.35, 0.33], 0.76),
            paint: color([0.75, 0.64, 0.38], 1.03),
            curb: mix_color(road.accent, [0.51, 0.50, 0.43], 0.75),
            walk: mix_color(floor.accent, [0.66, 0.63, 0.55], 0.79),
            path: mix_color(floor.color, [0.68, 0.60, 0.48], 0.75),
            lawn: mix_color(kit.style(Role::Grass).color, [0.42, 0.53, 0.33], 0.58),
            bed: color([0.40, 0.35, 0.23], 0.95),
            leaf: mix_color(kit.style(Role::Tree).color, [0.33, 0.49, 0.26], 0.65),
        }
    }
}

pub(super) fn front([dx, dz]: [i32; 2]) -> usize {
    SIDES
        .iter()
        .position(|&edge| edge == (-dx, -dz))
        .expect("cardinal parcel")
}

pub(super) fn dress(parcel: &TractParcel, facade: &mut RegionalFacade, kit: &Kit, seed: u64) {
    let compact = parcel.compact_family().is_some();
    let wall = kit.style(Role::Wall);
    facade.street_face = front(parcel.forward);
    facade.compact_home = compact || facade.kind == super::BuildingKind::Apartment;
    if compact {
        let tones = [[0.68, 0.69, 0.61], [0.59, 0.66, 0.64], [0.73, 0.64, 0.53]];
        let tone = tones[(visual_sample(seed, parcel.id) % 3) as usize];
        facade.skin = std::array::from_fn(|i| 0.77 * tone[i] + 0.23 * wall.color[i]);
    } else if facade.kind == super::BuildingKind::Apartment {
        let masonry = [[0.59, 0.53, 0.44], [0.64, 0.49, 0.41], [0.62, 0.62, 0.55]];
        let tone = masonry[(visual_sample(seed, parcel.id) % 3) as usize];
        facade.skin = std::array::from_fn(|i| 0.77 * tone[i] + 0.23 * wall.color[i]);
        facade.frame = mix_color(wall.accent, [0.70, 0.64, 0.54], 0.66);
    } else if facade.kind == super::BuildingKind::Hospital {
        facade.frame = mix_color(wall.accent, [0.31, 0.48, 0.46], 0.75);
    } else {
        let tone = [0.66, 0.53, 0.40];
        facade.skin = std::array::from_fn(|i| 0.74 * tone[i] + 0.26 * wall.color[i]);
        facade.frame = mix_color(wall.accent, [0.68, 0.66, 0.56], 0.65);
    }
}

pub(super) fn house_hood(batch: &mut Batch, parcel: &TractParcel, origin: Vec3, kit: &Kit) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * front(parcel.forward) as f32);
    let base = ground(parcel.id) - origin + Vec3::Y * FLOOR;
    let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
    let panel = mix_color(kit.style(Role::Roof).accent, [0.23, 0.30, 0.29], 0.85);
    let bracket = mix_color(kit.style(Role::Wall).accent, [0.21, 0.25, 0.23], 0.87);
    let (edge, wall) = (Vec2::new(2.34, -0.88), Vec2::new(2.486, -0.492));
    let deck = [
        at(-0.60, edge.x, edge.y),
        at(-0.60, wall.x, wall.y),
        at(0.60, wall.x, wall.y),
        at(0.60, edge.x, edge.y),
    ];
    batch.prism(deck, deck.map(|p| p + Vec3::Y * 0.019), panel);
    let seam = mix_color(kit.style(Role::Roof).accent, [0.28, 0.36, 0.35], 0.82);
    for x in [-0.588, -0.30, 0., 0.30, 0.588] {
        let low = at(x, edge.x + 0.020, edge.y + 0.010);
        let high = at(x, wall.x + 0.018, wall.y - 0.018);
        let axis = high - low;
        batch.surface_oriented_box(
            low.lerp(high, 0.5),
            Vec3::new(0.018, axis.length(), 0.027),
            rotation * Quat::from_rotation_arc(Vec3::Y, rotation.inverse() * axis.normalize()),
            seam,
            Surface::Concrete,
        );
    }
    for (y, z, h) in [(edge.x, edge.y, 0.038), (wall.x + 0.016, wall.y, 0.052)] {
        batch.surface_oriented_box(
            at(0., y, z),
            Vec3::new(1.20, h, 0.022),
            rotation,
            bracket,
            Surface::Concrete,
        );
    }
    for x in [-0.525, 0.525] {
        let low = at(x, 2.15, -0.520);
        let high = at(x, 2.349, -0.839);
        let diagonal = high - low;
        batch.surface_oriented_box(
            at(x, 2.248, -0.509),
            Vec3::new(0.052, 0.235, 0.036),
            rotation,
            bracket,
            Surface::Concrete,
        );
        batch.surface_oriented_box(
            low.lerp(high, 0.5),
            Vec3::new(0.038, diagonal.length(), 0.029),
            rotation * Quat::from_rotation_arc(Vec3::Y, rotation.inverse() * diagonal.normalize()),
            bracket,
            Surface::Concrete,
        );
    }
}

pub(super) fn shelter(batch: &mut Batch, parcel: &TractParcel, origin: Vec3, kit: &Kit) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * front(parcel.forward) as f32);
    let base = ground(parcel.id) - origin + Vec3::Y * FLOOR;
    let public = parcel.kind == TractParcelKind::Service;
    let width = if public { 3.0 } else { 1.83 };
    let color = mix_color(kit.style(Role::Roof).accent, [0.40, 0.44, 0.37], 0.76);
    let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
    batch.surface_oriented_box(
        at(0.0, 2.07, -0.88),
        Vec3::new(width, 0.10, 0.83),
        rotation,
        color,
        Surface::Concrete,
    );
    let trim = mix_color(kit.style(Role::Wall).accent, [0.67, 0.63, 0.53], 0.69);
    let edge = FacadeFace { base, rotation };
    edge.panel(
        batch,
        Vec3::new(0.0, 2.05, -1.301),
        Vec2::new(width, 0.12),
        trim,
    );
}

pub(super) fn service_floor(batch: &mut Batch, at: Vec3, kind: RoomKind, floor: &Style, lod: Lod) {
    let (finish, lined) = match kind {
        RoomKind::Meeting => ([0.67, 0.55, 0.38], true),
        RoomKind::Staff => ([0.49, 0.55, 0.51], true),
        RoomKind::Bath => ([0.61, 0.65, 0.63], true),
        RoomKind::Reception => ([0.73, 0.65, 0.53], true),
        RoomKind::Examination => ([0.63, 0.71, 0.68], true),
        RoomKind::Nursing | RoomKind::Ward => ([0.59, 0.68, 0.72], true),
        _ => ([0.60, 0.60, 0.54], false),
    };
    let tint = mix_color(floor.color, finish, 0.71);
    batch.horizontal(at, Vec2::ONE, tint);
    if lined && lod != Lod::Far {
        batch.horizontal(at + Vec3::Y * 0.004, Vec2::splat(0.980), tone(tint, 1.08));
    }
}
