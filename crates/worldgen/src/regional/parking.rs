mod driveways;
pub use driveways::DistrictDriveway;
mod residential;
mod yard;
use super::{EstateTile, RegionalWorld, TractParcel, TractParcelKind, TractTile};
use crate::{BuildingKind, ChunkCoord, Feature, Point, Terrain, Tile, sample};
pub use residential::{ResidentialDrive, ResidentialDriveFinish};
use rustc_hash::FxHashSet;
use std::collections::BTreeMap;
pub(in crate::regional) use yard::YardParking;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParkingUse {
    Retail,
    Medical,
    Bank,
    Cinema,
    Workplace,
    Lodging,
    Residential,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParkedBody {
    Sedan,
    CargoVan,
    Compact,
    Wagon,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkedVehicle {
    pub body: ParkedBody,
    pub paint: u8,
    pub reversed: bool,
    pub offset_cm: i8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkingBay {
    pub center: Point,
    /// Unit cardinal along the five-metre side of the bay.
    pub forward: [i32; 2],
    pub site: Point,
    pub use_kind: ParkingUse,
    pub vehicle: Option<ParkedVehicle>,
    pub needs_paint: bool,
}

fn at(p: Point, f: [i32; 2], across: i32, along: i32) -> Point {
    Point::new(
        p.x + f[1] * across + f[0] * along,
        p.y - f[0] * across + f[1] * along,
    )
}

impl ParkingBay {
    pub(super) fn new(
        seed: u64,
        site: Point,
        center: Point,
        forward: [i32; 2],
        use_kind: ParkingUse,
        needs_paint: bool,
    ) -> Self {
        let h = sample(seed, 0x5041_524b, center.x, center.y);
        // Admission rates are tuning parameters. The native zone map describes capacity.
        let chance = match use_kind {
            ParkingUse::Retail | ParkingUse::Bank | ParkingUse::Cinema => 34,
            ParkingUse::Medical => 40,
            ParkingUse::Workplace => 43,
            ParkingUse::Lodging => 32,
            ParkingUse::Residential => 35,
        };
        let body = match (h >> 24) % 100 {
            0..=29 if use_kind == ParkingUse::Workplace => ParkedBody::CargoVan,
            0..=8 => ParkedBody::CargoVan,
            9..=35 => ParkedBody::Compact,
            36..=56 => ParkedBody::Wagon,
            _ => ParkedBody::Sedan,
        };
        let vehicle = (h % 100 < chance).then_some(ParkedVehicle {
            body,
            paint: if body == ParkedBody::Sedan
                && use_kind == ParkingUse::Retail
                && (h >> 32).is_multiple_of(12)
            {
                3
            } else {
                [0, 1, 2, 4, 5][((h >> 8) % 5) as usize]
            },
            reversed: h & (1 << 16) != 0,
            offset_cm: if h & (1 << 17) != 0 { 18 } else { -18 },
        });
        Self {
            center,
            forward,
            site,
            use_kind,
            vehicle,
            needs_paint,
        }
    }

    pub(in crate::regional) fn lodging(
        seed: u64,
        site: Point,
        (lo, hi): (Point, Point),
        forward: [i32; 2],
    ) -> Self {
        let center = Point::new(lo.x + (hi.x - lo.x) / 2, lo.y + (hi.y - lo.y) / 2);
        Self::new(seed, site, center, forward, ParkingUse::Lodging, false)
    }

    pub fn blocks(self, point: Point) -> bool {
        let Some(car) = self.vehicle else {
            return false;
        };
        let dx = point.x - self.center.x;
        let dy = point.y - self.center.y;
        let along = dx * self.forward[0] + dy * self.forward[1];
        let across = dx * self.forward[1] - dy * self.forward[0];
        // Half of the measured scaled script footprint, rounded to centimetres.
        let (half_width_cm, length_cm) = match car.body {
            ParkedBody::Sedan => (81, 237),
            ParkedBody::CargoVan => (85, 212),
            ParkedBody::Compact => (80, 201),
            ParkedBody::Wagon => (82, 242),
        };
        along.abs() * 100 < length_cm + 12
            && (across * 100 - i32::from(car.offset_cm)).abs() < half_width_cm + 12
    }

    pub fn has_wheel_stop(self, seed: u64) -> bool {
        self.use_kind != ParkingUse::Residential
            && sample(seed, 0x5354_4f50, self.site.x, self.site.y) % 100 < 67
    }

    pub fn aisle_point(self) -> Point {
        at(self.center, self.forward, 0, -4)
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ParkingAtlas {
    by_chunk: BTreeMap<ChunkCoord, Vec<ParkingBay>>,
    #[serde(skip)]
    driveways: super::block_cache::BlockCache<std::sync::Arc<Vec<DistrictDriveway>>>,
    paved: FxHashSet<Point>,
    blocked: FxHashSet<Point>,
    residential: BTreeMap<Point, ResidentialDrive>,
}

impl ParkingAtlas {
    pub(super) fn register_compound(&mut self, seed: u64, compound: &super::TractCompound) {
        self.paved.extend(compound.parking_pavement.iter().copied());
        for center in compound.parking_bays {
            self.insert(ParkingBay::new(
                seed,
                compound.id,
                center,
                compound.forward,
                ParkingUse::Retail,
                true,
            ));
        }
    }

    pub(super) fn register_merchant_bay(&mut self, bay: ParkingBay) {
        for across in -1..=1 {
            for along in -4..=2 {
                self.paved
                    .insert(at(bay.center, bay.forward, across, along));
            }
        }
        self.insert(bay);
    }
    fn insert(&mut self, bay: ParkingBay) {
        for d in -2..=2 {
            for s in -1..=1 {
                let point = at(bay.center, bay.forward, s, d);
                if bay.blocks(point) {
                    self.blocked.insert(point);
                }
            }
        }
        self.by_chunk
            .entry(bay.center.chunk())
            .or_default()
            .push(bay);
    }

    pub(super) fn fit(r: &RegionalWorld) -> Self {
        let mut out = Self::default();
        for court in r
            .medical_campuses()
            .iter()
            .filter_map(|s| s.parking.as_ref())
        {
            out.paved.extend(court.asphalt.iter().copied());
            for &bay in &court.bays {
                out.insert(bay);
            }
        }
        for motel in r.motels() {
            let f = motel.site.inward;
            for rect in motel.parking_bays() {
                out.insert(ParkingBay::lodging(
                    r.seed,
                    motel.site.entrance,
                    rect,
                    [f.x, f.y],
                ));
            }
        }
        for estate in r.employment_estates() {
            let f = estate.forward;
            for across in -22i32..=22 {
                if across.rem_euclid(3) != 1 {
                    continue;
                }
                for along in -18..=18 {
                    let p = at(estate.parking, f, across, along);
                    if estate.tile(at(p, f, 0, 3)) == Some(EstateTile::Parking) {
                        continue;
                    }
                    if [-1, 1].into_iter().all(|s| {
                        [-2, 2]
                            .into_iter()
                            .all(|d| estate.tile(at(p, f, s, d)) == Some(EstateTile::Parking))
                    }) {
                        out.insert(ParkingBay::new(
                            r.seed,
                            estate.id,
                            p,
                            f,
                            ParkingUse::Workplace,
                            false,
                        ));
                    }
                }
            }
        }
        for tract in r.settlement_tracts() {
            for &drive in tract.residential_drives() {
                out.paved.extend(drive.cells());
                for point in drive.cells() {
                    out.residential.insert(point, drive);
                }
                out.insert(drive.bay);
            }
            for compound in &tract.compounds {
                out.register_compound(r.seed, compound);
            }
            for p in &tract.parcels {
                if r.version >= super::RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION
                    && p.compact_family().is_some()
                {
                    continue;
                }
                if !tract
                    .compounds
                    .iter()
                    .any(|compound| compound.is_member(p.id))
                {
                    out.facility_parcel(r, p, &tract.parcels, |q| tract.tile(q));
                }
            }
        }
        for district in r.urban_districts() {
            for p in &district.parcels {
                out.facility_parcel(r, p, &district.parcels, |q| district.tile(q));
            }
        }
        out
    }

    fn facility_parcel(
        &mut self,
        world: &RegionalWorld,
        parcel: &TractParcel,
        neighbors: &[TractParcel],
        surface: impl Fn(Point) -> Option<TractTile>,
    ) {
        if let Some(branch) = world.bank_branch(parcel.id)
            && let Some((bays, pavement)) =
                super::bank::branch_parking(world.seed, branch, parcel, neighbors, &surface)
        {
            self.paved.extend(pavement);
            for bay in bays {
                self.insert(bay);
            }
        } else {
            self.parcel(world.seed, parcel, surface);
        }
    }

    fn parcel(&mut self, seed: u64, p: &TractParcel, surface: impl Fn(Point) -> Option<TractTile>) {
        let Some(plan) = p.plan_ref() else { return };
        let h = sample(seed, 0x4452_4956, p.id.x, p.id.y);
        let use_kind = match (p.kind, plan.kind) {
            (TractParcelKind::Home, BuildingKind::House) if h % 100 < 18 => ParkingUse::Residential,
            (TractParcelKind::Service, BuildingKind::Workshop) => ParkingUse::Workplace,
            (TractParcelKind::Service, BuildingKind::Hospital) => ParkingUse::Medical,
            (TractParcelKind::Service, _) => match plan.civic_venue() {
                Some(super::CivicVenue::Bank) => ParkingUse::Bank,
                Some(super::CivicVenue::Cinema) => ParkingUse::Cinema,
                None => ParkingUse::Retail,
            },
            _ => return,
        };
        let f = p.forward;
        let inside = |q: Point| q.x >= p.min.x && q.y >= p.min.y && q.x < p.max.x && q.y < p.max.y;
        let grass =
            |q| inside(q) && matches!(surface(q), Some(TractTile::Lawn | TractTile::Meadow));
        let lane_radius = if use_kind == ParkingUse::Residential {
            1
        } else {
            2
        };
        let first = if h & (1 << 12) != 0 { 1 } else { -1 };
        for sign in [first, -first] {
            for offset in 3..=20 {
                let axis = |s, d| at(p.approach, f, sign * (offset + s), d);
                let Some(road) = (-24..=0)
                    .rev()
                    .find(|d| surface(axis(0, *d)) == Some(TractTile::Street))
                else {
                    continue;
                };
                if !(-lane_radius..=lane_radius)
                    .all(|s| surface(axis(s, road)) == Some(TractTile::Street))
                {
                    continue;
                }
                let Some(start) = (road + 1..=6).find(|d| grass(axis(0, *d))) else {
                    continue;
                };
                if !(road + 1..start).all(|d| {
                    (-lane_radius..=lane_radius).all(|s| {
                        matches!(
                            surface(axis(s, d)),
                            Some(TractTile::Sidewalk | TractTile::Lawn | TractTile::Meadow)
                        )
                    })
                }) {
                    continue;
                }
                if use_kind == ParkingUse::Residential {
                    if !(start..start + 6).all(|d| (-1..=1).all(|s| grass(axis(s, d)))) {
                        continue;
                    }
                    for d in road + 1..start + 6 {
                        for s in -1..=1 {
                            if grass(axis(s, d)) {
                                self.paved.insert(axis(s, d));
                            }
                        }
                    }
                    self.insert(ParkingBay::new(
                        seed,
                        p.id,
                        axis(0, start + 3),
                        f,
                        use_kind,
                        false,
                    ));
                    return;
                }
                let bays = (0..4)
                    .take_while(|i| {
                        (0..3).all(|row| {
                            (-lane_radius..=lane_radius + 5)
                                .all(|s| grass(axis(s, start + 3 * i + row)))
                        })
                    })
                    .count() as i32;
                if bays < 2 {
                    continue;
                }
                for d in road + 1..start + bays * 3 {
                    let width = if d < start {
                        lane_radius
                    } else {
                        lane_radius + 5
                    };
                    for s in -lane_radius..=width {
                        if grass(axis(s, d)) {
                            self.paved.insert(axis(s, d));
                        }
                    }
                }
                for i in 0..bays {
                    self.insert(ParkingBay::new(
                        seed,
                        p.id,
                        axis(lane_radius + 3, start + 3 * i + 1),
                        [f[1] * sign, -f[0] * sign],
                        use_kind,
                        true,
                    ));
                }
                return;
            }
        }
    }

    pub(super) fn tile(&self, point: Point, h: u16) -> Option<Tile> {
        let blocked = self.blocked.contains(&point);
        (blocked || self.paved.contains(&point)).then_some(Tile {
            terrain: Terrain::Pavement,
            feature: blocked.then_some(Feature::ParkedVehicle),
            elevation: h.min(255) as u8,
        })
    }
}

impl RegionalWorld {
    pub fn parking_bays_in_chunk(&self, coord: ChunkCoord) -> Vec<ParkingBay> {
        if self.version < super::FRONTAGE_ZONE_REGION_GENERATOR_VERSION {
            return Vec::new();
        }
        let mut bays = self
            .parking
            .by_chunk
            .get(&coord)
            .cloned()
            .unwrap_or_default();
        self.hall_hotels.parking_in_chunk(self, coord, &mut bays);
        bays.extend(
            self.district_driveways_in_chunk(coord)
                .into_iter()
                .map(|d| d.bay)
                .filter(|b| b.center.chunk() == coord),
        );
        for parcel in self.frontage_yards_in_chunk(coord) {
            if let Some(court) = YardParking::fit(parcel) {
                bays.extend(
                    court
                        .bays(self.seed)
                        .into_iter()
                        .filter(|b| b.center.chunk() == coord),
                );
            }
        }
        bays
    }
    /// Regional facilities and residential driveways. Ordinary town yards are generated
    /// per block and are included by the bounded parking_bays_in_chunk query.
    pub fn catalogued_parking_bays(&self) -> impl Iterator<Item = ParkingBay> + '_ {
        let hotels = if self.version >= super::FRONTAGE_ZONE_REGION_GENERATOR_VERSION {
            self.hall_hotels()
        } else {
            &[]
        };
        self.parking
            .by_chunk
            .values()
            .flatten()
            .copied()
            .chain(hotels.iter().flat_map(|hotel| hotel.occupied_court()))
    }
    pub fn yard_parking(&self, yard: super::FrontageYard) -> Vec<ParkingBay> {
        YardParking::fit(yard).map_or_else(Vec::new, |court| court.bays(self.seed))
    }
    pub fn parking_pavement_at(&self, point: Point) -> bool {
        self.parking.paved.contains(&point)
    }

    pub fn residential_drive_at(&self, point: Point) -> Option<ResidentialDrive> {
        self.parking.residential.get(&point).copied()
    }
}
