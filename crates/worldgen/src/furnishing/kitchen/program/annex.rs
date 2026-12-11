use std::collections::BTreeSet;

use crate::{Point, PropRole};

use super::{
    DIRECTIONS, Fit, KitchenLayout, KitchenModule, KitchenRunKind, aperture, backed_by_wall,
    distance, neighbors, open, step, walkable,
};

pub(super) struct Extension {
    pub(super) layout: KitchenLayout,
    pub(super) modules: Vec<KitchenModule>,
    pub(super) join: Option<Point>,
}

pub(super) fn fit(room: &Fit<'_>) -> Option<Extension> {
    if room.run.kind == KitchenRunKind::Single || room.baseline.0.len() < 10 {
        return None;
    }
    if let Some((join, modules)) = peninsula(room).or_else(|| retained_corner(room)) {
        return Some(Extension {
            layout: KitchenLayout::Peninsula,
            modules,
            join: Some(join),
        });
    }
    galley(room).map(|modules| Extension {
        layout: KitchenLayout::Galley,
        modules,
        join: None,
    })
}

fn peninsula(room: &Fit<'_>) -> Option<(Point, Vec<KitchenModule>)> {
    let mut best = None;
    for main in &room.run.modules {
        for tangent in [(main.facing + 1) % 4, (main.facing + 3) % 4] {
            // The spine begins as a lateral continuation of the actual wall
            // bank. Its arm turns inwards without sitting on any old contact.
            let back = step(main.point, (tangent + 2) % 4);
            if !room
                .run
                .modules
                .iter()
                .any(|m| m.point == back && m.facing == main.facing)
            {
                continue;
            }
            let elbow = step(main.point, tangent);
            let arm = step(elbow, main.facing);
            let outward = DIRECTIONS[usize::from((main.facing + 2) % 4)];
            if !backed_by_wall(room.floor, elbow, outward)
                || room.floor.edge_between(main.point, elbow).is_some()
                || room.floor.edge_between(elbow, arm).is_some()
            {
                continue;
            }
            let extra = [
                module(elbow, tangent, PropRole::Shelf),
                module(arm, tangent, PropRole::Counter),
            ];
            // Each working square and the next metre remain usable, giving
            // someone behind the operator room to pass.
            if extra.iter().any(|m| {
                let pass = step(m.approach, tangent);
                !room.baseline.0.contains_key(&pass)
                    || room.floor.edge_between(m.approach, pass).is_some()
            }) || !can_place(room, &extra)
            {
                continue;
            }
            let order = (
                room.rank(elbow, 0xeb67_f5b1 + u64::from(tangent)),
                elbow,
                tangent,
            );
            if best.as_ref().is_none_or(|(old, _, _)| order < *old) {
                best = Some((order, main.point, extra));
            }
        }
    }
    best.map(|(_, join, positions)| (join, positions.to_vec()))
}

fn retained_corner(room: &Fit<'_>) -> Option<(Point, Vec<KitchenModule>)> {
    let mut best = None;
    for main in room
        .signed
        .iter()
        .filter(|main| main.role != PropRole::Table)
    {
        for outward in 0..4 {
            let inward = (outward + 2) % 4;
            let arm = step(main.point, inward);
            let backing = DIRECTIONS[usize::from(outward)];
            // One existing corner module can replace the new elbow if its own
            // work face points along the wall and both arms share that facing.
            if main.facing % 2 == inward % 2
                || !backed_by_wall(room.floor, main.point, backing)
                || aperture(room.floor, room.seed, room.building, main.point, backing)
                || room.floor.edge_between(main.point, arm).is_some()
            {
                continue;
            }
            let extra = module(arm, main.facing, PropRole::Counter);
            let pass = step(extra.approach, extra.facing);
            if !room.baseline.0.contains_key(&pass)
                || room.floor.edge_between(extra.approach, pass).is_some()
                || !can_place(room, &[extra])
            {
                continue;
            }
            let order = (room.rank(arm, 0x2937_e87d), main.point, arm);
            if best.as_ref().is_none_or(|(old, _, _)| order < *old) {
                best = Some((order, main.point, extra));
            }
        }
    }
    best.map(|(_, join, extra)| (join, vec![extra]))
}

fn galley(room: &Fit<'_>) -> Option<Vec<KitchenModule>> {
    let mut opposite = BTreeSet::new();
    for main in &room.run.modules {
        let outward = DIRECTIONS[usize::from(main.facing)];
        let mut point = main.approach;
        // A metre directly in front of each bank remains in the aisle.
        // The two approaches can both be occupied without overlapping.
        for depth in 2..=6 {
            let next = step(point, main.facing);
            if !room.baseline.0.contains_key(&next)
                || room.floor.edge_between(point, next).is_some()
            {
                break;
            }
            point = next;
            if depth >= 3 && backed_by_wall(room.floor, point, outward) {
                opposite.insert((point, (main.facing + 2) % 4));
                break;
            }
        }
    }
    let mut best = None;
    for &(point, facing) in &opposite {
        let slot = module(point, facing, PropRole::Shelf);
        let along = (facing + 1) % 4;
        let next = step(point, along);
        let mut extra = vec![slot];
        if opposite.contains(&(next, facing)) && room.floor.edge_between(point, next).is_none() {
            let pair = [slot, module(next, facing, PropRole::Counter)];
            if can_place(room, &pair) {
                extra = pair.to_vec();
            }
        }
        if extra.len() == 1 && !can_place(room, &extra) {
            continue;
        }
        let order = (
            std::cmp::Reverse(extra.len()),
            room.rank(point, 0xafe7_cb39 + u64::from(facing)),
            point,
            facing,
        );
        if best.as_ref().is_none_or(|(old, _)| order < *old) {
            best = Some((order, extra));
        }
    }
    best.map(|(_, positions)| positions)
}

fn module(point: Point, facing: u8, role: PropRole) -> KitchenModule {
    KitchenModule {
        point,
        approach: step(point, facing),
        facing,
        role,
        reused: false,
    }
}

fn can_place(room: &Fit<'_>, extra: &[KitchenModule]) -> bool {
    let occupied: BTreeSet<_> = extra.iter().map(|m| m.point).collect();
    if occupied.len() != extra.len()
        || extra.iter().any(|m| {
            !room.baseline.0.contains_key(&m.point)
                || !room.baseline.0.contains_key(&m.approach)
                || occupied.contains(&m.approach)
                || room.reserved.protects_body(m.point)
                || distance(room.threshold, m.point) <= 1
                || room.floor.edge_between(m.point, m.approach).is_some()
                || DIRECTIONS
                    .into_iter()
                    .any(|outward| aperture(room.floor, room.seed, room.building, m.point, outward))
        })
    {
        return false;
    }
    let after = room.paths(&occupied);
    if after.0.len() + occupied.len() != room.baseline.0.len()
        || extra.iter().any(|m| !after.0.contains_key(&m.approach))
    {
        return false;
    }
    let old_contacts = room.signed.iter().map(|m| m.approach);
    let old_exits = room.baseline.0.keys().copied().filter(|&p| {
        neighbors(p).any(|q| {
            !room.room.contains(&q)
                && walkable(room.floor, room.reserved, q)
                && open(room.floor, p, q)
        })
    });
    old_contacts
        .chain(old_exits)
        .all(|point| after.0.get(&point).map(|v| v.0) == room.baseline.0.get(&point).map(|v| v.0))
}
