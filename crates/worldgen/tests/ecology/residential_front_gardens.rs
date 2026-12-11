use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, Point, Terrain,
    region::MoistureRegime,
    regional::{
        CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION, FrontGardenStyle,
        RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION, RegionalWorld, TractParcelKind,
        TractTile,
    },
    storeys::FloorCellKind,
};

fn within(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}

#[test]
fn front_gardens_use_finished_setbacks_with_a_clear_lawn_border() {
    let mut headings = BTreeSet::new();
    let mut styles = BTreeSet::new();
    let mut plant_kinds = BTreeSet::new();
    let mut crossing = false;
    let mut beside_occupied_drive = false;
    let mut ordinary_extension = false;
    let mut district_bed = false;
    for (seed, capture_home) in [
        (42, Point::new(78876, 118415)),
        (20261117, Point::new(-33474, -74797)),
        (99173, Point::new(115501, -26235)),
    ] {
        let old =
            RegionalWorld::with_version(seed, CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION)
                .unwrap();
        assert_eq!(old.settlement_tracts(), world.settlement_tracts());
        assert_eq!(old.urban_districts(), world.urban_districts());
        assert!(old.residential_front_gardens().next().is_none());
        let mut cells = BTreeSet::new();
        let mut candidates = BTreeMap::new();
        let mut count = 0;
        let mut capture_fit = None;
        for bed in world.residential_front_gardens() {
            count += 1;
            let tract = world.settlement_tract_at(bed.home);
            let district = world.urban_district_at(bed.home);
            let parcels = tract
                .map(|s| &s.parcels)
                .or_else(|| district.map(|s| &s.parcels))
                .unwrap();
            let home = parcels.iter().find(|parcel| parcel.id == bed.home).unwrap();
            let surface = |p| {
                tract
                    .and_then(|site| site.tile(p))
                    .or_else(|| district.and_then(|site| site.tile(p)))
            };
            let drive = tract
                .into_iter()
                .flat_map(|site| site.residential_drives())
                .find(|drive| drive.bay.site == bed.home);
            assert_eq!(home.kind, TractParcelKind::Home);
            assert_eq!(home.forward, bed.forward);
            assert!(home.compact_family().is_some());
            let plan = home.plan().unwrap();
            assert_eq!(plan.kind, BuildingKind::House);
            assert_eq!(plan.door, home.id);
            let grade = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(grade.cell(home.id), Some(FloorCellKind::Door));
            let [dx, dy] = bed.forward;
            let side = |p: Point| (p.x - home.id.x) * dy - (p.y - home.id.y) * dx;
            let depth = |p: Point| (p.x - home.id.x) * dx + (p.y - home.id.y) * dy;
            let at = |s: i32, n: i32| {
                Point::new(home.id.x + s * dy + n * dx, home.id.y - s * dx + n * dy)
            };
            let near = side(bed.cells[0].point);
            let front = depth(bed.cells[0].point);
            let far = side(bed.cells.last().unwrap().point);
            let back = depth(bed.cells.last().unwrap().point);
            let width = far - near + 1;
            let rows = back - front + 1;
            assert!((3..=6).contains(&width) && (1..=2).contains(&rows));
            assert!(rows == 2 || width <= 5);
            assert_eq!(bed.cells.len(), (width * rows) as usize);
            assert!(
                grade.cells.iter().all(|cell| depth(cell.point) >= back + 2),
                "one clear row before the facade"
            );
            let mut elevation = (u16::MAX, u16::MIN);
            let mut plants = BTreeMap::new();
            for (index, cell) in bed.cells.iter().enumerate() {
                assert_eq!(
                    cell.point,
                    at(near + index as i32 % width, front + index as i32 / width)
                );
                assert!(cells.insert(cell.point));
                assert_eq!(
                    world.residential_front_garden_at(cell.point),
                    Some((bed, cell))
                );
                assert!(old.residential_front_garden_at(cell.point).is_none());
                assert_eq!(world.building_id_at(cell.point), None);
                if let Some(plant) = cell.plant {
                    plant_kinds.insert(plant);
                    *plants.entry(plant).or_insert(0) += 1;
                }
                let land = world.atlas().sample(cell.point).unwrap();
                assert!(!land.water);
                let h = land.elevation_m;
                elevation = (elevation.0.min(h), elevation.1.max(h));
                crossing |= cell.point.chunk() != bed.cells[0].point.chunk();
            }
            assert!(elevation.1 - elevation.0 <= 1);
            assert!(plants.len() >= 2);
            for y in front - 1..=back + 1 {
                for x in near - 1..=far + 1 {
                    let p = at(x, y);
                    assert_eq!(
                        parcels.iter().find(|plot| within(p, plot.min, plot.max)),
                        Some(home)
                    );
                    assert_eq!(surface(p), Some(TractTile::Lawn));
                    assert!(!home.residential_walk_contains(p));
                    assert!(world.residential_drive_at(p).is_none());
                    assert!(!world.parking_pavement_at(p));
                    assert!(!world.ground_detail_blocks_at(p));
                    let tile = world.tile(p);
                    assert_eq!((tile.terrain, tile.feature), (Terrain::Grass, None));
                    assert_eq!(tile, old.tile(p));
                }
            }
            for door in grade
                .cells
                .iter()
                .filter(|cell| cell.kind == FloorCellKind::Door)
            {
                for [x, y] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                    let outside = Point::new(door.point.x + x, door.point.y + y);
                    if grade.cell(outside).is_none() {
                        assert!(world.residential_front_garden_at(outside).is_none());
                        let next = Point::new(outside.x + x, outside.y + y);
                        assert!(world.residential_front_garden_at(next).is_none());
                    }
                }
            }
            let climate = world.atlas().climate_at(bed.home).unwrap();
            assert_eq!(
                bed.style == FrontGardenStyle::Dry,
                climate.regime == MoistureRegime::Dry
            );
            headings.insert(bed.forward);
            styles.insert(bed.style);
            let occupied = drive.is_some_and(|d| d.bay.vehicle.is_some());
            beside_occupied_drive |= occupied;
            ordinary_extension |= home.donor.is_none();
            district_bed |= district.is_some();
            if bed.home == capture_home {
                capture_fit = Some((bed, width, rows, drive));
            }
            candidates
                .entry((bed.style, district.is_some(), occupied))
                .or_insert_with(|| {
                    (
                        bed.home,
                        bed.forward,
                        bed.cells[0].point,
                        width,
                        rows,
                        plants,
                        drive.map(|d| d.bay.center),
                    )
                });
        }
        eprintln!("seed {seed}: {count} gardens");
        if let Some((bed, width, rows, drive)) = capture_fit {
            eprintln!("capture {capture_home:?} span={width}x{rows} drive={drive:?} bed={bed:?}");
        } else {
            eprintln!("capture {capture_home:?} does not fit");
        }
        for ((style, district, occupied), (home, heading, origin, width, depth, plants, pad)) in
            candidates
        {
            eprintln!(
                "{style:?} district={district} parked={occupied} home={home:?} inward={heading:?} span={width}x{depth} origin={origin:?} plants={plants:?} drive={pad:?}"
            );
        }
        assert!(count >= 10);
    }
    assert_eq!(headings.len(), 4);
    assert_eq!(styles.len(), 3);
    assert_eq!(plant_kinds.len(), 3);
    assert!(crossing && beside_occupied_drive && ordinary_extension && district_bed);
}
