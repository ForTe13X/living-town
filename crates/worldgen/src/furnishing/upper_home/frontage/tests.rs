use super::*;
use crate::storeys::FloorCell;

#[test]
fn street_bay_and_two_corner_pairs_turn_with_the_parcel() {
    let mut baseline = None;
    for turn in 0..4 {
        let rotate = |mut p: Point| {
            for _ in 0..turn {
                p = Point::new(-p.y, p.x);
            }
            p
        };
        let project = |p| {
            let p = rotate(p);
            Point::new(42 + p.x, -17 + p.y)
        };
        let mut floor = FloorPlan {
            level: 1,
            cells: Vec::new(),
            edges: Vec::new(),
            props: Vec::new(),
        };
        let mut rooms = Vec::new();
        for x in 0..8 {
            for y in 0..7 {
                let p = project(Point::new(x, y));
                let kind = if (1..7).contains(&x) && (1..6).contains(&y) {
                    rooms.push(p);
                    Cell::Room(RoomKind::Living)
                } else {
                    Cell::Wall
                };
                floor.cells.push(FloorCell { point: p, kind });
            }
        }
        rooms.sort_unstable();
        floor.cells.sort_unstable_by_key(|c| c.point);
        // The positive axes are a side yard and the front street. The other faces have neighbors.
        let mut occupied = BTreeSet::new();
        for y in 0..7 {
            occupied.insert(StoreyPosition {
                point: project(Point::new(-1, y)),
                level: 1,
            });
        }
        for x in 0..8 {
            occupied.insert(StoreyPosition {
                point: project(Point::new(x, 7)),
                level: 1,
            });
        }
        let street = rotate(Point::new(0, -1));
        let door = project(Point::new(3, 0));
        let site = Site {
            occupied: &occupied,
            street: (street.x, street.y),
            door,
        };
        let mut room = UpperRoom {
            building: door,
            level: 1,
            program: UpperProgram::StairLanding,
            entrance: StoreyPosition {
                point: door,
                level: 0,
            },
            landing: StoreyPosition {
                point: project(Point::new(3, 2)),
                level: 1,
            },
            cells: rooms,
            shelves: Vec::new(),
            activities: Vec::new(),
            pantry: None,
            frontage: None,
            walls: Vec::new(),
        };
        let mut local = Vec::new();
        for program in [UpperProgram::StairLanding, UpperProgram::ShopSitting] {
            room.program = program;
            let bays = select(&floor, &room, &site, &BTreeSet::new(), &BTreeSet::new());
            assert_eq!(
                bays.len(),
                if program == UpperProgram::StairLanding {
                    1
                } else {
                    4
                }
            );
            let projected = bays
                .iter()
                .map(|b| (site.local(b.inside), site.face_order(b.outward)))
                .collect::<BTreeSet<_>>();
            local.push(projected);
        }
        if let Some(expected) = &baseline {
            assert_eq!(expected, &local)
        } else {
            baseline = Some(local)
        }
    }
}
