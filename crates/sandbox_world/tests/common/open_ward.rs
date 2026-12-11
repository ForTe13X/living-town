#[path = "campus_walk.rs"]
mod campus_walk;
use super::venue_walk::{adjacent, follow, route, walk};
use sandbox_world::inhabitants::Resident;
use sandbox_world::{ActionResult, Sandbox, inhabitants::Activity};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropSlot, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{DwellingPlan, FloorCellKind, FloorPlan},
};

/// Enter from the sidewalk and visit one room of each available open-ward capacity.
/// Version 47 exercises its original shared ward as an archival comparison.
pub fn rounds(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let version = region.version();
    let hospital = region
        .hospitals()
        .next()
        .expect("inpatient hospital")
        .clone();
    let floors = hospital.resolved_storeys.as_ref().unwrap();
    let entrance = hospital.door;
    let approaches = campus_walk::Approaches::find(&region, entrance);
    let street = approaches.as_ref().map_or_else(
        || {
            adjacent(entrance)
                .into_iter()
                .find(|&p| region.tile(p).terrain == Terrain::Pavement)
                .expect("public approach")
        },
        campus_walk::Approaches::start,
    );
    let mut world = Sandbox::from_region_at(region, street).unwrap();
    checkpoint("street", &world);
    let mut carried = None;
    let mut campus_report = Value::Null;
    if let Some(approaches) = &approaches {
        let (item, collection) =
            approaches.receive(&mut world, floors.floor(0).unwrap(), &mut checkpoint);
        carried = Some(item);
        campus_report = json!({"collection":collection,
            "floors":floors.floors.iter().map(campus_walk::floor_map).collect::<Vec<_>>()});
    } else {
        assert_eq!(world.interact(entrance), ActionResult::DoorOpened);
        assert!(world.step(entrance.x - street.x, entrance.y - street.y));
    }
    let wards = hospital.patient_rooms();
    let mut report = BTreeMap::new();
    let mut stairs = vec![];
    loop {
        let floor = floors.floor(world.player_level()).unwrap();
        for ward in wards.iter().filter(|w| w.entrance.level == floor.level) {
            let beds = floor.ward_beds(ward.cells[0]);
            let capacity = beds.len();
            let selected = if approaches.is_some() {
                capacity >= 6 && report.is_empty()
            } else if version == 47 {
                capacity == 2
            } else {
                matches!(capacity, 1 | 3 | 4)
            };
            if !selected || report.contains_key(&capacity) {
                continue;
            }
            walk(&mut world, floor, ward.entrance.point);
            if let Some(item) = carried.take() {
                campus_report["delivery"] =
                    campus_walk::deliver(&mut world, floor, ward, item, &mut checkpoint);
            }
            let saved = visit(&mut world, floor, ward, &beds, &mut checkpoint);
            report.insert(capacity, saved);
            pass_occupied_aisle(&mut world, floor, ward.entrance.point);
        }
        let Some(stair) = floors.stairs.iter().find(|s| s.lower.level == floor.level) else {
            if approaches.is_some() {
                checkpoint("upper-landing", &world);
                campus_report["restored_top"] = json!(campus_walk::reload_upper_landing(&world));
            }
            break;
        };
        pass_occupied_aisle(&mut world, floor, stair.lower.point);
        assert!(world.use_stairs(true));
        stairs.push((stair.lower, stair.upper));
    }
    assert!(
        !report.is_empty(),
        "no qualifying ward in seed {seed} version {version}"
    );
    let mut outcome = json!({"seed":seed,"version":version,"hospital":hospital.id,"street":street,"entrance":entrance,"stairs":stairs,"wards":report});
    if approaches.is_some() {
        outcome["campus"] = campus_report;
    }
    outcome
}

fn pass_occupied_aisle(world: &mut Sandbox, floor: &FloorPlan, goal: Point) {
    for _ in 0..160 {
        if let Some(path) = route(world, floor, goal) {
            follow(world, &path);
            return;
        }
        world.advance_inhabitants();
    }
    panic!(
        "blocked hospital route from {:?} to {goal:?}",
        world.player()
    );
}

fn visit_resting_patient(
    world: &Sandbox,
    floor: &FloorPlan,
    ward: &DwellingPlan,
    patient: &Resident,
    label: &str,
    checkpoint: &mut impl FnMut(&str, &Sandbox),
) -> Option<Value> {
    let bed = patient.patient_bed?;
    let foot = floor.clinical_bed_foot(bed.point)?;
    let mut visitor = world.restore_json(&world.to_json().unwrap()).unwrap();
    let threshold = route(&visitor, floor, ward.entrance.point)?;
    follow(&mut visitor, &threshold);
    let path = adjacent(bed.point)
        .into_iter()
        .chain(adjacent(foot))
        .filter(|p| ward.cells.binary_search(p).is_ok())
        .filter_map(|p| route(&visitor, floor, p))
        .min_by_key(Vec::len)?;
    follow(&mut visitor, &path);
    assert!(visitor.inhabitants().contains(patient));
    let at = visitor.player();
    assert_ne!(at, patient.at.point);
    let save = format!("{label}-visit-{}", patient.id);
    checkpoint(&save, &visitor);
    let supply = (label == "single").then(|| {
        let (stock_at, item, steps) = visitor
            .active_stock()
            .into_iter()
            .filter(|c| ward.cells.binary_search(&c.at.point).is_ok())
            .filter_map(|c| {
                let item = c.stacks.first()?.item;
                let steps = adjacent(c.at.point)
                    .into_iter()
                    .filter(|p| ward.cells.binary_search(p).is_ok())
                    .filter_map(|p| route(&visitor, floor, p))
                    .min_by_key(Vec::len)?;
                Some((c.at, item, steps))
            })
            .min_by_key(|(_, _, steps)| steps.len())
            .expect("stock reachable from occupied bed");
        follow(&mut visitor, &steps);
        assert!(visitor.take_item(stock_at, item));
        let back =
            route(&visitor, floor, at).expect("return from supply fixture to occupied bedside");
        follow(&mut visitor, &back);
        assert!(visitor.inhabitants().contains(patient));
        let restored = visitor.restore_json(&visitor.to_json().unwrap()).unwrap();
        assert_eq!(restored.inventory(), visitor.inventory());
        json!({"stock_at":stock_at,"item":item})
    });
    Some(
        json!({"save":save,"tick":world.inhabitant_tick(),"standing_at":at,"patient":patient.id,
        "patient_at":patient.at,"bed":bed,"door":ward.entrance,"steps":path,"supply":supply}),
    )
}

fn visit(
    world: &mut Sandbox,
    floor: &FloorPlan,
    ward: &DwellingPlan,
    beds: &[PropSlot],
    checkpoint: &mut impl FnMut(&str, &Sandbox),
) -> Value {
    let large_label;
    let label = match beds.len() {
        1 => "single",
        2 => "twin",
        3 => "triple",
        4 => "quad",
        n => {
            large_label = format!("{n}-bed");
            &large_label
        }
    };
    let mut routes = vec![];
    let mut approached = BTreeSet::new();
    let mut bed_tiles = BTreeSet::new();
    let mut heads = BTreeSet::new();
    world.advance_inhabitants();
    for (index, bed) in beds.iter().enumerate() {
        heads.insert(bed.point);
        let foot = floor.clinical_bed_foot(bed.point).expect("complete bed");
        assert!(bed_tiles.insert(bed.point) && bed_tiles.insert(foot));
        for occupied in [bed.point, foot] {
            assert!(!world.is_walkable(occupied));
            assert!(route(world, floor, occupied).is_none());
        }
        pass_occupied_aisle(world, floor, ward.entrance.point);
        let from = world.player();
        let mut approach = None;
        // The bedside belongs to the patient. If a resident is crossing the
        // aisle, let their normal schedule run and try another free side.
        for _ in 0..48 {
            approach = adjacent(bed.point)
                .into_iter()
                .chain(adjacent(foot))
                .filter(|p| {
                    ward.cells.binary_search(p).is_ok()
                        && !approached.contains(p)
                        && floor.cell(*p) == Some(FloorCellKind::Room(RoomKind::Ward))
                        && world.is_walkable(*p)
                })
                .filter_map(|p| Some((p, route(world, floor, p)?)))
                .min_by_key(|(p, r)| (r.len(), *p));
            if approach.is_some() {
                break;
            }
            world.advance_inhabitants();
        }
        let (stand, path) = approach.unwrap_or_else(|| {
            panic!(
                "no free bedside for {label} bed {:?} in seed {}",
                bed.point,
                world.seed()
            )
        });
        follow(world, &path);
        assert_eq!(world.player(), stand);
        assert_eq!(world.occupied_patient_room(), Some(ward));
        assert!(approached.insert(stand));
        let name = format!("{label}-bed-{}", index + 1);
        checkpoint(&name, world);
        routes.push(json!({"save":name,"head":bed.point,"foot":foot,"facing":bed.facing,"from":from,"stand":stand,"steps":path}));
    }
    // Observe from the shared aisle. A participant standing on the only
    // working side would prevent the corresponding patient from returning.
    let observer = ward
        .cells
        .iter()
        .copied()
        .filter(|p| world.is_walkable(*p) && bed_tiles.iter().all(|b| !adjacent(*b).contains(p)))
        .filter_map(|p| Some((p, route(world, floor, p)?)))
        .min_by_key(|(p, _)| {
            (
                p.x.abs_diff(ward.entrance.point.x) + p.y.abs_diff(ward.entrance.point.y),
                *p,
            )
        })
        .expect("clear common aisle");
    follow(world, &observer.1);
    let mut assignment = BTreeMap::new();
    let mut rested = BTreeSet::new();
    let mut snapshots = BTreeMap::new();
    let mut visits = BTreeMap::new();
    let mut resumed = None;
    let start = world.inhabitant_tick();
    for elapsed in 0..160 {
        if elapsed == 80 {
            let bytes = world.to_json().unwrap();
            let restored = Sandbox::from_json(&bytes).unwrap();
            assert_eq!(restored.to_json().unwrap(), bytes);
            checkpoint(&format!("{label}-midround"), world);
            resumed = Some(restored);
        }
        world.advance_inhabitants();
        let patients = world.inhabitants();
        if let Some(replay) = &mut resumed {
            replay.advance_inhabitants();
            assert_eq!(patients, replay.inhabitants());
            assert_eq!(world.inhabitant_tick(), replay.inhabitant_tick());
        }
        assert_eq!(patients.len(), beds.len());
        let mut positions = BTreeSet::new();
        let mut current = BTreeMap::new();
        for patient in &patients {
            assert_eq!(patient.occupation, "Patient");
            let bed = patient.patient_bed.expect("assigned bed");
            assert_eq!(bed.level, floor.level);
            assert!(heads.contains(&bed.point) && positions.insert(patient.at.point));
            assert!(
                ward.cells.binary_search(&patient.at.point).is_ok()
                    && !bed_tiles.contains(&patient.at.point)
            );
            current.insert(patient.id, bed.point);
            if patient.activity == Activity::Resting {
                assert!(adjacent(bed.point).contains(&patient.at.point));
                rested.insert(patient.id);
                if !visits.contains_key(&patient.id)
                    && let Some(visit) =
                        visit_resting_patient(world, floor, ward, patient, label, checkpoint)
                {
                    visits.insert(patient.id, visit);
                }
            }
        }
        assert_eq!(current.values().copied().collect::<BTreeSet<_>>(), heads);
        if elapsed == 0 {
            assignment = current;
        } else {
            assert_eq!(assignment, current);
        }
        for (suffix, activity) in [("rest", Activity::Resting), ("walking", Activity::Walking)] {
            if !snapshots.contains_key(suffix) && patients.iter().any(|p| p.activity == activity) {
                let name = format!("{label}-{suffix}");
                checkpoint(&name, world);
                snapshots.insert(
                    suffix,
                    json!({"save":name,"tick":world.inhabitant_tick(),"people":patients}),
                );
            }
        }
    }
    assert_eq!(
        rested.len(),
        beds.len(),
        "patients reaching their individual bed in {label}"
    );
    assert_eq!(
        visits.len(),
        beds.len(),
        "visitor can reach every occupied bed in {label}"
    );
    assert_eq!(snapshots.len(), 2);
    assert_eq!(
        world.to_json().unwrap(),
        resumed.unwrap().to_json().unwrap()
    );
    let fittings: Vec<_> = floor
        .props
        .iter()
        .filter(|slot| ward.cells.binary_search(&slot.point).is_ok())
        .map(|slot| json!({"point":slot.point,"role":format!("{:?}",slot.role)}))
        .collect();
    json!({"level":floor.level,"entrance":ward.entrance,"area":ward.cells.len(),"observer":observer.0,
        "floor_cells":ward.cells,"fittings":fittings,
        "beds":routes,"occupied_bed_visits":visits,"assignment":assignment,"rested_ids":rested,"first_tick":start,"ticks":160,"cold_replay_ticks":80,"snapshots":snapshots})
}
