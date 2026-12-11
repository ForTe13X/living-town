use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingKind, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        EXPLORER_OUTFIT_REGION_GENERATOR_VERSION, NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION,
        NeighborhoodHallProgram, RegionalWorld, TractParcel,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn inside(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}

fn site_parcels(world: &RegionalWorld) -> BTreeMap<Point, (bool, &TractParcel)> {
    world
        .settlement_tracts()
        .iter()
        .flat_map(|site| {
            site.parcels
                .iter()
                .map(|parcel| (parcel.id, (false, parcel)))
        })
        .chain(world.urban_districts().iter().flat_map(|site| {
            site.parcels
                .iter()
                .map(|parcel| (parcel.id, (true, parcel)))
        }))
        .collect()
}

#[test]
fn civic_halls_fit_residual_parcels_and_keep_signed_access() {
    let mut categories = BTreeSet::new();
    let mut venues = [0, 0];
    let mut wider = 0;
    for seed in [42, 731, 21911] {
        let previous =
            RegionalWorld::with_version(seed, EXPLORER_OUTFIT_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(previous.neighborhood_halls().count(), 0);
        assert!(
            previous
                .catalogued_parking_bays()
                .eq(world.catalogued_parking_bays())
        );
        let old = site_parcels(&previous);
        let new = site_parcels(&world);
        assert!(old.keys().eq(new.keys()));
        assert!(previous.neighborhood_parks().eq(world.neighborhood_parks()));

        let mut chunks = BTreeSet::new();
        for hall in world.neighborhood_halls() {
            let (urban, prior) = old[&hall.entrance];
            let (current_urban, parcel) = new[&hall.entrance];
            assert_eq!(urban, current_urban);
            venues[usize::from(urban)] += 1;
            categories.insert(hall.program);
            assert_eq!(prior.approach, hall.approach);
            assert_eq!(prior.forward, hall.forward);
            assert_eq!(prior.min, parcel.min);
            assert_eq!(prior.max, parcel.max);
            let old_plan = prior.plan().unwrap();
            let plan = parcel.plan().unwrap();
            assert_eq!(plan.kind, BuildingKind::Civic);
            assert!(old_plan.civic_venue().is_none());
            assert_eq!(plan.id, old_plan.id);
            assert_eq!(plan.door, old_plan.door);
            assert_eq!(plan.storeys, 1);
            assert_eq!(world.tile(hall.entrance).feature, Some(Feature::Door));
            assert_eq!(world.tile(hall.approach), previous.tile(hall.approach));
            wider += usize::from(plan.tiles.len() > old_plan.tiles.len());

            for y in hall.min.y - 1..=hall.max.y {
                for x in hall.min.x - 1..=hall.max.x {
                    let point = Point::new(x, y);
                    if inside(point, hall.min, hall.max) {
                        continue;
                    }
                    assert!(inside(point, parcel.min, parcel.max));
                    assert!(world.tile(point).walkable());
                    assert!(world.building_id_at(point).is_none());
                    if previous.parking_pavement_at(point) {
                        assert_eq!(world.tile(point), previous.tile(point));
                    }
                }
            }

            let structure = plan.resolved_storeys.as_ref().unwrap();
            let floor = structure.floor(0).unwrap();
            let reachable = structure.reachable_cells(grade(hall.entrance), |_| true);
            for cell in &floor.cells {
                assert!(inside(cell.point, hall.min, hall.max));
                assert!(inside(cell.point, parcel.min, parcel.max));
                assert_eq!(world.building_id_at(cell.point), Some(plan.id));
                if !old_plan.tiles.contains(&cell.point) {
                    assert_eq!(previous.tile(cell.point).terrain, Terrain::Grass);
                    assert!(!previous.parking_pavement_at(cell.point));
                }
                let solid = floor.props.iter().any(|prop| prop.point == cell.point);
                assert_eq!(
                    reachable.contains(&grade(cell.point)),
                    cell.kind.walkable() && !solid
                );
                chunks.insert(cell.point.chunk());
            }
            for (point, kind) in [
                (hall.reception_approach, RoomKind::Reception),
                (hall.records_approach, RoomKind::Staff),
            ] {
                assert_eq!(floor.cell(point), Some(FloorCellKind::Room(kind)));
                assert!(reachable.contains(&grade(point)));
            }
            for point in [hall.reception_counter, hall.records_counter] {
                assert!(
                    floor
                        .props
                        .iter()
                        .any(|prop| prop.point == point && prop.role == PropRole::Counter)
                );
            }
            let public =
                structure.reachable_cells(grade(hall.entrance), |at| at.point == hall.entrance);
            assert!(public.contains(&grade(hall.reception_approach)));
            assert!(!public.contains(&grade(hall.records_approach)));
        }
        for (id, (_, parcel)) in new {
            if world.neighborhood_hall(id).is_none() {
                assert_eq!(parcel, old[&id].1);
            }
        }
        for coord in chunks.into_iter().rev() {
            let chunk = world.chunk(coord);
            for hall in world.neighborhood_halls() {
                if hall.entrance.chunk() == coord {
                    assert_eq!(chunk.tile(hall.entrance), Some(world.tile(hall.entrance)));
                    assert!(
                        world
                            .buildings_in_chunk(coord)
                            .iter()
                            .any(|plan| plan.id == hall.entrance)
                    );
                }
            }
        }
    }
    println!("Tract and urban hall totals {venues:?}, larger plans {wider}, types {categories:?}");
    assert!(venues.into_iter().all(|count| count > 0));
    assert!(wider > 0);
    assert!(categories.contains(&NeighborhoodHallProgram::Local));
    assert!(categories.len() >= 2);
}
