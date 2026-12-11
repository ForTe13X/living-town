//! Captured controls walk the chosen property and operate its real fitted furniture.
use super::{
    home_visit::{E, Export, at, pos, walk},
    indoor_walk::paths,
    upper_visit,
    venue_walk::adjacent,
};
use sandbox_world::{Sandbox, WORLD_TICK, home_activity::HomeActivityResult, stock::ItemKind};
use serde_json::{Value, json};
use worldgen::{
    BuildingPlan, RoomKind,
    furnishing::{
        activity::{ActivityGroup, ActivityKind, ActivityRole},
        upper_home::UpperRoom,
    },
    regional::RegionalWorld,
    storeys::{FloorPlan, StoreyPosition},
};

const ENTRY: &str = "Bring the blue earthenware bowls upstairs.\nCheck the pantry after dinner.";

pub fn record(region: RegionalWorld, building: BuildingPlan, room: UpperRoom) -> Result<Export, E> {
    let mut out = upper_visit::arrive(region, building.clone(), room.clone())?;
    let floor = building
        .resolved_storeys
        .as_ref()
        .and_then(|s| s.floor(room.level))
        .ok_or("no floor")?;
    let mut w = Sandbox::from_json(&out.saves["upstairs-room"])?;
    let observer = pos(&w);
    let mut stops = vec![json!({"name":"upstairs-room","at":observer})];
    let mut program = Vec::new();
    for group in &room.activities {
        let fixture = at(group.anchor, room.level);
        let subject = match group.kind {
            ActivityKind::Study => ActivityRole::DeskChair,
            ActivityKind::Dining => ActivityRole::DiningChair,
            ActivityKind::Music => ActivityRole::PianoLeft,
        };
        let seat = group
            .fixtures
            .iter()
            .find(|f| f.role == subject)
            .ok_or("group has no fitted working place")?;
        // Inspect from the working side of wall-backed furniture using the same quarter turns as Q.
        let facing = group
            .fixtures
            .iter()
            .find(|f| f.point == group.anchor)
            .ok_or("activity anchor absent")?
            .facing;
        let turn = match facing {
            0 => 1,
            1 | 2 => 0,
            _ => 3,
        };
        let food = if group.kind == ActivityKind::Dining {
            Some(fetch_meal(&mut w, &building, &room, floor, &mut stops)?)
        } else {
            None
        };
        let label = match group.kind {
            ActivityKind::Study => "study",
            ActivityKind::Dining => "dining",
            ActivityKind::Music => "piano",
        };
        walk(&mut w, floor, seat.approach)?;
        let before = pos(&w);
        let mut enter = watch(group, "use", true, before);
        enter["from"] = json!(before);
        enter["select"] = json!(at(seat.point, room.level));
        if let Some(item) = food {
            enter["food"] = json!(item);
        }
        let mut action = w.use_home_activity(at(seat.point, room.level), food);
        for _ in 0..80 {
            if action != HomeActivityResult::Occupied {
                break;
            }
            w.advance_time(WORLD_TICK);
            action = w.use_home_activity(at(seat.point, room.level), food);
        }
        if !matches!(
            action,
            HomeActivityResult::Started(_) | HomeActivityResult::Ate(_, _)
        ) {
            return Err(format!("{label}: rejected {:?} from {before:?}", action).into());
        }
        let seated = pos(&w);
        let seated_name = format!("{label}-in-use");
        stops.push(json!({"name":seated_name,"at":seated,"view_turns":turn,"home_activity":enter}));
        out.save(&w, &seated_name)?;
        if group.kind == ActivityKind::Study {
            let mut typing = watch(group, "edit_document", true, seated);
            typing["draft"] = json!(ENTRY);
            typing["revision"] = json!(0);
            stops.push(json!({"name":"document-on-screen","at":seated,"view_turns":turn,"home_activity":typing}));
            let d = w
                .edit_home_document(ENTRY)
                .ok_or("working computer refused the entry")?;
            let mut edit = watch(group, "save_document", true, seated);
            edit["text"] = json!(d.text);
            edit["revision"] = json!(d.revision);
            stops.push(
                json!({"name":"document-filed","at":seated,"view_turns":turn,"home_activity":edit}),
            );
            out.save(&w, "document-filed")?;
        }
        if group.kind == ActivityKind::Music {
            let mut held = watch(group, "", true, seated);
            held["hold_ticks"] = json!(6);
            stops.push(
                json!({"name":"piano-phrase","at":seated,"view_turns":turn,"home_activity":held}),
            );
        }
        let saved = w.to_json()?;
        w = w.restore_json(&saved)?;
        if w.to_json()? != saved {
            return Err("furniture session changed while reloading".into());
        }
        if !w.leave_home_activity() {
            return Err("cannot stand at the furniture".into());
        }
        let mut leave = watch(group, "leave", false, pos(&w));
        leave["from"] = json!(seated);
        if group.kind == ActivityKind::Study {
            leave["text"] = json!(ENTRY);
            leave["revision"] = json!(1);
        }
        stops.push(json!({"name":format!("{label}-left"),"at":pos(&w),"view_turns":turn,"home_activity":leave}));
        // End at the entrance-side camera square after visiting the actual room supports.
        if group.kind == ActivityKind::Study {
            transfer_notebook(&mut w, group, floor, &mut stops)?;
        }
        program.push(json!({"kind":group.kind,"anchor":fixture,"working_square":before,"active_square":seated,"view_turns":turn,
            "rug":group.rug,"fixtures":group.fixtures.iter().map(|f|json!({"role":format!("{:?}",f.role),"at":at(f.point,room.level),"approach":f.approach,"facing":f.facing})).collect::<Vec<_>>() }));
    }
    walk(&mut w, floor, observer.point)?;
    stops.push(json!({"name":"room-from-entrance","at":observer,"view_turns":0}));
    out.route(&w, "activity-route", stops);
    out.report = json!({"seed":w.seed(),"generator":w.generation_version(),"building":building.id,"entrance":room.entrance,
        "room_first_square":room.cells[0],"area":room.cells.len(),"activities":program});
    Ok(out)
}

fn watch(group: &ActivityGroup, action: &str, using: bool, position: StoreyPosition) -> Value {
    let mut obj =
        json!({"kind":group.kind,"fixture":at(group.anchor, position.level),"using":using});
    if !action.is_empty() {
        obj["action"] = json!(action);
    }
    obj
}

fn fetch_meal(
    w: &mut Sandbox,
    b: &BuildingPlan,
    room: &UpperRoom,
    floor: &FloorPlan,
    stops: &mut Vec<Value>,
) -> Result<ItemKind, E> {
    let unit = b
        .dwellings
        .iter()
        .find(|u| u.entrance == room.entrance)
        .ok_or("no signed home for dining")?;
    let accessible = paths(w, floor);
    let cupboard = room.pantry.as_ref();
    let mut bins = w.active_stock();
    bins.sort_by_key(|bin| !cupboard.is_some_and(|c| c.point == bin.at.point));
    for bin in bins
        .into_iter()
        .filter(|bin| bin.room == RoomKind::Kitchen && unit.cells.contains(&bin.at.point))
    {
        let Some(item) = bin
            .stacks
            .iter()
            .filter(|item| item.item.is_food() && item.quantity > 0)
            .max_by_key(|item| item.quantity)
            .map(|s| s.item)
        else {
            continue;
        };
        let support = cupboard.filter(|c| c.point == bin.at.point);
        for p in adjacent(bin.at.point) {
            if support.is_some_and(|c| c.approach != p) {
                continue;
            }
            if !accessible.contains_key(&p) || floor.edge_between(p, bin.at.point).is_some() {
                continue;
            }
            walk(w, floor, p)?;
            if w.stock_within_reach().iter().any(|c| c.at == bin.at) {
                upper_visit::input(w, bin.at, item, true, "food-from-own-kitchen", stops)?;
                if let Some(checkpoint) = stops.last_mut() {
                    checkpoint["shop_stock"]["shared_pantry"] = json!(true);
                }
                return Ok(item);
            }
        }
    }
    Err("no reachable food in this household's kitchen".into())
}

fn transfer_notebook(
    w: &mut Sandbox,
    g: &ActivityGroup,
    floor: &FloorPlan,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    let Some(drawer) = g.fixtures.iter().find(|f| f.role == ActivityRole::LampDesk) else {
        return Ok(());
    };
    let Some(file) = g
        .fixtures
        .iter()
        .find(|f| f.role == ActivityRole::FileCabinet)
    else {
        return Ok(());
    };
    let target = at(drawer.point, floor.level);
    let bin = w
        .stock_on_floor(floor.level)
        .into_iter()
        .find(|b| b.at == target)
        .ok_or("desk has no stock")?;
    let item = bin
        .stacks
        .iter()
        .find(|s| s.item == ItemKind::Notebook)
        .or(bin.stacks.first())
        .ok_or("desk drawer is empty")?
        .item;
    walk(w, floor, drawer.approach)?;
    upper_visit::input(w, target, item, true, "desk-item-taken", stops)?;
    walk(w, floor, file.approach)?;
    upper_visit::input(
        w,
        at(file.point, floor.level),
        item,
        false,
        "file-item-stored",
        stops,
    )?;
    Ok(())
}
