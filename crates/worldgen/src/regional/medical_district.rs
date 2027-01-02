//! Reserve an inpatient campus along a real regional approach before subdividing the land.
mod approaches;
mod aprons;
mod emergency;
mod exam;
mod public_parking;
mod transfer;
pub use emergency::{
    MedicalEmergencyBay, MedicalEmergencyCourt, MedicalEmergencyRect, MedicalEmergencySurface,
};
pub use exam::{
    MedicalExamConsultation, MedicalExamFixture, MedicalExamFixtureKind, MedicalExamPrivacy,
    MedicalExamWallFixture, MedicalExamWallFixtureKind, MedicalExamWorkgroup,
};
pub use public_parking::{MedicalParking, MedicalParkingIsland, MedicalParkingIslandKind};
pub use transfer::{MedicalStretcherAction, MedicalStretcherStep, MedicalStretcherTransfer};

use super::{
    HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION, HospitalAdmission, RegionalWorld,
    distance_squared, hospital,
};
use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, PropRole, Terrain, Tile,
    furnishing::{
        SupplyFamily,
        service_landing::{self, ServiceLanding, ServiceLandingKind},
    },
    region::{LandUse, RoadClass, Settlement, SettlementKind},
    sample,
    storeys::{FloorCellKind, StoreyPosition},
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

const SITE: u64 = 0x385c_250e_7075_27a1;
const HALF: i32 = 39;
const FRONT: i32 = -2;
const BACK: i32 = 101;
const CURB_REACH: i32 = 80;
const CAMPUS_MARGIN: i32 = CURB_REACH + 40;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalApproach {
    pub door: Point,
    /// Cardinal walking order from a classified road tile to the exterior door, inclusive.
    pub points: Vec<Point>,
    pub receiving: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct MedicalCampus {
    pub entrance: Point,
    pub inward: [i32; 2],
    pub serving_settlement: u32,
    pub road_link: [u32; 2],
    pub road_class: RoadClass,
    pub approaches: Vec<MedicalApproach>,
    pub parking: Option<MedicalParking>,
    pub emergency: Option<MedicalEmergencyCourt>,
    pub(super) lift: Option<hospital::HospitalLift>,
    exams: Vec<MedicalExamWorkgroup>,
    admissions: Vec<HospitalAdmission>,
    #[serde(skip)]
    service_landing: OnceLock<Option<ServiceLanding>>,
    plan: BuildingPlan,
    /// Inclusive grounds reserved with the building; the approaches can extend to a distant curb.
    bounds: [Point; 2],
    paved: BTreeSet<Point>,
    approach_lawn: BTreeSet<Point>,
    chunks: BTreeSet<ChunkCoord>,
    obstructions: BTreeSet<Point>,
}

impl MedicalCampus {
    pub fn building(&self) -> &BuildingPlan {
        &self.plan
    }

    pub fn lift(&self) -> Option<&hospital::HospitalLift> {
        self.lift.as_ref()
    }

    pub(crate) fn service_landing(
        &self,
        is_medical_reserve: impl Fn(Point) -> bool,
    ) -> Option<&ServiceLanding> {
        self.service_landing
            .get_or_init(|| {
                self.approaches
                    .iter()
                    .filter(|approach| approach.receiving)
                    .find_map(|approach| {
                        let outside = *approach.points.iter().rev().nth(1)?;
                        service_landing::fit(
                            &self.plan,
                            ServiceLandingKind::MedicalReceiving,
                            approach.door,
                            outside,
                            |slot| slot.role == PropRole::Shelf && is_medical_reserve(slot.point),
                        )
                    })
            })
            .as_ref()
    }

    pub(super) fn building_mut(&mut self) -> &mut BuildingPlan {
        &mut self.plan
    }

    pub(super) fn grade_cell(&self, p: Point) -> Option<FloorCellKind> {
        self.plan.resolved_storeys.as_ref()?.floor(0)?.cell(p)
    }

    pub(super) fn has_storey_in(&self, coord: ChunkCoord) -> bool {
        self.chunks.contains(&coord)
    }

    pub(super) fn blocks_ground(&self, p: Point) -> bool {
        self.obstructions.contains(&p) || self.lift().is_some_and(|lift| lift.contains(p))
    }

    fn parking_island_at(&self, p: Point) -> Option<&MedicalParkingIsland> {
        self.parking
            .as_ref()?
            .islands
            .iter()
            .find(|island| island.contains(p))
    }

    pub(super) fn tile(&self, p: Point, elevation_m: u16) -> Tile {
        let (terrain, feature) = match self.grade_cell(p) {
            Some(FloorCellKind::Wall | FloorCellKind::Opening) => {
                (Terrain::Floor, Some(Feature::Wall))
            }
            Some(FloorCellKind::Door) => (Terrain::Floor, Some(Feature::Door)),
            Some(FloorCellKind::Room(_)) => (Terrain::Floor, None),
            None if self.emergency.as_ref().is_some_and(|court| {
                court.surface_at(p) == Some(MedicalEmergencySurface::CanopyPost)
            }) =>
            {
                (Terrain::Rock, None)
            }
            None if self
                .emergency
                .as_ref()
                .is_some_and(|court| court.parked_vehicle_at(p)) =>
            {
                (Terrain::Pavement, Some(Feature::ParkedVehicle))
            }
            None if self.paved.contains(&p) => (Terrain::Pavement, None),
            None if self.parking_island_at(p).is_some() => (Terrain::Rock, None),
            None => (Terrain::Grass, None),
        };
        Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        }
    }

    pub(super) fn near_chunk(&self, coord: ChunkCoord) -> bool {
        let [a, b] = self.bounds;
        let margin = CAMPUS_MARGIN;
        let p = coord.origin();
        let end = super::end_of_chunk(p);
        p.x <= b.x + margin && p.y <= b.y + margin && end.x > a.x - margin && end.y > a.y - margin
    }

    fn contains(&self, p: Point) -> bool {
        let [a, b] = self.bounds;
        if a.x <= p.x && p.x <= b.x && a.y <= p.y && p.y <= b.y {
            return true;
        }
        // Tile queries on the rest of the region never search the walk network.
        let margin = CAMPUS_MARGIN;
        (a.x - margin..=b.x + margin).contains(&p.x)
            && (a.y - margin..=b.y + margin).contains(&p.y)
            && (self.paved.contains(&p) || self.approach_lawn.contains(&p))
    }
}

#[derive(Clone, Copy)]
struct Site {
    entrance: Point,
    inward: [i32; 2],
}

impl Site {
    fn at(self, side: i32, depth: i32) -> Point {
        let [x, y] = self.inward;
        Point::new(
            self.entrance.x + x * depth + y * side,
            self.entrance.y + y * depth - x * side,
        )
    }

    fn area(self) -> impl Iterator<Item = Point> {
        (FRONT..=BACK).flat_map(move |depth| (-HALF..=HALF).map(move |x| self.at(x, depth)))
    }

    fn bounds(self) -> [Point; 2] {
        let a = self.at(-HALF, FRONT);
        let b = self.at(HALF, BACK);
        [
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x), a.y.max(b.y)),
        ]
    }
}

type Reserves = BTreeMap<StoreyPosition, SupplyFamily>;

impl RegionalWorld {
    pub fn medical_campuses(&self) -> &[MedicalCampus] {
        &self.medical_campuses
    }

    /// The signed grade admissions rooms in a regional inpatient campus.
    pub fn hospital_admissions(&self, campus: Point) -> &[HospitalAdmission] {
        self.medical_campuses()
            .iter()
            .find(|site| site.entrance == campus)
            .map_or(&[], |site| site.admissions.as_slice())
    }

    pub fn medical_exam_workgroups(&self, campus_entrance: Point) -> &[MedicalExamWorkgroup] {
        self.medical_campuses()
            .iter()
            .find(|campus| campus.entrance == campus_entrance)
            .map_or(&[], |campus| campus.exams.as_slice())
    }

    pub fn medical_exam_privacy_edges(
        &self,
        campus_entrance: Point,
        level: i8,
    ) -> impl Iterator<Item = [Point; 2]> + '_ {
        self.medical_exam_workgroups(campus_entrance)
            .iter()
            .filter(move |group| group.room.level == level)
            .filter_map(|group| group.privacy.as_ref())
            .flat_map(|screen| screen.edges.iter().map(|pair| pair.map(|end| end.point)))
    }

    pub fn medical_exam_fixture_at(&self, at: StoreyPosition) -> Option<&MedicalExamFixture> {
        self.medical_campuses()
            .iter()
            .flat_map(|campus| &campus.exams)
            .flat_map(MedicalExamWorkgroup::fixtures)
            .find(|fixture| fixture.at == at)
    }

    pub(super) fn fit_medical_exam_workgroups(&mut self) {
        let partitions = self.version() >= super::CLINICAL_PRIVACY_REGION_GENERATOR_VERSION;
        for campus in &mut self.medical_campuses {
            campus.exams = exam::fit(campus, partitions);
        }
    }

    pub(super) fn medical_campus_at(&self, p: Point) -> Option<&MedicalCampus> {
        self.medical_campuses.iter().find(|s| s.contains(p))
    }

    pub fn medical_parking_island_at(&self, p: Point) -> Option<&MedicalParkingIsland> {
        self.medical_campus_at(p)?.parking_island_at(p)
    }

    /// The origin chunk owns the entire fitted island, including seam crossings.
    pub fn medical_parking_islands_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &MedicalParkingIsland> {
        self.medical_campuses()
            .iter()
            .filter_map(|campus| campus.parking.as_ref())
            .flat_map(|court| &court.islands)
            .filter(move |island| island.origin.chunk() == coord)
    }

    /// Calls at the road mouth still describe the original classified road.
    pub fn medical_emergency_surface_at(&self, p: Point) -> Option<MedicalEmergencySurface> {
        self.medical_campuses
            .iter()
            .filter_map(|campus| campus.emergency.as_ref())
            .find_map(|court| court.surface_at(p))
    }

    /// The aisle origin owns the court and all of its signed attachments.
    pub fn medical_emergency_courts_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &MedicalEmergencyCourt> {
        self.medical_campuses
            .iter()
            .filter_map(|campus| campus.emergency.as_ref())
            .filter(move |court| court.aisle.origin.chunk() == coord)
    }

    pub fn medical_stretcher_transfer_at(
        &self,
        campus_entrance: Point,
    ) -> Option<&MedicalStretcherTransfer> {
        self.medical_campuses()
            .iter()
            .find(|campus| campus.entrance == campus_entrance)?
            .emergency
            .as_ref()?
            .transfer
            .as_ref()
    }

    pub(super) fn reserve_medical_district(&mut self) {
        if let Some((mut campus, reserves)) = select(self) {
            if let Some(court) = public_parking::fit(self, &campus) {
                campus.paved.extend(court.asphalt.iter().copied());
                campus.paved.extend(
                    court
                        .walk_to_entrance
                        .iter()
                        .copied()
                        .filter(|p| *p != campus.entrance),
                );
                campus.parking = Some(court);
            }
            campus.paved.extend(aprons::fit(self, &campus));
            campus.approach_lawn = approaches::lawn(self, &campus);
            if self.version >= super::MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION
                && let Some(court) = &campus.parking
            {
                let islands = public_parking::fit_islands(self, &campus, court);
                campus
                    .obstructions
                    .extend(islands.iter().flat_map(MedicalParkingIsland::cells));
                if let Some(parking) = campus.parking.as_mut() {
                    parking.islands = islands;
                }
            }
            if self.version >= super::MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION
                && let Some(mut court) = emergency::fit(self, &campus)
            {
                campus
                    .paved
                    .extend(court.surfaces().filter_map(|(p, surface)| {
                        (surface != MedicalEmergencySurface::RoadMouth).then_some(p)
                    }));
                campus.obstructions.extend(court.canopy_posts);
                if self.version >= super::MEDICAL_STRETCHER_REGION_GENERATOR_VERSION
                    && let Some(route) = transfer::fit(self, &campus, &court)
                {
                    campus.paved.extend(route.new_pavement().iter().copied());
                    court.attach_transfer(route);
                }
                campus.emergency = Some(court);
                campus.approach_lawn = approaches::lawn(self, &campus);
            }
            self.medical_campuses.push(campus);
            self.clinical_reserves.extend(reserves);
        }
    }
}

fn select(world: &RegionalWorld) -> Option<(MedicalCampus, Reserves)> {
    let mut best = None;
    let mut fitted = 0;
    let mut anchors: Vec<_> = world
        .atlas
        .settlements()
        .iter()
        .copied()
        .filter(|a| a.kind >= SettlementKind::Regional)
        .collect();
    anchors.sort_unstable_by_key(|a| {
        (
            Reverse(a.kind),
            sample(world.seed, SITE, a.center.x, a.center.y),
            a.id,
        )
    });
    for anchor in anchors {
        let mut links: Vec<_> = world
            .atlas
            .roads()
            .iter()
            .filter(|r| {
                r.class >= RoadClass::Collector && (r.from == anchor.id || r.to == anchor.id)
            })
            .map(|r| (r.class, if r.from == anchor.id { r.to } else { r.from }))
            .collect();
        links.sort_unstable_by_key(|&(class, other)| {
            (
                Reverse(class),
                sample(world.seed, SITE, anchor.id as i32, other as i32),
                other,
            )
        });
        for (class, other) in links {
            let limit = 2 * (anchor.radius + 1_100) as usize;
            let road = world.stitched.as_ref()?.route(anchor.id, other, limit)?;
            let mut positions: Vec<_> = (16..road.len().saturating_sub(16))
                .step_by(67)
                .filter(|&i| {
                    ((i64::from(anchor.radius + 65)).pow(2)
                        ..=(i64::from(anchor.radius + 950)).pow(2))
                        .contains(&distance_squared(anchor.center, road[i]))
                })
                .collect();
            positions
                .sort_unstable_by_key(|&i| (sample(world.seed, SITE, road[i].x, road[i].y), i));
            use rayon::prelude::*;
            let per_pos: Vec<Vec<(usize, (MedicalCampus, Reserves))>> = positions
                .par_iter()
                .map(|&i| {
                    let mut found = Vec::new();
                    let axis = if road[i - 12].x.abs_diff(road[i + 12].x)
                        >= road[i - 12].y.abs_diff(road[i + 12].y)
                    {
                        [0, 1]
                    } else {
                        [1, 0]
                    };
                    let roll = sample(world.seed, SITE.rotate_left(21), road[i].x, road[i].y);
                    let sign = if roll & 1 == 0 { 1 } else { -1 };
                    for inward in [axis.map(|a| a * sign), axis.map(|a| -a * sign)] {
                        let at = Site {
                            entrance: road[i],
                            inward,
                        };
                        let setback = 18 + ((roll >> 1) % 24) as i32;
                        let Some(first_land) = (1..=24)
                            .find(|&n| !world.road_link_covers(anchor.id, other, at.at(0, n)))
                        else {
                            continue;
                        };
                        let end_frontage = Site {
                            entrance: at.at(0, first_land - 1 + setback),
                            inward,
                        };
                        let middle = at.at(0, first_land - 1 + setback + HALF);
                        let side_frontage = |side| {
                            let along = [inward[1] * side, -inward[0] * side];
                            (
                                Site {
                                    entrance: Point::new(
                                        middle.x - 46 * along[0],
                                        middle.y - 46 * along[1],
                                    ),
                                    inward: along,
                                },
                                [(side * HALF, FRONT), (side * HALF, 36), (side * HALF, 94)],
                                [side, 0],
                            )
                        };
                        for (site, taps, outward) in [
                            side_frontage(1),
                            side_frontage(-1),
                            (
                                end_frontage,
                                [(0, FRONT), (-HALF + 1, FRONT), (HALF - 1, FRONT)],
                                [0, -1],
                            ),
                        ] {
                            if let Some(result) =
                                fit(world, anchor, other, class, site, taps, outward)
                                && road[..=i].iter().all(|&p| {
                                    matches!(world.tile(p).terrain, Terrain::Road | Terrain::Bridge)
                                })
                            {
                                let error: usize = result
                                    .0
                                    .approaches
                                    .iter()
                                    .map(|a| {
                                        let steps = a.points.len() - 2;
                                        28usize.saturating_sub(steps) + steps.saturating_sub(124)
                                    })
                                    .sum();
                                found.push((error, result));
                                if error == 0 {
                                    return found;
                                }
                            }
                        }
                    }
                    found
                })
                .collect();
            for group in per_pos {
                for (error, result) in group {
                    if error == 0 {
                        return Some(result);
                    }
                    if best.as_ref().is_none_or(|(prior, _)| error < *prior) {
                        best = Some((error, result));
                    }
                    fitted += 1;
                    if fitted == 6 {
                        return best.map(|(_, site)| site);
                    }
                }
            }
        }
    }
    best.map(|(_, site)| site)
}

fn buildable(world: &RegionalWorld, p: Point) -> Option<u16> {
    let s = world.atlas.sample(p)?;
    if s.settlement.is_some()
        || !matches!(s.land_use, LandUse::Pasture | LandUse::Cropland)
        || !world.atlas.is_dry_ground(p)
        || world.site_tile(p, s.elevation_m).is_some()
        || world
            .farmsteads
            .as_ref()
            .is_some_and(|f| f.tile(p).is_some())
    {
        return None;
    }
    let tile = world.compose(p, s, None);
    (tile.feature.is_none() && matches!(tile.terrain, Terrain::Grass | Terrain::Field))
        .then_some(s.elevation_m)
}

fn fit(
    world: &RegionalWorld,
    anchor: Settlement,
    other: u32,
    class: RoadClass,
    site: Site,
    taps: [(i32, i32); 3],
    outward: [i32; 2],
) -> Option<(MedicalCampus, Reserves)> {
    let (mut low, mut high) = (u16::MAX, 0);
    // Reject unusable land before the exact scan of every retained square.
    for p in [
        site.at(-HALF, FRONT),
        site.at(HALF, FRONT),
        site.at(-HALF, BACK),
        site.at(HALF, BACK),
        site.at(0, 50),
    ]
    .into_iter()
    .chain(site.area())
    {
        let z = buildable(world, p)?;
        low = low.min(z);
        high = high.max(z);
        if high - low > 6 {
            return None;
        }
    }
    let link = [anchor.id, other];
    let mut entries = Vec::new();
    for (x, y) in taps {
        // Trace outward from each frontage tap; only a tile of this specific
        // mapped link can be a curb. Other unbuilt ground must pass the same screen as the site.
        let mut strip = Vec::new();
        let mut prior_height: Option<u16> = None;
        for d in 0..=CURB_REACH {
            let p = site.at(x + d * outward[0], y + d * outward[1]);
            let Some(ground) = world.atlas.sample(p) else {
                break;
            };
            if prior_height.is_some_and(|z| z.abs_diff(ground.elevation_m) > 1) {
                break;
            }
            prior_height = Some(ground.elevation_m);
            if world.road_link_covers(link[0], link[1], p)
                && world.tile(p).terrain == Terrain::Road
                && world.atlas.is_dry_ground(p)
            {
                strip.push(p);
                strip.reverse();
                entries.push(strip);
                break;
            }
            if buildable(world, p).is_none() {
                break;
            }
            strip.push(p);
        }
    }
    if entries.len() < 2 {
        return None;
    }
    let (plan, reserves, admissions) = hospital::campus::build(
        world.seed,
        site.entrance,
        site.inward,
        world.version() >= HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION,
    );
    let floors = plan.resolved_storeys.as_ref()?;
    let grade = floors.floor(0)?;
    let mut min = Point::new(i32::MAX, i32::MAX);
    let mut max = Point::new(i32::MIN, i32::MIN);
    let mut rooms = 0;
    for cell in &grade.cells {
        if matches!(cell.kind, FloorCellKind::Room(_)) {
            min.x = min.x.min(cell.point.x);
            min.y = min.y.min(cell.point.y);
            max.x = max.x.max(cell.point.x);
            max.y = max.y.max(cell.point.y);
            rooms += 1;
        }
    }
    if rooms < 4_190 {
        return None;
    }
    let w = max.x - min.x + 1;
    let h = max.y - min.y + 1;
    if w.min(h) < 70 || w.max(h) < 94 {
        return None;
    }
    let (approaches, mut paved) = approaches::fit(site, grade, &entries)?;
    // Give the paths clear shoulders, including the receiving walk. Check new
    // land beyond the reserved lawn before extending pavement to a road edge.
    let shoulders: Vec<_> = paved
        .iter()
        .flat_map(|&p| approaches::adjacent(p))
        .filter(|&p| grade.cell(p).is_none() && buildable(world, p).is_some())
        .collect();
    paved.extend(shoulders);
    let obstructions = grade
        .props
        .iter()
        .map(|p| p.point)
        .chain(
            grade
                .cells
                .iter()
                .filter(|c| c.kind == FloorCellKind::Opening)
                .map(|c| c.point),
        )
        .collect();
    let chunks = floors
        .floors
        .iter()
        .flat_map(|f| f.cells.iter().map(|c| c.point.chunk()))
        .collect();
    let campus = MedicalCampus {
        entrance: site.entrance,
        inward: site.inward,
        serving_settlement: anchor.id,
        road_link: link,
        road_class: class,
        approaches,
        parking: None,
        emergency: None,
        lift: None,
        exams: Vec::new(),
        admissions,
        service_landing: OnceLock::new(),
        plan,
        bounds: site.bounds(),
        paved,
        approach_lawn: BTreeSet::new(),
        chunks,
        obstructions,
    };
    Some((campus, reserves))
}
