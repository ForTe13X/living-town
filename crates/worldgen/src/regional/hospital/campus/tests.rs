use super::*;
use crate::PropRole;
use std::collections::BTreeSet;

fn walk_cells(f: &FloorPlan) -> usize {
    f.cells
        .iter()
        .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
        .count()
}

#[test]
fn campus_scale_storeys_beds_and_routes() {
    let mut profiles = BTreeSet::new();
    let mut room_counts = BTreeSet::new();
    for (index, seed) in [42, 13781, 97, 731, 21013, 41849].into_iter().enumerate() {
        let entrance = Point::new(357 + index as i32 * 37, -905);
        let inward = [[1, 0], [0, 1], [-1, 0], [0, -1]][index % 4];
        let site = Site { entrance, inward };
        let (p, stocks, _) = build(seed, entrance, inward, false);
        let storeys = p.resolved_storeys.as_ref().unwrap();
        let grade = &storeys.floors[0];
        let counts: Vec<_> = storeys.floors.iter().map(walk_cells).collect();
        let named: Vec<_> = grade
            .cells
            .iter()
            .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
            .map(|c| c.point)
            .collect();
        let mut extents = [
            named.iter().map(|p| p.x).max().unwrap() - named.iter().map(|p| p.x).min().unwrap() + 1,
            named.iter().map(|p| p.y).max().unwrap() - named.iter().map(|p| p.y).min().unwrap() + 1,
        ];
        extents.sort();
        assert_eq!(extents, [70, 94]);
        assert!(counts[0] >= 4190, "seed {seed} floor areas {counts:?}");
        assert!((0.75..0.90).contains(&(counts[1] as f64 / counts[0] as f64)));
        assert!(
            (0.018..0.035).contains(&(counts.last().copied().unwrap() as f64 / counts[0] as f64))
        );
        if storeys.floors.len() == 5 {
            assert!(counts[2] > counts[1]);
        } else {
            assert!(counts[2] < counts[1]);
        }
        profiles.insert(counts.len());
        let reached = storeys.reachable_cells(site.pos(0, 0, 0), |_| true);
        for (x, y) in [(0, 0), (0, 95), (-35, 36), (36, 91)] {
            assert_eq!(grade.cell(site.at(x, y)), Some(FloorCellKind::Door));
            assert!(reached.contains(&site.pos(x, y, 0)));
        }
        assert_eq!(
            stocks.get(&site.pos(35, 91, 0)),
            Some(&SupplyFamily::Medical)
        );
        assert!(reached.contains(&site.pos(35, 91, 0)));
        assert_eq!(
            p.patient_rooms().len(),
            p.patient_rooms()
                .iter()
                .map(|room| room.entrance)
                .collect::<BTreeSet<_>>()
                .len()
        );
        let mut largest = 0;
        for f in &storeys.floors {
            let blocked: BTreeSet<_> = f.props.iter().map(|p| p.point).collect();
            assert_eq!(blocked.len(), f.props.len());
            for prop in &f.props {
                let next = match prop.facing {
                    0 => (0, -1),
                    1 => (1, 0),
                    2 => (0, 1),
                    _ => (-1, 0),
                };
                let work = Point::new(prop.point.x + next.0, prop.point.y + next.1);
                if prop.role != PropRole::BedFoot {
                    assert!(
                        reached.contains(&StoreyPosition {
                            point: work,
                            level: f.level
                        }),
                        "seed {seed}, level {}, work {:?} of {:?}",
                        f.level,
                        work,
                        prop
                    );
                }
                if prop.role == PropRole::Cot {
                    assert!(f.clinical_bed_foot(prop.point).is_some());
                }
            }
            for c in &f.cells {
                if c.kind.walkable() && !blocked.contains(&c.point) {
                    assert!(
                        reached.contains(&StoreyPosition {
                            point: c.point,
                            level: f.level
                        }),
                        "seed {seed}, unreachable {} {:?}",
                        f.level,
                        c
                    );
                }
            }
            for room in p
                .patient_rooms()
                .iter()
                .filter(|r| r.entrance.level == f.level)
            {
                let cells: BTreeSet<_> = room.cells.iter().copied().collect();
                let beds = f.ward_beds(room.cells[0]);
                largest = largest.max(beds.len());
                room_counts.insert(beds.len());
                if beds.len() >= 6 {
                    assert!(
                        f.props
                            .iter()
                            .any(|p| p.role == PropRole::Shelf && cells.contains(&p.point)),
                        "open ward has a fitted bedside supply cabinet"
                    );
                    let mut axes = BTreeSet::new();
                    let mut work_squares = BTreeSet::new();
                    for bed in beds {
                        let foot = f.clinical_bed_foot(bed.point).unwrap();
                        let step = (foot.x - bed.point.x, foot.y - bed.point.y);
                        axes.insert(step);
                        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(bed.facing)];
                        let work = Point::new(bed.point.x + dx, bed.point.y + dy);
                        let foot_work = Point::new(foot.x + dx, foot.y + dy);
                        assert!(work_squares.insert(work));
                        assert!(cells.contains(&work) && cells.contains(&foot_work));
                        assert!(!blocked.contains(&work) && !blocked.contains(&foot_work));
                    }
                    assert_eq!(axes.len(), 2);
                }
            }
        }
        assert!(largest >= 6, "seed {seed}");
        for family in [SupplyFamily::Wash, SupplyFamily::Medical] {
            assert!(grade.props.iter().any(|p| p.role == PropRole::Shelf
                && stocks.get(&StoreyPosition {
                    point: p.point,
                    level: 0
                }) == Some(&family)));
        }
        println!(
            "seed {seed}, grade bounds {extents:?}, room squares {counts:?}, wards {}, largest {largest}, props {}, flights {}",
            p.patient_rooms().len(),
            storeys.floors.iter().map(|f| f.props.len()).sum::<usize>(),
            storeys.stairs.len()
        );
    }
    assert_eq!(profiles, BTreeSet::from([4, 5]));
    assert!(room_counts.contains(&1) && room_counts.contains(&2));
}

#[test]
fn rotating_a_campus_preserves_its_room_program() {
    let entrance = Point::new(72, -41);
    let (a, _, _) = build(42, entrance, [0, 1], false);
    let (b, _, _) = build(42, entrance, [-1, 0], false);
    let a = a.resolved_storeys.unwrap();
    let b = b.resolved_storeys.unwrap();
    for (left, right) in a.floors.iter().zip(&b.floors) {
        let rotate = |p: Point| {
            Point::new(
                entrance.x - (p.y - entrance.y),
                entrance.y + (p.x - entrance.x),
            )
        };
        for c in &left.cells {
            assert_eq!(right.cell(rotate(c.point)), Some(c.kind));
        }
        for prop in &left.props {
            let i = right
                .props
                .binary_search_by_key(&rotate(prop.point), |p| p.point)
                .unwrap();
            assert_eq!(right.props[i].role, prop.role);
            assert_eq!(right.props[i].facing, (prop.facing + 1) % 4);
        }
    }
}
