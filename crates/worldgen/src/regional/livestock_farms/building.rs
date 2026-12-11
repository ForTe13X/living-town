use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::site::{Frame, Profile, append_line, project};
use super::{GrainStation, LivestockFence, LivestockPen, LivestockTile, LivestockVolume};

pub(super) struct Interior {
    pub(super) plan: BuildingPlan,
    pub(super) cells: BTreeMap<Point, LivestockTile>,
    pub(super) volume: LivestockVolume,
    pub(super) feed: GrainStation,
    pub(super) feed_door: Point,
    pub(super) feed_route: Vec<Point>,
    pub(super) aisle: Vec<Point>,
    pub(super) pens: Vec<LivestockPen>,
    pub(super) fences: Vec<LivestockFence>,
    pub(super) handling_gate: Point,
    pub(super) handling_door: Point,
    pub(super) handling_route: Vec<Point>,
}

pub(super) fn back(front: i32, profile: Profile) -> i32 {
    front + 8 + (profile.pen_depth + 1) * profile.rows + 7
}

impl Interior {
    pub(super) fn fit(frame: Frame, front: i32, profile: Profile) -> Option<Self> {
        let half = profile.half;
        let back = back(front, profile);
        let front_partition = front + 7;
        let handling_y = back - 7;
        let feed_y = front + 3;
        let load_y = back - 4;
        let id = frame.at(0, front);
        let feed_door = frame.at(-half, feed_y);
        let handling_door = frame.at(half, load_y);
        let handling_gate = frame.at(0, handling_y);
        let feed = station(
            frame,
            Point::new(3 - half, feed_y - 1),
            [0, 1],
            profile.feed,
        );
        let mut pens = Vec::new();
        let mut fence_local = BTreeMap::<Point, [bool; 2]>::new();
        let mut gates = BTreeSet::from([handling_gate]);
        for row in 0..profile.rows {
            let start = front_partition + 1 + row * (profile.pen_depth + 1);
            for side in [-1, 1] {
                let pen = pen(frame, profile, side, start, row > 0, &mut fence_local)?;
                gates.insert(pen.gate);
                pens.push(pen);
            }
        }
        // The rear holding bay has a distinct gate and a side load-out, leaving
        // the pedestrian aisle and incoming feed bay separated from the chute.
        for x in -half + 1..half {
            add_rail(&mut fence_local, Point::new(x, handling_y), [true, false]);
        }
        let fences: Vec<_> = fence_local
            .into_iter()
            .filter_map(|(p, [across, along])| {
                let point = frame.at(p.x, p.y);
                if gates.contains(&point) {
                    return None;
                }
                let [x_axis, y_axis] = if frame.inward[0] == 0 {
                    [across, along]
                } else {
                    [along, across]
                };
                Some(LivestockFence {
                    point,
                    x_axis,
                    y_axis,
                })
            })
            .collect();
        let rail_points: BTreeSet<_> = fences.iter().map(|r| r.point).collect();
        let props: Vec<_> = [feed]
            .into_iter()
            .chain(pens.iter().flat_map(|pen| [pen.feeder, pen.drinker]))
            .map(|station| PropSlot {
                point: station.point,
                role: PropRole::MachineFrame,
                facing: station.facing,
            })
            .collect();
        let prop_points: BTreeSet<_> = props.iter().map(|p| p.point).collect();
        if prop_points.len() != props.len() {
            return None;
        }

        let mut cells = BTreeMap::new();
        let mut rooms = Vec::new();
        let mut floor_cells = Vec::new();
        for y in front..=back {
            for x in -half..=half {
                let point = frame.at(x, y);
                let (kind, role) = if gates.contains(&point) {
                    (FloorCellKind::Door, LivestockTile::Gate)
                } else if [id, feed_door, handling_door].contains(&point) {
                    (FloorCellKind::Door, LivestockTile::Door)
                } else if rail_points.contains(&point) {
                    (FloorCellKind::Wall, LivestockTile::Fence)
                } else if y == front
                    || y == back
                    || x.abs() == half
                    || (y == front_partition && x.abs() > 1)
                {
                    (FloorCellKind::Wall, LivestockTile::Wall)
                } else {
                    let room = if x.abs() <= 1 {
                        RoomKind::Circulation
                    } else if y < front_partition && x < 0 {
                        RoomKind::Storage
                    } else if y < front_partition || y > handling_y {
                        RoomKind::Service
                    } else {
                        RoomKind::Workshop
                    };
                    rooms.push((point, room));
                    let role = if prop_points.contains(&point) {
                        LivestockTile::Fixture(room)
                    } else {
                        LivestockTile::Room(room)
                    };
                    (FloorCellKind::Room(room), role)
                };
                cells.insert(point, role);
                floor_cells.push(FloorCell { point, kind });
            }
        }
        if prop_points
            .iter()
            .any(|p| !matches!(cells.get(p), Some(LivestockTile::Fixture(_))))
        {
            return None;
        }

        let aisle: Vec<_> = (front + 1..handling_y).map(|y| frame.at(0, y)).collect();
        let mut inside_feed = vec![Point::new(-half, feed_y)];
        append_line(&mut inside_feed, Point::new(0, feed_y));
        let feed_route = project(frame, inside_feed);
        let mut inside_handling = vec![Point::new(0, handling_y - 1)];
        append_line(&mut inside_handling, Point::new(0, load_y));
        append_line(&mut inside_handling, Point::new(half, load_y));
        let handling_route = project(frame, inside_handling);
        if !feed_route.contains(&feed.stand)
            || [&aisle, &feed_route, &handling_route]
                .into_iter()
                .flatten()
                .any(|p| cells.get(p).is_none_or(|tile| tile.blocks()))
        {
            return None;
        }

        floor_cells.sort_unstable_by_key(|cell| cell.point);
        let plan = BuildingPlan {
            id,
            kind: BuildingKind::Workshop,
            storeys: 1,
            door: id,
            supply: feed.point,
            tiles: floor_cells.iter().map(|cell| cell.point).collect(),
            room_tiles: rooms,
            props: props.clone(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id,
                floors: vec![FloorPlan {
                    edges: Vec::new(),
                    level: 0,
                    cells: floor_cells,
                    props,
                }],
                stairs: Vec::new(),
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let p = frame.at(-half, front);
        let q = frame.at(half, back);
        Some(Self {
            plan,
            cells,
            volume: LivestockVolume {
                min: Point::new(p.x.min(q.x), p.y.min(q.y)),
                max: Point::new(p.x.max(q.x), p.y.max(q.y)),
                height: profile.height,
            },
            feed,
            feed_door,
            feed_route,
            aisle,
            pens,
            fences,
            handling_gate,
            handling_door,
            handling_route,
        })
    }
}

fn pen(
    frame: Frame,
    profile: Profile,
    side: i32,
    start: i32,
    shared_front: bool,
    rails: &mut BTreeMap<Point, [bool; 2]>,
) -> Option<LivestockPen> {
    let end = start + profile.pen_depth - 1;
    let gate_y = start + profile.pen_depth / 2;
    let local = |x, y| Point::new(side * x, y);
    let at = |x, y| frame.at(side * x, y);
    let gate = at(2, gate_y);
    let mut fence = Vec::new();
    for y in start..=end {
        if y != gate_y {
            add_rail(rails, local(2, y), [false, true]);
            fence.push(at(2, y));
        }
    }
    // The first front wall is the sanitary partition. Subsequent pen
    // separators are shared rails described by both neighbouring pens.
    let cross_rows = [shared_front.then_some(start - 1), Some(end + 1)];
    for y in cross_rows.into_iter().flatten() {
        for x in 2..profile.half {
            fence.push(at(x, y));
            add_rail(rails, local(x, y), [true, x == 2]);
        }
    }
    let feeder = station(
        frame,
        local(profile.half - 1, start + 1),
        [-side, 0],
        profile.feeder,
    );
    let drinker = station(
        frame,
        local(profile.half - 1, end - 1),
        [-side, 0],
        profile.drinker,
    );
    let cells: Vec<_> = (start..=end)
        .flat_map(|y| (3..profile.half).map(move |x| at(x, y)))
        .collect();
    let mut animal_cells = Vec::new();
    let mut slatted_cells = Vec::new();
    for y in start..=end {
        for x in 4..profile.half {
            let p = at(x, y);
            if p != feeder.point && p != drinker.point {
                animal_cells.push(p);
            }
            if y > gate_y && x >= profile.half - 2 {
                slatted_cells.push(p);
            }
        }
    }
    let mut tracks = vec![
        vec![feeder.stand, at(profile.half - 2, start + 2)],
        vec![drinker.stand, at(profile.half - 2, end - 2)],
        vec![at(4, start), at(4, start + 1)],
        vec![at(4, start + 3), at(4, start + 4)],
    ];
    if profile.herd == 6 {
        tracks.push(vec![at(4, end - 1), at(4, end)]);
        tracks.push(vec![
            at(profile.half - 1, start + 3),
            at(profile.half - 1, start + 4),
        ]);
    }
    let signed: BTreeSet<_> = tracks.iter().flatten().copied().collect();
    if tracks.len() != usize::from(profile.herd)
        || signed.len() != tracks.len() * 2
        || !signed.iter().all(|p| animal_cells.contains(p))
    {
        return None;
    }
    Some(LivestockPen {
        id: gate,
        gate,
        aisle: at(1, gate_y),
        cells,
        fence,
        feeder,
        drinker,
        animal_cells,
        animal_tracks: tracks,
        slatted_cells,
        herd_size: profile.herd,
    })
}

fn add_rail(rails: &mut BTreeMap<Point, [bool; 2]>, point: Point, axes: [bool; 2]) {
    let sides = rails.entry(point).or_default();
    sides[0] |= axes[0];
    sides[1] |= axes[1];
}

fn station(frame: Frame, local: Point, side: [i32; 2], capacity: u16) -> GrainStation {
    let point = frame.at(local.x, local.y);
    let stand = frame.at(local.x + side[0], local.y + side[1]);
    let facing = match (stand.x - point.x, stand.y - point.y) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!(),
    };
    GrainStation {
        point,
        stand,
        facing,
        capacity,
    }
}
