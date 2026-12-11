use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    region::LandUse,
    regional::{
        FARM_WORK_COURT_REGION_GENERATOR_VERSION as VERSION, FarmWorkCourt, FarmWorkCourtKind,
        FarmWorkCourtZone, FarmsteadSite, PrimaryCrop, RegionalWorld,
    },
};

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn work_access(
    world: &RegionalWorld,
    farm: FarmsteadSite,
    court: &FarmWorkCourt,
) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([farm.access]);
    let mut queue = VecDeque::from([farm.access]);
    let contained =
        |p: Point| p.x.abs_diff(farm.access.x) <= 21 && p.y.abs_diff(farm.access.y) <= 21;
    while let Some(point) = queue.pop_front() {
        for next in (0..4).map(|facing| step(point, facing)) {
            if contained(next)
                && matches!(world.tile(next).terrain, Terrain::Road | Terrain::Pavement)
                && world.tile(next).walkable()
                && !world.ground_detail_blocks_at(next)
                && seen.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    let court_cells: BTreeSet<_> = court.cells().map(|(point, _)| point).collect();
    assert!(court_cells.difference(&seen).eq([&court.bench]));
    seen
}

fn assert_court(
    old: &RegionalWorld,
    world: &RegionalWorld,
    site: FarmsteadSite,
    court: &FarmWorkCourt,
) {
    assert_eq!(court.farm, site.id);
    assert_eq!(world.farm_work_court(site.id), Some(court));
    assert!(old.farm_work_court(site.id).is_none());
    assert_eq!(step(court.bench, court.facing), court.stand);
    assert_eq!(step(court.join, court.facing), court.apron);
    assert_eq!(court.zone_at(court.join), Some(FarmWorkCourtZone::Branch));
    assert_eq!(
        court.zone_at(court.stand),
        Some(FarmWorkCourtZone::Handling)
    );
    assert_eq!(court.zone_at(court.bench), Some(FarmWorkCourtZone::Bench));
    assert!(court.zone_at(court.apron).is_none());
    assert_eq!(old.tile(court.apron), world.tile(court.apron));
    assert_eq!(world.tile(court.apron).terrain, Terrain::Pavement);
    assert!(world.atlas().county_road(site.access));
    assert_eq!(world.tile(site.yard), old.tile(site.yard));
    let cells: Vec<_> = court.cells().collect();
    assert_eq!(
        cells.len(),
        usize::from(court.width) * usize::from(court.depth)
    );
    assert_eq!(
        cells.iter().map(|&(p, _)| p).collect::<BTreeSet<_>>().len(),
        cells.len()
    );
    let lane_neighbor = step(court.join, (court.facing + 3) % 4);
    assert_eq!(
        court.zone_at(lane_neighbor),
        Some(FarmWorkCourtZone::Branch)
    );
    assert_eq!(
        world.tile(step(lane_neighbor, court.facing)).terrain,
        Terrain::Pavement
    );
    assert_eq!(
        world.tile(step(lane_neighbor, court.facing)),
        old.tile(step(lane_neighbor, court.facing))
    );
    let mut grades = Vec::with_capacity(cells.len() + 1);
    grades.push(world.atlas().sample(court.apron).unwrap().elevation_m);
    for (point, zone) in cells {
        let before = old.tile(point);
        let actual = world.tile(point);
        assert_eq!(world.farm_work_court_at(point), Some(court));
        assert!(old.farm_work_court_at(point).is_none());
        assert_eq!(actual.terrain, Terrain::Pavement);
        assert_eq!(actual.feature, None);
        assert_eq!(actual.elevation, before.elevation);
        assert!(matches!(before.terrain, Terrain::Field | Terrain::Grass));
        assert!(!old.ground_detail_blocks_at(point));
        assert_eq!(
            world.ground_detail_blocks_at(point),
            zone == FarmWorkCourtZone::Bench
        );
        assert!(world.farm_garden_cell(point).is_none());
        assert!(point.x.abs_diff(site.shed.x) + point.y.abs_diff(site.shed.y) <= 18);
        let sample = world.atlas().sample(point).unwrap();
        assert!(!sample.water && sample.settlement.is_none());
        assert!(matches!(
            sample.land_use,
            LandUse::Pasture | LandUse::Cropland
        ));
        assert!(!world.atlas().county_road(point));
        grades.push(sample.elevation_m);
    }
    assert!(
        grades
            .iter()
            .max()
            .unwrap()
            .abs_diff(*grades.iter().min().unwrap())
            <= 1
    );
}

#[test]
fn county_farm_work_courts_keep_the_original_parcels_and_supply_plots() {
    let mut kinds = BTreeSet::new();
    let mut shapes = BTreeSet::new();
    let mut facings = BTreeSet::new();
    for (seed, access, kind) in [
        (42, Point::new(-106389, -299204), FarmWorkCourtKind::Packing),
        (
            731,
            Point::new(-116432, -298118),
            FarmWorkCourtKind::Utility,
        ),
    ] {
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        assert_eq!(world.farmsteads(), old.farmsteads());
        assert!(old.farm_work_courts().is_empty());
        let sites = world.farmsteads();
        let site = *sites.iter().find(|farm| farm.access == access).unwrap();
        let court = world
            .farm_work_court(site.id)
            .expect("ordinary farm admits a work court");
        assert_eq!(court.kind, kind);
        let reach = work_access(&world, site, court);
        for point in [site.yard, court.apron, court.join, court.stand] {
            assert!(reach.contains(&point));
        }
        assert!(!reach.contains(&court.bench));
        assert_court(&old, &world, site, court);
        for id in [site.house, site.shed] {
            let plan_at = |w: &RegionalWorld| {
                w.buildings_in_chunk(id.chunk())
                    .into_iter()
                    .find(|b| b.id == id)
            };
            let before = plan_at(&old).expect("retained farm shell");
            assert_eq!(plan_at(&world).as_ref(), Some(&before));
            for tile in before.tiles {
                assert_eq!(world.tile(tile), old.tile(tile));
            }
        }
        let garden: Vec<_> = (-22..=22)
            .flat_map(|x| (-22..=22).map(move |y| Point::new(site.house.x + x, site.house.y + y)))
            .filter_map(|point| old.farm_garden_cell(point).map(|cell| (point, cell)))
            .collect();
        assert!(garden.len() >= 12);
        for (point, cell) in garden {
            assert_eq!(world.farm_garden_cell(point), Some(cell));
            assert_eq!(world.tile(point), old.tile(point));
        }
        for sample in [site]
            .into_iter()
            .chain(sites.iter().step_by(4_093).copied())
        {
            for crop in PrimaryCrop::ALL {
                assert_eq!(
                    world.primary_plot(sample, crop),
                    old.primary_plot(sample, crop)
                );
            }
        }
        for court in world.farm_work_courts().iter().step_by(1_237) {
            let farm = *sites.iter().find(|farm| farm.id == court.farm).unwrap();
            assert_court(&old, &world, farm, court);
            kinds.insert(court.kind);
            facings.insert(court.facing);
            shapes.insert((court.width, court.depth));
        }
    }
    assert_eq!(kinds.len(), 2);
    assert_eq!(facings.len(), 4);
    assert!(shapes.contains(&(5, 4)) && shapes.contains(&(7, 5)));
}
