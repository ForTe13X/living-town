use super::*;
use worldgen::windows::CurtainBay;

fn watch(name: &str, at: StoreyPosition, bay: CurtainBay, closed: bool, toggle: bool) -> Value {
    json!({"name":name,"at":at,"curtain":{"wall":bay.wall,"closed":closed,"toggle":toggle}})
}

pub(super) fn record(
    mut world: Sandbox,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    room: &UpperRoom,
    mut export: Export,
    street: Vec<Value>,
) -> Result<Export, E> {
    let bays = room
        .frontage
        .as_ref()
        .ok_or("room has no fitted frontage")?;
    export.route(&world, "street-route", street);
    let observer = pos(&world);
    let mut stops = vec![json!({"name":"open-room","at":observer})];
    let mut reachable = Vec::new();
    let mut from_closed = Vec::new();
    // A player at a pair of windows can reach one directly and the other from beside it.
    for closed in [true, false] {
        let operation = if closed { "draw" } else { "open" };
        let mut states = Vec::new();
        for (index, bay) in bays.iter().copied().enumerate() {
            let paths = paths(&world, floor);
            let stand = bays
                .iter()
                .map(|b| b.inside)
                .filter(|p| paths.contains_key(p))
                .filter(|p| {
                    *p == bay.inside || {
                        let (dx, dy) = bay.outward;
                        let delta = (p.x - bay.inside.x, p.y - bay.inside.y);
                        (delta == (dy, -dx) || delta == (-dy, dx))
                            && floor.edge_between(*p, bay.inside).is_none()
                    }
                })
                .min_by_key(|p| (dist(world.player(), *p), *p))
                .ok_or("curtain operating side is unreachable")?;
            walk(&mut world, floor, stand)?;
            if world.upper_curtain_in_reach_at(bay.wall.point) != Some(bay)
                || world.toggle_upper_curtain_at(bay.wall.point) != Some(closed)
            {
                return Err(format!("room-side input missed signed bay {bay:?}").into());
            }
            for (other, window) in bays.iter().enumerate() {
                assert_eq!(
                    world.curtain_closed(window.wall),
                    if other <= index { closed } else { !closed }
                );
            }
            if closed {
                let wall_relation = room
                    .walls
                    .iter()
                    .find(|w| w.inside == bay.inside && w.outward == bay.outward)
                    .ok_or("fitted bay lacks a structural wall face")?;
                reachable.push(json!({"inside":bay.inside,"wall":bay.wall,"outward":bay.outward,"operated_from":pos(&world),"parcel_side":format!("{:?}",wall_relation.relation)}));
            }
            states.push(watch(
                &format!("{operation}-{}", index + 1),
                pos(&world),
                bay,
                closed,
                true,
            ));
        }
        walk(&mut world, floor, observer.point)?;
        let name = if closed {
            "room-drawn"
        } else {
            "room-restored"
        };
        if let Some(&first) = bays.first() {
            states.push(watch(name, observer, first, closed, false));
        } else {
            states.push(json!({"name":name,"at":observer}));
        }
        stops.extend(states.clone());
        if closed {
            let persisted = world.to_json()?;
            let cold = world.restore_json(&persisted)?;
            if cold.to_json()? != persisted || bays.iter().any(|b| !cold.curtain_closed(b.wall)) {
                return Err("signed curtain state changed during cold reconstruction".into());
            }
            export.save(&world, "room-drawn")?;
            from_closed.push(json!({"name":"resumed","at":observer}));
            world = cold;
        } else {
            from_closed.extend(states);
        }
    }
    export.route(&world, "curtain-route", stops);
    export.route(&world, "reopen-route", from_closed);
    let seats: Vec<_> = seating_groups(world.seed(),world.generation_version(),plan,floor).into_iter()
        .filter(|s| room.cells.contains(&s.seats[0]))
        .map(|s| json!({"points":s.seats,"facing":s.facing,"television":s.television.map(|t| t.point)})).collect();
    let paintings: Vec<_> = room_dressings(world.seed(), world.generation_version(), plan, floor)
        .into_iter()
        .filter(|m| m.kind == DressingKind::Painting && room.cells.contains(&m.anchor))
        .map(|m| json!({"at":m.anchor,"facing":m.facing}))
        .collect();
    export.report = json!({"seed":world.seed(),"generator":world.generation_version(),"property":plan.id,
        "program":format!("{:?}",room.program),"unit":room.entrance,"level":room.level,
        "area":room.cells.len(),"visitor":observer,"bays":reachable,"seats":seats,"paintings":paintings});
    Ok(export)
}
