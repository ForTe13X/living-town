//! Worn floor coverings follow generated room boundaries, doorways and open wells.
use super::*;
use surfaces::SurfaceBatches;
#[path = "room_floors/bank_hall.rs"]
mod bank_hall;
#[path = "room_floors/service_landing.rs"]
mod service_landing;
#[path = "upper_finishes.rs"]
mod upper_finishes;
use std::collections::BTreeMap;
pub(super) use upper_finishes::{cell as upper_room_cell, lights as upper_lights};
use worldgen::furnishing::domestic::{BathFinishTier, BathZoneKind, DomesticRoomVariant};
use worldgen::regional::CivicVenue;

pub(super) const FINISH_HEIGHT: f32 = 0.021;

pub(super) fn grade(
    building: &BuildingPlan,
    chunk: ChunkCoord,
    binding: Option<dressing::Binding<'_>>,
    tract: Option<worldgen::regional::TractShopKind>,
    reserve: Option<&worldgen::regional::RetailReservePlan>,
    grocery: Option<&worldgen::regional::CompoundGrocery>,
    commons: Option<&apartment_commons::Commons>,
) -> SurfaceBatches {
    let mut out = SurfaceBatches::default();
    if let Some(floor) = building.resolved_storeys.as_ref().and_then(|p| p.floor(0)) {
        if let Some(shop) = tract {
            let origin = ground(chunk.origin());
            for cell in floor.cells.iter().filter(|c| c.point.chunk() == chunk) {
                if let FloorCellKind::Room(room) = cell.kind {
                    let at = ground(cell.point) - origin + Vec3::Y * (FLOOR + FINISH_HEIGHT);
                    if grocery.is_some_and(|fit| {
                        compound_grocery::floor(&mut out, fit, room, cell.point, at)
                    }) {
                        continue;
                    }
                    if !reserve
                        .is_some_and(|fit| retail_reserve::floor(&mut out, fit, cell.point, at))
                    {
                        tract_trade::shop_floor(&mut out, cell.point, at, room, shop);
                    }
                }
            }
            return out;
        }
        if let Some(b) = binding.and_then(|fit| fit.bank) {
            fitted_bank(
                &mut out,
                floor,
                chunk,
                b,
                binding.and_then(dressing::Binding::bank_hall),
            );
            return out;
        }
        draw(
            &mut out,
            building,
            floor,
            chunk.origin(),
            FLOOR,
            binding,
            |p| {
                p.chunk() == chunk
                    && !reserve.is_some_and(|fit| fit.zone_at(p).is_some())
                    && !commons.is_some_and(|fit| fit.contains(p))
            },
        );
        if let Some(commons) = commons {
            commons.floors(&mut out, floor, chunk.origin(), FLOOR, |p| {
                p.chunk() == chunk
            });
        }
        if let Some(fit) = reserve {
            let origin = ground(chunk.origin());
            for (point, _) in fit.zones().filter(|(p, _)| p.chunk() == chunk) {
                let at = ground(point) - origin + Vec3::Y * (FLOOR + FINISH_HEIGHT);
                retail_reserve::floor(&mut out, fit, point, at);
            }
        }
    } else {
        let program = Program::new(building, false);
        for &(p, room) in &building.room_tiles {
            if p != building.door && p.chunk() == chunk {
                program.cell(&mut out, room, p, chunk.origin(), FLOOR);
            }
        }
    }
    out
}

fn fitted_bank(
    out: &mut SurfaceBatches,
    floor: &FloorPlan,
    chunk: ChunkCoord,
    b: &worldgen::regional::BankBranch,
    hall: Option<&worldgen::regional::BankHall>,
) {
    use worldgen::regional::BankProgram;
    let origin = ground(chunk.origin());
    for c in &floor.cells {
        let FloorCellKind::Room(room) = c.kind else {
            continue;
        };
        if c.point.chunk() != chunk {
            continue;
        }
        let at = ground(c.point) - origin + Vec3::Y * (FLOOR + 0.022);
        if let Some(hall) = hall.filter(|h| h.contains_public(c.point)) {
            bank_hall::cell(out, at, c.point, b.program, hall);
            continue;
        }
        if room == RoomKind::Staff && b.office.is_some() {
            let carpet = out.with(Surface::BankCarpet);
            carpet.horizontal(at, Vec2::ONE, color([0.86, 0.77, 0.72], 1.));
            continue;
        }
        let mesh = out.with(Surface::Terrazzo);
        let tone = if b.program == BankProgram::TellerTerminal {
            [0.45, 0.46, 0.45]
        } else {
            [0.72, 0.65, 0.54]
        };
        mesh.horizontal(at, Vec2::ONE, color(tone, 0.68));
        for (x, z) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
            let pair = if b.program == BankProgram::OfficeBonsai && x * z < 0. {
                0.85
            } else {
                1.
            };
            mesh.horizontal(
                at + Vec3::new(x, 0.002, z),
                Vec2::splat(0.493),
                color(tone, pair),
            );
        }
    }
}

pub(super) fn draw(
    out: &mut SurfaceBatches,
    building: &BuildingPlan,
    floor: &FloorPlan,
    origin: Point,
    elevation: f32,
    binding: Option<dressing::Binding<'_>>,
    contains: impl Fn(Point) -> bool,
) {
    use DomesticRoomVariant::{BathShower, BathTub, BathWash};
    let mut fitted_bath = BTreeMap::new();
    let mut bath_zones = BTreeMap::new();
    let living_tiers = dressing::living::floor_tiers(binding);
    let kitchen_finishes = dressing::kitchen::finishes(building, floor.level);
    let bedroom_finishes = dressing::bedroom::finishes(building, floor.level);
    for room in building.domestic_rooms(floor.level) {
        if let Some(bath) = &room.bath {
            for zone in &bath.zones {
                bath_zones.extend(
                    zone.cells
                        .iter()
                        .map(|&point| (point, (bath.tier, zone.kind))),
                );
            }
        } else if matches!(room.variant, BathWash | BathShower | BathTub) {
            fitted_bath.extend(
                floor
                    .room_region(room.anchor, |_| true)
                    .into_iter()
                    .map(|p| (p, room.variant)),
            );
        }
    }
    let program = Program::new(building, binding.is_some_and(|f| f.pottery.is_some()));
    let cinema = binding
        .and_then(dressing::Binding::cinema_public)
        .filter(|_| floor.level == 0);
    let upper = building
        .resolved_storeys
        .as_ref()
        .and_then(|b| b.upper_home.get(&floor.level));
    let alcoves = binding.map_or(&[][..], |b| b.nursing);
    let admissions = binding.map_or(&[][..], dressing::Binding::hospital_admissions);
    let wards = binding.map_or(&[][..], |b| b.wards);
    let service = binding
        .and_then(|b| b.service_landing)
        .filter(|_| floor.level == 0);
    let service_corridor = binding
        .and_then(|b| b.service_corridor)
        .filter(|_| floor.level == 0);
    if let (Some(rooms), Some(storeys)) = (upper, building.resolved_storeys.as_ref()) {
        for room in rooms
            .iter()
            .filter(|r| r.program == worldgen::furnishing::upper_home::UpperProgram::StairLanding)
        {
            if let Some(stair) = storeys.stairs.iter().find(|s| s.upper == room.landing) {
                for &p in &stair.treads {
                    if contains(p) && floor.cell(p) == Some(FloorCellKind::Opening) {
                        upper_finishes::cell(
                            out,
                            building,
                            floor,
                            room,
                            p,
                            (origin, elevation),
                            None,
                        );
                    }
                }
            }
        }
    }
    for cell in &floor.cells {
        if let FloorCellKind::Room(room) = cell.kind
            && contains(cell.point)
        {
            if room == RoomKind::Reception
                && let Some(fitting) = admissions
                    .iter()
                    .find(|fit| fit.room_cells.binary_search(&cell.point).is_ok())
            {
                let at =
                    ground(cell.point) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
                admissions::floor(
                    out.with(Surface::ClinicalSheet),
                    floor,
                    fitting,
                    cell.point,
                    at,
                );
                continue;
            }
            if let Some(cinema) = cinema {
                let at =
                    ground(cell.point) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
                if public_venue::foyer::floor(out, at, cell.point, cinema) {
                    continue;
                }
            }
            if room == RoomKind::Ward
                && let Some((ward, zone)) = wards
                    .iter()
                    .filter(|ward| ward.doorway.level == floor.level)
                    .find_map(|ward| ward.zone_at(cell.point).map(|zone| (ward, zone)))
            {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                clinical::ward::floor(out.with(Surface::ClinicalSheet), at, ward, zone, cell.point);
                continue;
            }
            if let Some(&(tier, zone)) = bath_zones.get(&cell.point) {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                bathroom_zone(out.with(Surface::Terrazzo), at, cell.point, tier, zone);
                continue;
            }
            if let Some(&variant) = fitted_bath.get(&cell.point) {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                bathroom_tile(out, at, cell.point, variant);
                continue;
            }
            if let Some(&finish) = kitchen_finishes.get(&cell.point) {
                let at =
                    ground(cell.point) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
                dressing::kitchen::floor(out, at, finish);
                continue;
            }
            if let Some(&finish) = bedroom_finishes.get(&cell.point) {
                let at =
                    ground(cell.point) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
                dressing::bedroom::floor(out, at, finish);
                continue;
            }
            if let Some(program) = upper.and_then(|rooms| {
                rooms
                    .iter()
                    .find(|r| r.cells.binary_search(&cell.point).is_ok())
            }) {
                upper_finishes::cell(
                    out,
                    building,
                    floor,
                    program,
                    cell.point,
                    (origin, elevation),
                    living_tiers.get(&cell.point).copied(),
                );
                continue;
            }
            if let Some(&tier) = living_tiers.get(&cell.point) {
                let at =
                    ground(cell.point) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
                dressing::living::floor(out, at, tier);
                continue;
            }
            let sheet = alcoves
                .iter()
                .filter(|a| a.level == floor.level)
                .find_map(|a| {
                    if a.work_cells.contains(&cell.point) {
                        Some([0.83, 0.816, 0.753])
                    } else if a.store_cells.contains(&cell.point) {
                        Some([0.822, 0.840, 0.803])
                    } else {
                        None
                    }
                });
            if let Some(fit) =
                service.filter(|f| f.landing.contains(&cell.point) || f.working == cell.point)
            {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                service_landing::finish(out, at, cell.point, fit);
            } else if let Some(row) =
                service_corridor.and_then(|c| c.rows.iter().find(|row| row.contains(&cell.point)))
            {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                service_landing::corridor(out, at, cell.point, *row);
            } else if let Some(field) = sheet {
                let at = ground(cell.point) - ground(origin) + Vec3::Y * (elevation + 0.021);
                out.with(Surface::ClinicalSheet)
                    .horizontal(at, Vec2::ONE, color(field, 1.));
            } else {
                program.cell(out, room, cell.point, origin, elevation);
            }
            if building.kind == BuildingKind::Hospital {
                // Keep the clinical coved border and stop it at each actual doorway.
                for (dx, dy) in SIDES {
                    if floor.cell(Point::new(cell.point.x + dx, cell.point.y + dy))
                        == Some(FloorCellKind::Wall)
                    {
                        let at = ground(cell.point) - ground(origin)
                            + Vec3::new(dx as f32 * 0.44, elevation + 0.025, dy as f32 * 0.44);
                        let size = if dx == 0 {
                            Vec2::new(1., 0.12)
                        } else {
                            Vec2::new(0.12, 1.)
                        };
                        out.with(Surface::ClinicalSheet).horizontal(
                            at,
                            size,
                            color([0.31, 0.45, 0.44], 1.),
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn bath_colors(tier: BathFinishTier) -> ([f32; 3], [f32; 3]) {
    match tier {
        BathFinishTier::Serviceable => ([0.66, 0.67, 0.61], [0.48, 0.56, 0.53]),
        BathFinishTier::Refined => ([0.74, 0.76, 0.70], [0.34, 0.53, 0.51]),
        BathFinishTier::Premium => ([0.81, 0.73, 0.62], [0.35, 0.48, 0.39]),
    }
}

fn bathroom_zone(
    mesh: &mut Batch,
    base: Vec3,
    point: Point,
    tier: BathFinishTier,
    kind: BathZoneKind,
) {
    let (dry, wet) = bath_colors(tier);
    let (swatch, count) = match kind {
        BathZoneKind::Wet => (
            wet,
            if tier == BathFinishTier::Premium {
                8
            } else {
                4
            },
        ),
        BathZoneKind::Toilet => (dry, 3),
        BathZoneKind::Circulation | BathZoneKind::Vanity => (dry, 2),
    };
    mesh.horizontal(base, Vec2::ONE, color(swatch, 0.72));
    let cell = 1. / count as f32;
    for x in 0..count {
        for z in 0..count {
            let at = base
                + Vec3::new(
                    (x as f32 + 0.5) * cell - 0.5,
                    0.002,
                    (z as f32 + 0.5) * cell - 0.5,
                );
            let sample = Point::new(
                point.x.wrapping_mul(8).wrapping_add(x),
                point.y.wrapping_mul(8).wrapping_add(z),
            );
            let shade = 0.91 + 0.16 * unit(visual_sample(0x4d29_1a3e, sample));
            mesh.horizontal(at, Vec2::splat(cell - 0.007), color(swatch, shade));
        }
    }
}

fn bathroom_tile(out: &mut SurfaceBatches, base: Vec3, point: Point, variant: DomesticRoomVariant) {
    use DomesticRoomVariant::*;
    let (glaze, accents) = match variant {
        BathWash => ([0.76, 0.72, 0.63], [0.54, 0.55, 0.44]),
        BathShower => ([0.71, 0.78, 0.74], [0.43, 0.58, 0.56]),
        BathTub => ([0.76, 0.78, 0.69], [0.47, 0.61, 0.54]),
        BedroomCompact | BedroomFurnished => return,
    };
    let tiles = out.with(Surface::Terrazzo);
    tiles.horizontal(base, Vec2::ONE, color([0.50, 0.50, 0.44], 1.0));
    for v in 0_i32..4 {
        for u in 0_i32..4 {
            let field = if (u + 2 * v + point.x + 2 * point.y).rem_euclid(7) == 0 {
                accents
            } else {
                glaze
            };
            let x = -0.375 + 0.25 * u as f32;
            let z = -0.375 + 0.25 * v as f32;
            let draw = visual_sample(0xf1c4_b2e3, Point::new(point.x * 4 + u, point.y * 4 + v));
            tiles.horizontal(
                base + Vec3::new(x, 0.002, z),
                Vec2::splat(0.243),
                color(field, 0.91 + 0.14 * unit(draw)),
            );
        }
    }
}

struct Program {
    kind: BuildingKind,
    venue: Option<CivicVenue>,
    timber: [f32; 3],
    twin_cinema: bool,
    neighborhood_cinema: bool,
    pottery: bool,
}

impl Program {
    fn new(building: &BuildingPlan, pottery: bool) -> Self {
        let timber = match visual_sample(0x9a22813, building.id) % 3 {
            0 => [0.50, 0.36, 0.25],
            1 => [0.57, 0.43, 0.31],
            _ => [0.43, 0.33, 0.24],
        };
        Self {
            pottery,
            kind: building.kind,
            venue: building.civic_venue(),
            twin_cinema: worldgen::regional::venue::twin::is_twin(building),
            neighborhood_cinema: worldgen::regional::venue::neighborhood::is_neighborhood(building),
            timber,
        }
    }

    fn cell(
        &self,
        out: &mut SurfaceBatches,
        room: RoomKind,
        pos: Point,
        origin: Point,
        elevation: f32,
    ) {
        use RoomKind::*;
        use Surface::*;
        let at = ground(pos) - ground(origin) + Vec3::Y * (elevation + FINISH_HEIGHT);
        if elevation > FLOOR + 1.
            && (self.twin_cinema && matches!(room, Staff | Circulation)
                || self.neighborhood_cinema && matches!(room, Staff | Circulation | Storage))
        {
            let tiles = out.with(Terrazzo);
            let (grout, face) = if self.neighborhood_cinema {
                ([0.43, 0.45, 0.37], [0.72, 0.73, 0.60])
            } else {
                ([0.53, 0.48, 0.39], [0.78, 0.72, 0.59])
            };
            tiles.horizontal(at, Vec2::ONE, color(grout, 1.));
            tiles.horizontal(at + Vec3::Y * 0.002, Vec2::splat(0.987), color(face, 1.));
            return;
        }
        let domestic = matches!(self.kind, BuildingKind::House | BuildingKind::Apartment);
        let (family, rgb) = match (self.venue, room) {
            (_, Retail) if self.pottery => (Terrazzo, [0.89, 0.83, 0.67]),
            (_, Workshop | Storage | Service) if self.pottery => (ShopConcrete, [0.62, 0.61, 0.56]),
            (Some(CivicVenue::Cinema), Meeting) if self.neighborhood_cinema => {
                (Carpet, [0.25, 0.31, 0.29])
            }
            (Some(CivicVenue::Cinema), Reading) if self.neighborhood_cinema => {
                (Oak, [0.53, 0.38, 0.26])
            }
            (Some(CivicVenue::Cinema), Meeting) => (Carpet, [0.21, 0.23, 0.26]),
            (Some(CivicVenue::Cinema), Circulation | Reception | Retail) => {
                (Carpet, [0.33, 0.23, 0.24])
            }
            (Some(CivicVenue::Bank), Meeting | Staff | Reading) => (Oak, self.timber),
            (Some(CivicVenue::Bank), _) => (Terrazzo, [0.62, 0.55, 0.44]),
            (_, Workshop) => (ShopConcrete, [0.45, 0.45, 0.43]),
            (_, Storage) if !domestic => (ShopConcrete, [0.43, 0.42, 0.39]),
            (_, Circulation | Service) if self.kind == BuildingKind::Workshop => {
                (ShopConcrete, [0.54, 0.52, 0.47])
            }
            (_, Examination | Nursing | Ward) => (ClinicalSheet, [0.83, 0.85, 0.80]),
            (_, Bath) => (Terrazzo, [0.59, 0.67, 0.64]),
            (_, Kitchen) => (Terrazzo, [0.64, 0.59, 0.48]),
            (_, Living | Rest | Reading | Meeting) => (Oak, self.timber),
            (_, Staff) if self.kind == BuildingKind::Workshop => (ShopConcrete, [0.53, 0.51, 0.46]),
            _ if domestic => (Oak, self.timber),
            (_, Circulation) if self.kind == BuildingKind::Hospital => {
                (ClinicalSheet, [0.76, 0.80, 0.76])
            }
            (_, Retail | Reception) => (Terrazzo, [0.67, 0.63, 0.54]),
            _ => (Terrazzo, [0.57, 0.55, 0.49]),
        };
        let mesh = out.with(family);
        if family == Terrazzo {
            // Half-metre squares. Keep a narrow shared grout seam, plus a toned
            // alternating pair of aggregates in the teller hall and tiled homes.
            let checker = self.venue == Some(CivicVenue::Bank)
                || domestic && room == Kitchen
                || self.pottery && room == Retail;
            mesh.horizontal(at, Vec2::ONE, color(rgb, 0.58));
            for x in 0..2 {
                for z in 0..2 {
                    let raised =
                        at + Vec3::new(x as f32 * 0.5 - 0.25, 0.0018, z as f32 * 0.5 - 0.25);
                    let seed = Point::new(pos.x * 2 + x, pos.y * 2 + z);
                    let alternate = if checker && (x + z) % 2 != 0 {
                        0.68
                    } else {
                        1.
                    };
                    let shade = alternate * (0.975 + 0.05 * unit(visual_sample(0x448771, seed)));
                    mesh.horizontal(raised, Vec2::splat(0.492), color(rgb, shade));
                }
            }
        } else {
            mesh.horizontal(at, Vec2::ONE, color(rgb, 1.0));
        }
    }
}
