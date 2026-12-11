//! Inventory actual road junctions, admitted estates and their reachable interiors.

use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    env,
    error::Error,
};

use worldgen::{
    Point, Terrain,
    regional::{EmploymentEstate, EstateRejection, EstateTile, RegionalWorld},
    storeys::{FloorCellKind, RoomNodeKind, StoreyPosition, plan_building},
};

fn neighbors(p: Point) -> [Point; 4] {
    [(-1, 0), (0, -1), (1, 0), (0, 1)].map(|(x, y)| Point::new(p.x + x, p.y + y))
}

/// Traverse the estate from the last public-road tile. All building doors stay closed.
fn exterior(site: EmploymentEstate) -> HashSet<Point> {
    let mut reached = HashSet::from([site.access]);
    let mut queue = VecDeque::from([site.access]);
    while let Some(point) = queue.pop_front() {
        for next in neighbors(point) {
            if matches!(
                site.tile(next),
                Some(EstateTile::Walk | EstateTile::Drive | EstateTile::Yard | EstateTile::Parking)
            ) && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn boundary(tiles: &[Point]) -> Vec<Point> {
    let occupied: HashSet<_> = tiles.iter().copied().collect();
    tiles
        .iter()
        .copied()
        .filter(|&point| neighbors(point).iter().any(|cell| !occupied.contains(cell)))
        .collect()
}

/// Geometric distance between closed unit-square footprints, allowing edge contact.
fn nearest_gap(index: usize, outlines: &[Vec<Point>]) -> f64 {
    let mut best = u64::MAX;
    for (other, outline) in outlines.iter().enumerate() {
        if other == index {
            continue;
        }
        for a in &outlines[index] {
            for b in outline {
                let dx = u64::from(a.x.abs_diff(b.x).saturating_sub(1));
                let dy = u64::from(a.y.abs_diff(b.y).saturating_sub(1));
                best = best.min(dx * dx + dy * dy);
            }
        }
    }
    (best as f64).sqrt()
}

fn buildings(world: &RegionalWorld, seed: u64) {
    let mut ids = HashSet::new();
    for &site in world.employment_estates() {
        assert_eq!(world.tile(site.access).terrain, Terrain::Road);
        let road = site.road_approach();
        assert_eq!(road.first(), Some(&site.junction));
        assert_eq!(road.last(), Some(&site.access));
        assert!(
            road.iter()
                .all(|point| world.tile(*point).terrain == Terrain::Road)
        );
        let outside = exterior(site);
        assert!(outside.contains(&site.parking) && outside.contains(&site.apron));
        let plans = site.buildings.map(|building| building.plan());
        let edges = plans.each_ref().map(|plan| boundary(&plan.tiles));
        for (i, (building, plan)) in site.buildings.iter().zip(&plans).enumerate() {
            assert!(ids.insert(plan.id) && plan.dwellings.is_empty());
            assert!(
                neighbors(plan.door)
                    .iter()
                    .any(|cell| outside.contains(cell)),
                "no paved public approach to {seed} {building:?}"
            );
            let floors = plan_building(plan);
            let start = StoreyPosition {
                point: plan.door,
                level: 0,
            };
            let reached = floors.reachable_cells(start, |_| true);
            let graph = floors.room_topology();
            let mut grade_rooms = 0;
            let mut grade_floor = 0;
            let mut upper_rooms = 0;
            let mut room_cells = 0;
            for node in graph.nodes() {
                if !matches!(node.kind, RoomNodeKind::Room(_)) {
                    continue;
                }
                assert!(
                    node.cells
                        .iter()
                        .any(|&point| reached.contains(&StoreyPosition {
                            point,
                            level: node.anchor.level,
                        })),
                    "unreachable room in {seed} {building:?}"
                );
                if node.anchor.level == 0 {
                    grade_floor += node.cells.len();
                    grade_rooms += 1;
                } else if node.anchor.level > 0 {
                    upper_rooms += 1;
                }
                room_cells += node.cells.len();
            }
            let free_cells: usize = floors
                .floors
                .iter()
                .map(|floor| {
                    floor
                        .cells
                        .iter()
                        .filter(|cell| {
                            matches!(cell.kind, FloorCellKind::Room(_))
                                && floor.props.iter().all(|prop| prop.point != cell.point)
                        })
                        .count()
                })
                .sum();
            let reached_rooms = reached
                .iter()
                .filter(|cell| {
                    floors
                        .floor(cell.level)
                        .and_then(|f| f.cell(cell.point))
                        .is_some_and(|kind| matches!(kind, FloorCellKind::Room(_)))
                })
                .count();
            assert_eq!(
                reached_rooms, free_cells,
                "isolated interior in {seed} {building:?}"
            );
            let upper_support = floors.floor(1).map_or(0, |floor| {
                floor
                    .cells
                    .iter()
                    .filter(|cell| cell.kind != FloorCellKind::Opening)
                    .count()
            });
            println!(
                "{seed},{},{},{:?},{},{},{:?},{},{},{grade_floor},{grade_rooms},{upper_rooms},{upper_support},{room_cells},{free_cells},{:.2}",
                site.id.x,
                site.id.y,
                site.band,
                plan.id.x,
                plan.id.y,
                building.kind,
                plan.tiles.len(),
                floors.above_ground_floors(),
                nearest_gap(i, &edges)
            );
        }
    }
}

fn capacity(world: &RegionalWorld, seed: u64) {
    for row in world.estate_candidate_screen() {
        assert_eq!(
            row.junctions,
            row.candidates + row.inside_settlement + row.outside_bands
        );
        for (name, value) in [
            ("junctions", row.junctions),
            ("band_candidates", row.candidates),
            ("inside_settlement", row.inside_settlement),
            ("outside_bands", row.outside_bands),
        ] {
            println!("{seed},{:?},All,{name},{value}", row.source);
        }
    }
    let mut activated = 0;
    for row in world.estate_fit_statistics() {
        let rejected: usize = EstateRejection::ALL
            .into_iter()
            .map(|r| row.rejected(r))
            .sum();
        assert_eq!(row.evaluated, rejected + row.fitted);
        assert!(row.activated <= row.disjoint && row.disjoint <= row.fitted);
        activated += row.activated;
        for (name, value) in [
            ("candidates", row.candidates),
            ("evaluated", row.evaluated),
            ("fitted", row.fitted),
            ("disjoint", row.disjoint),
            ("activated", row.activated),
        ] {
            println!("{seed},{:?},{:?},{name},{value}", row.source, row.band);
        }
        for reason in EstateRejection::ALL {
            println!(
                "{seed},{:?},{:?},rejected_{reason:?},{}",
                row.source,
                row.band,
                row.rejected(reason)
            );
        }
    }
    assert_eq!(activated, world.employment_estates().len());
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut detail = false;
    let mut seeds = BTreeSet::new();
    for arg in env::args().skip(1) {
        if arg == "--buildings" {
            detail = true;
        } else {
            seeds.insert(arg.parse()?);
        }
    }
    if seeds.is_empty() {
        seeds.extend([42_u64, 731, 20_261_117]);
    }
    if detail {
        println!(
            "seed,site_x,site_y,band,door_x,door_y,kind,footprint_m2,above_grade_floors,grade_room_m2,grade_rooms,upper_rooms,first_upper_structural_cells,all_room_m2,reachable_clear_room_cells,nearest_outline_gap_m"
        );
    } else {
        println!("seed,road_source,band,metric,count");
    }
    for seed in seeds {
        let world = RegionalWorld::new(seed).ok_or("invalid regional seed")?;
        if detail {
            buildings(&world, seed);
        } else {
            capacity(&world, seed);
        }
    }
    Ok(())
}
