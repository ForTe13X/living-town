use crate::actions::{BaseAction, ServerAction, TransactionState};
use crate::inventory::{
    CapacityContext, CapacityTraits, Container, InventoryGraph, Item, ParentKind,
};
use crate::survival::{ThermalNode, ThermalPart};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn hex(value: f32) -> Value {
    json!(format!("{:08x}", value.to_bits()))
}
fn double_hex(value: f64) -> Value {
    json!(format!("{:016x}", value.to_bits()))
}

fn float(value: &Value) -> Result<f32, String> {
    let raw = value.as_str().ok_or("expected raw f32 hex string")?;
    if raw.len() != 8 {
        return Err("f32 hex must have eight digits".into());
    }
    Ok(f32::from_bits(
        u32::from_str_radix(raw, 16).map_err(|error| error.to_string())?,
    ))
}

fn double(value: &Value) -> Result<f64, String> {
    let raw = value.as_str().ok_or("expected raw f64 hex string")?;
    if raw.len() != 16 {
        return Err("f64 hex must have sixteen digits".into());
    }
    Ok(f64::from_bits(
        u64::from_str_radix(raw, 16).map_err(|error| error.to_string())?,
    ))
}

fn optional_float(value: &Value, field: &str, default: f32) -> Result<f32, String> {
    value.get(field).map(float).unwrap_or(Ok(default))
}

fn int(value: &Value, field: &str, default: i32) -> Result<i32, String> {
    match value.get(field) {
        Some(value) => value
            .as_i64()
            .and_then(|number| i32::try_from(number).ok())
            .ok_or_else(|| format!("expected i32 {field}")),
        None => Ok(default),
    }
}

fn long(value: &Value, field: &str, default: i64) -> Result<i64, String> {
    match value.get(field) {
        Some(value) => match value.as_str() {
            Some(text) => text.parse::<i64>().map_err(|error| error.to_string()),
            None => value
                .as_i64()
                .ok_or_else(|| format!("expected i64 string {field}")),
        },
        None => Ok(default),
    }
}

fn boolean(value: &Value, field: &str, default: bool) -> bool {
    value.get(field).and_then(Value::as_bool).unwrap_or(default)
}

fn array<'a>(value: &'a Value, field: &str) -> Result<&'a Vec<Value>, String> {
    value
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("expected array {field}"))
}

fn string<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("expected string {field}"))
}

fn context(input: &Value) -> Result<CapacityContext, String> {
    Ok(CapacityContext {
        capacity: int(input, "capacity", 50)?,
        occupied: boolean(input, "occupied", false),
        vehicle: boolean(input, "vehicle", false),
        containing: boolean(input, "containing", false),
    })
}

fn action_state(action: &BaseAction) -> Value {
    json!({"current":hex(action.current_time),"last":hex(action.last_time),
        "prev":hex(action.prev_last_time),"delta":hex(action.delta),"max":action.max_time,
        "wait":action.wait_for_finished,"started":action.started,"force_stop":action.force_stop,
        "force_complete":action.force_complete,"finished":action.finished(),"stalled":action.has_stalled()})
}

fn action_vector(input: &Value) -> Result<Value, String> {
    let initial = input.get("initial").unwrap_or(input);
    let mut action = BaseAction::default();
    action.current_time = optional_float(initial, "current", action.current_time)?;
    action.last_time = optional_float(initial, "last", action.last_time)?;
    action.prev_last_time = optional_float(initial, "prev", action.prev_last_time)?;
    action.delta = optional_float(initial, "delta", action.delta)?;
    action.max_time = int(initial, "max", int(initial, "max_time", action.max_time)?)?;
    action.wait_for_finished = boolean(initial, "wait", false);
    action.started = boolean(initial, "started", false);
    action.force_stop = boolean(initial, "force_stop", false);
    action.force_complete = boolean(initial, "force_complete", false);
    let mut states = vec![];
    for step in array(input, "steps")? {
        match step.get("op").and_then(Value::as_str).unwrap_or("update") {
            "update" => action.update(optional_float(step, "multiplier", 1.0)?),
            "reset" => action.reset(),
            "reset_delta" => action.reset_job_delta(),
            "set_delta" => action.set_job_delta(float(&step["value"])?),
            "wait" => action.wait_for_finished = boolean(step, "wait", true),
            "force_stop" => action.force_stop = true,
            "force_complete" => action.force_complete = true,
            "start" => action.start(),
            "started" => action.started = boolean(step, "value", true),
            op => return Err(format!("unknown BaseAction operation {op}")),
        }
        states.push(action_state(&action));
    }
    Ok(json!({"states":states}))
}

fn parent(value: &str) -> Result<ParentKind, String> {
    Ok(match value {
        "none" => ParentKind::None,
        "object" => ParentKind::Object,
        "character" => ParentKind::Character,
        "corpse" => ParentKind::Corpse,
        "mannequin" => ParentKind::Mannequin,
        "trough" => ParentKind::FeedingTrough,
        _ => return Err(format!("unknown inventory parent {value}")),
    })
}

fn inventory_trace(input: &Value) -> Result<Value, String> {
    let containers = array(input, "containers")?;
    let items = array(input, "items")?;
    let mut graph = InventoryGraph {
        current_cell: boolean(input, "current_cell", true),
        ..Default::default()
    };
    let mut container_names = BTreeMap::new();
    let mut item_names = BTreeMap::new();
    let mut container_ids = BTreeMap::new();
    let mut item_ids = BTreeMap::new();
    for (index, value) in containers.iter().enumerate() {
        let key = index as u32;
        let name = string(value, "name")?.to_owned();
        if container_ids.insert(name.clone(), key).is_some() {
            return Err("duplicate container name".into());
        }
        container_names.insert(key, name);
    }
    for (index, value) in items.iter().enumerate() {
        let key = index as u32;
        let name = string(value, "key")?.to_owned();
        if item_ids.insert(name.clone(), key).is_some() {
            return Err("duplicate item key".into());
        }
        item_names.insert(key, name);
        let owner = value
            .get("owner")
            .and_then(Value::as_str)
            .map(|name| container_ids.get(name).copied().ok_or("unknown owner"))
            .transpose()?;
        graph.items.insert(
            key,
            Item {
                key,
                id: int(value, "id", index as i32)?,
                container: owner,
                uses: 1,
            },
        );
    }
    for (index, value) in containers.iter().enumerate() {
        let key = index as u32;
        let containing_item = value
            .get("containing")
            .and_then(Value::as_str)
            .map(|name| item_ids.get(name).copied().ok_or("unknown containing item"))
            .transpose()?;
        let member_items = graph
            .items
            .iter()
            .filter(|(_, item)| item.container == Some(key))
            .map(|(key, _)| *key)
            .collect();
        graph.containers.insert(
            key,
            Container {
                key,
                id: int(value, "id", -1)?,
                parent: parent(
                    value
                        .get("parent")
                        .and_then(Value::as_str)
                        .unwrap_or("none"),
                )?,
                containing_item,
                items: member_items,
                dirty: false,
                draw_dirty: false,
            },
        );
    }
    let mut states = vec![];
    for operation in array(input, "ops")? {
        graph.events.clear();
        let target = *container_ids
            .get(string(operation, "container")?)
            .ok_or("unknown target container")?;
        let item = operation
            .get("item")
            .filter(|value| !value.is_null())
            .map(|value| {
                value
                    .as_str()
                    .and_then(|name| item_ids.get(name))
                    .copied()
                    .ok_or("unknown operation item")
            })
            .transpose()?;
        let result = match string(operation, "op")? {
            "add" => graph.add(target, item)?,
            "remove" => {
                graph.remove(target, item)?;
                None
            }
            op => return Err(format!("unknown inventory operation {op}")),
        };
        let events = graph
            .events
            .iter()
            .map(|event| {
                let container = &container_names[&event.container];
                let item = event
                    .item
                    .map(|key| item_names[&key].as_str())
                    .unwrap_or("null");
                match event.kind.as_str() {
                    "cycle_rejected" => "error:cycle".to_owned(),
                    "duplicate_id" => "error:duplicate".to_owned(),
                    "dirty_slice" => format!("dirty_slice:{container}"),
                    "remove_hands" => format!("remove_hands:{item}"),
                    "before_remove" => format!("before_remove:{item}:{container}"),
                    "process_item" => format!("process:{item}"),
                    "added_to_container" => format!("added:{item}:{container}"),
                    "hot_save" => format!("hot_save:{container}"),
                    "food_added" => format!("trough_added:{container}"),
                    "food_removed" => format!("trough_removed:{container}"),
                    "corpse_clothing" => format!("corpse_clothing:{item}"),
                    "mannequin_clothing" => format!("mannequin_clothing:{item}"),
                    unknown => format!("unknown:{unknown}"),
                }
            })
            .collect::<Vec<_>>();
        let containers = container_names.iter().map(|(key,name)| {
            let container=&graph.containers[key];
            json!({"name":name,"items":container.items.iter().map(|key| &item_names[key]).collect::<Vec<_>>(),"dirty":container.dirty,"draw_dirty":container.draw_dirty})
        }).collect::<Vec<_>>();
        let owners = item_names.iter().map(|(key,name)| json!({"key":name,"owner":graph.items[key].container.map(|key| &container_names[&key])})).collect::<Vec<_>>();
        states.push(json!({"result":result.map(|key| &item_names[&key]),"containers":containers,"owners":owners,"events":events}));
    }
    Ok(json!({"states":states}))
}

fn net_action(input: &Value) -> Result<Value, String> {
    let mut last_id = int(input, "last_id", 0)? as i8;
    let mut action = ServerAction::new(
        &mut last_id,
        long(input, "start_ms", 0)?,
        float(&input["duration"])?,
        long(input, "fallback_ms", 60000)?,
    );
    let mut states = vec![];
    for step in array(input, "steps")? {
        let mut performed = false;
        match string(step, "op")? {
            "accept" => action.state = TransactionState::Accept,
            "reject" => action.state = TransactionState::Reject,
            "update" => {
                performed = action.update(long(step, "now_ms", 0)?, boolean(step, "perform", true))
            }
            "set_time" => action.set_time_data(
                long(step, "start_ms", 0)?,
                float(&step["duration"])?,
                long(step, "fallback_ms", 60000)?,
            ),
            op => return Err(format!("unknown network action operation {op}")),
        }
        states.push(json!({"id":action.id,"last_id":last_id,"state":format!("{:?}",action.state),"start_ms":action.start_time.to_string(),"duration":action.duration.to_string(),"end_ms":action.end_time.to_string(),"performed":performed}));
    }
    Ok(json!({"states":states}))
}

/// Evaluates an admitted oracle family using raw-bit JSON transport.
pub fn evaluate_vector(family: &str, input: &Value) -> Result<Value, String> {
    match family {
        "footstep_surface" => {
            #[derive(serde::Deserialize)]
            struct Surface {
                listener_below: bool,
                snow: bool,
                stairs: bool,
                materials: Vec<Option<String>>,
                broken_glass: bool,
                tilesets: Vec<String>,
            }
            let s: Surface = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
            let below = if let Some(raw) = input.get("players") {
                let slots = raw
                    .as_array()
                    .ok_or("expected listener slots")?
                    .iter()
                    .map(|p| {
                        if p.is_null() {
                            return Ok(None);
                        }
                        Ok::<_, String>(Some(crate::footstep_surface::Listener {
                            is_self: p["is_self"].as_bool().ok_or("expected self flag")?,
                            deaf: p["deaf"].as_bool().ok_or("expected hearing flag")?,
                            z: float(&p["z"])?,
                        }))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let count = input["listener_count"]
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or("expected listener count")?;
                let result = crate::footstep_surface::listener_below(
                    count,
                    float(&input["actor_z"])?,
                    &slots,
                );
                if result != s.listener_below {
                    return Err("listener storey selection differs".into());
                }
                result
            } else {
                s.listener_below
            };
            let base = crate::footstep_surface::base_material(
                below,
                s.snow,
                s.stairs,
                s.materials.last().and_then(|m| m.as_deref()),
            );
            let overlay = crate::footstep_surface::overlay_material(
                s.broken_glass,
                s.tilesets.iter().map(String::as_str),
                float(&input["puddles"])?,
            );
            Ok(json!({"base":base,"overlay":overlay}))
        }
        "wall_distance" => {
            #[derive(serde::Deserialize)]
            struct ListenerWalls {
                gaps: [Option<u8>; 4],
                outside: bool,
                exterior_only: bool,
            }
            let d: ListenerWalls =
                serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
            if d.gaps.iter().flatten().any(|&gap| gap > 31) {
                return Err("wall outside the four-chunk search".into());
            }
            Ok(
                json!({"value": crate::wall_distance::wall_distance(d.gaps, d.outside, d.exterior_only)}),
            )
        }
        "window_alpha" => {
            let opposite = match &input["opposite"] {
                Value::Null => None,
                value => Some(float(value)?),
            };
            let delta = match &input["delta"] {
                Value::Null => None,
                pair => Some([float(&pair[0])?, float(&pair[1])?]),
            };
            let alpha = crate::window_alpha::window_target_alpha(
                float(&input["previous"])?,
                opposite,
                input["cutaway"].as_bool().ok_or("missing cutaway flag")?,
                delta,
            );
            Ok(json!({"alpha":hex(alpha)}))
        }
        "interior_sound" => {
            use crate::interior_sound::{CELLS, inside_fraction};
            let encoded = string(input, "grid")?;
            if encoded.len() != CELLS || !encoded.is_ascii() {
                return Err("expected 18 by 18 grid of hex digits".into());
            }
            let mut grid = [0; CELLS];
            for (mask, digit) in grid.iter_mut().zip(encoded.chars()) {
                *mask = digit.to_digit(16).ok_or("invalid acoustic tile")? as u8;
            }
            Ok(json!({"fraction": hex(inside_fraction(&grid))}))
        }
        "stair_height" => {
            #[derive(serde::Deserialize)]
            struct Tile {
                level: i32,
                mask: u8,
                chunk: bool,
                direction: u8,
                low: i8,
                high: i8,
            }
            let d: Tile = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
            let slope = crate::stairs::Slope {
                direction: d.direction,
                low: d.low,
                high: d.high,
            };
            let z = crate::stairs::apparent_z(
                d.level,
                d.mask,
                float(&input["x"])?,
                float(&input["y"])?,
                d.chunk,
                slope,
            );
            Ok(json!({"z":hex(z)}))
        }
        "square_floor_support" => {
            #[derive(serde::Deserialize)]
            struct Square {
                mask: u8,
                solid: bool,
                slope: bool,
                cached: Option<bool>,
            }
            let d: Square = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
            let supported = crate::stairs::floor_support(d.cached, d.solid, d.mask, d.slope);
            Ok(json!({"supported":supported,"cached":true}))
        }
        "building_distance" | "building_blackout" => {
            let rooms: Vec<Vec<[i32; 4]>> = serde_json::from_value(input["rooms"].clone())
                .map_err(|error| error.to_string())?;
            let query = [float(&input["x"])?, float(&input["y"])?];
            if family == "building_blackout" {
                let previous = input["previous"]
                    .as_bool()
                    .ok_or("expected previous membership")?;
                let candidate = input["candidate"]
                    .as_bool()
                    .ok_or("expected candidate flag")?;
                let hit = crate::room_distance::building_closest_point(&rooms, query, [0.0; 2]);
                let blacked =
                    crate::room_distance::collapsed_building_is_black(candidate, hit.squared);
                return Ok(json!({"blacked":blacked,"changed":blacked != previous}));
            }
            let original = [float(&input["original"][0])?, float(&input["original"][1])?];
            let hit = crate::room_distance::building_closest_point(&rooms, query, original);
            Ok(
                json!({"squared":hex(hit.squared),"x":hex(hit.position[0]),"y":hex(hit.position[1])}),
            )
        }
        "door_lock" => {
            #[derive(serde::Deserialize)]
            struct Draw {
                option: i32,
                percent: u8,
                third: u8,
                forced: bool,
                open: bool,
            }
            let d: Draw = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
            if d.percent >= 100 || d.third >= 3 {
                return Err("Door draw out of range".into());
            }
            let state =
                crate::doors::sprite_door_lock(d.option, d.percent, d.third, d.forced, d.open);
            Ok(json!({"locked":state.locked, "keyed":state.keyed,
                "percent_draws":u8::from(state.used_percent), "third_draws":u8::from(state.used_third)}))
        }
        "net_duration" => {
            let complete = match input
                .get("complete_result")
                .and_then(Value::as_str)
                .unwrap_or("true")
            {
                "true" => Some(true),
                "false" => Some(false),
                "nil" => None,
                value => return Err(format!("unsupported complete result {value}")),
            };
            let (duration, performed, events) =
                crate::actions::net_duration_projection(crate::actions::NetDurationInputs {
                    action_present: boolean(input, "action_present", true),
                    server: boolean(input, "server", false),
                    success: boolean(input, "success", true),
                    duration: double(&input["duration"])?,
                    adjust_success: boolean(input, "adjust_success", true),
                    adjusted: double(&input["adjusted"])?,
                    complete_result: complete,
                });
            Ok(json!({"duration":hex(duration),"performed":performed,"events":events}))
        }
        "lua_action" => {
            let initial = input.get("initial").unwrap_or(&Value::Null);
            let mut base = BaseAction::default();
            base.current_time = optional_float(initial, "current", base.current_time)?;
            base.last_time = optional_float(initial, "last", base.last_time)?;
            base.prev_last_time = optional_float(initial, "prev", base.prev_last_time)?;
            base.delta = optional_float(initial, "delta", base.delta)?;
            base.max_time = int(initial, "max", 60)?;
            base.wait_for_finished = boolean(initial, "wait", false);
            base.started = boolean(initial, "started", false);
            base.force_stop = boolean(initial, "force_stop", false);
            base.force_complete = boolean(initial, "force_complete", false);
            let table_max = Some(base.max_time as f64);
            let mut action = crate::actions::LuaAction {
                base,
                client: boolean(input, "client", false),
                custom_sync: boolean(input, "custom_sync", false),
                transaction_id: -1,
                table_max,
                events: vec![],
            };
            let mut states = vec![];
            for step in array(input, "steps")? {
                action.events.clear();
                let mut valid = None;
                match string(step, "op")? {
                    "valid" => {
                        action.events.push("lua:isValid".into());
                        valid = Some(
                            input
                                .get("valid_return")
                                .and_then(Value::as_str)
                                .unwrap_or("true")
                                == "true",
                        )
                    }
                    "start" => action.start(int(step, "created_id", 1)? as i8),
                    "update" => action.update(
                        optional_float(step, "multiplier", 1.0)?,
                        boolean(step, "done", false),
                        boolean(step, "rejected", false),
                        int(step, "net_duration", 0)?,
                        boolean(step, "looped", false),
                    ),
                    "perform" => action.perform(),
                    "complete" => action.complete(),
                    "stop" => action.stop(),
                    op => return Err(format!("unsupported LuaAction operation {op}")),
                }
                states.push(json!({"current":hex(action.base.current_time),"last":hex(action.base.last_time),"prev":hex(action.base.prev_last_time),"delta":hex(action.base.delta),"max":action.base.max_time,"wait":action.base.wait_for_finished,"started":action.base.started,"force_stop":action.base.force_stop,"force_complete":action.base.force_complete,"transaction_id":action.transaction_id,"valid":valid,"table_max":action.table_max.map(double_hex),"events":action.events}));
            }
            Ok(json!({"states":states}))
        }
        "drink_duration" => Ok(
            json!({"value":double_hex(crate::survival::drink_duration(double(&input["uses"])?,boolean(input,"instant",false)))}),
        ),
        "drink" => {
            let result = crate::survival::drink(crate::survival::DrinkInputs {
                uses: double(&input["uses"])?,
                percentage: double(&input["percentage"])?,
                thirst: float(&input["thirst"])?,
                poison: optional_float(input, "poison", 0.0)?,
                sickness: optional_float(input, "sickness", 0.0)?,
                fluid: float(&input["fluid"])?,
                owned: boolean(input, "owned", true),
                tainted: boolean(input, "tainted", false),
                iron_gut: boolean(input, "iron_gut", false),
                weak_stomach: boolean(input, "weak_stomach", false),
                server: boolean(input, "server", false),
                stats_has_sickness: boolean(input, "stats_has_sickness", false),
            })?;
            Ok(
                json!({"thirst":hex(result.thirst),"poison":hex(result.poison),"fluid":hex(result.fluid),"events":result.events,"exception":result.exception}),
            )
        }
        "item_use" => {
            let colors = match input.get("colors") {
                Some(value) => value.as_array().ok_or("expected array colors")?.clone(),
                None => vec![json!("3f800000"); 3],
            };
            if colors.len() != 3 {
                return Err("item colors need three components".into());
            }
            let config = crate::inventory::UseConfig {
                disappear: boolean(input, "disappear", false),
                parent: parent(
                    input
                        .get("parent")
                        .and_then(Value::as_str)
                        .unwrap_or("object"),
                )?,
                hand_weapon: boolean(input, "hand_weapon", false),
                replace_on_use: input
                    .get("replace_on_use")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                module: input
                    .get("module")
                    .and_then(Value::as_str)
                    .unwrap_or("Base")
                    .to_owned(),
                favorite: boolean(input, "favorite", false),
                model_index: int(input, "model_index", 0)?,
                colors: [float(&colors[0])?, float(&colors[1])?, float(&colors[2])?],
                factory_success: boolean(input, "factory_success", false),
                server: boolean(input, "server", false),
            };
            let mut state = crate::inventory::ItemUseState::new(
                int(input, "uses", 1)?,
                boolean(input, "owned", false),
            );
            let mut states = vec![];
            for step in array(input, "steps")? {
                state.apply(
                    &config,
                    boolean(step, "force", false),
                    boolean(step, "ignore_replace", false),
                    boolean(step, "sync", false),
                );
                let replacements=state.replacements.iter().map(|item|json!({"key":item.key,"type":item.full_type,"colors":item.colors.iter().map(|value|hex(*value)).collect::<Vec<_>>(),"custom_color":item.custom_color,"model_index":item.model_index,"favorite":item.favorite})).collect::<Vec<_>>();
                states.push(json!({"uses":state.uses,"owned":state.owned,"container_items":state.container_items,"replacements":replacements,"events":state.events}));
            }
            Ok(json!({"states":states}))
        }
        "pain_duration" => {
            let pains = array(input, "pains")?
                .iter()
                .map(float)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(
                json!({"value":double_hex(crate::survival::adjusted_action_duration(
                    double(&input["max_time"])?,int(input,"unhappy",0)?,int(input,"drunk",0)?,&pains,
                    boolean(input,"ignore_hands",false),optional_float(input,"temp_modifier",1.0)?,
                ))}),
            )
        }
        "stats_trace" => {
            let definition = match input.get("stat").and_then(Value::as_str) {
                Some("THIRST") => crate::survival::StatDefinition {
                    minimum: 0.0,
                    maximum: 1.0,
                    default_value: 0.0,
                },
                Some("PAIN") => crate::survival::StatDefinition {
                    minimum: 0.0,
                    maximum: 100.0,
                    default_value: 0.0,
                },
                Some(unknown) => return Err(format!("unsupported stat definition {unknown}")),
                None => crate::survival::StatDefinition {
                    minimum: optional_float(input, "min", 0.0)?,
                    maximum: optional_float(input, "max", 1.0)?,
                    default_value: optional_float(input, "default", 0.0)?,
                },
            };
            let mut cell = crate::survival::StatCell {
                definition,
                stored: input
                    .get("initial")
                    .filter(|value| !value.is_null())
                    .map(float)
                    .transpose()?,
            };
            let mut states = vec![];
            for step in array(input, "steps")? {
                let changed = match string(step, "op")? {
                    "set" => cell.set(float(&step["value"])?),
                    "add" => cell.add(float(&step["value"])?),
                    "remove" => cell.remove(float(&step["value"])?),
                    "reset" => cell.reset(),
                    op => return Err(format!("unknown Stats operation {op}")),
                };
                states.push(json!({"value":hex(cell.get()),"changed":changed,"at_min":cell.is_at_minimum(),"at_max":cell.is_at_maximum(),"above_min":cell.is_above_minimum()}));
            }
            Ok(json!({"states":states}))
        }
        "time_multiplier" => {
            let time = crate::time::ReferenceTimeInputs {
                server: boolean(input, "server", false),
                client: boolean(input, "client", false),
                player_present: boolean(input, "player_present", true),
                all_asleep: boolean(input, "all_asleep", false),
                lock_fps: int(input, "lock_fps", 60)?,
                server_fast: boolean(input, "server_fast", false),
                client_fast: boolean(input, "client_fast", false),
                ingame: boolean(input, "ingame", true),
                fast_forward: input.get("fast_forward").map(double).unwrap_or(Ok(40.0))?,
                minutes_per_day: optional_float(input, "minutes_per_day", 30.0)?,
                multiplier: optional_float(input, "multiplier", 1.0)?,
                fps_multiplier: optional_float(input, "fps_multiplier", 1.0)?,
                bias: optional_float(input, "bias", 1.0)?,
                per_object: optional_float(input, "per_object", 1.0)?,
                slow_motion: optional_float(input, "slow_motion", 1.0)?,
                time_of_day: optional_float(input, "time_of_day", 9.0)?,
                nights: int(input, "nights", 0)?,
                freeze: boolean(input, "freeze", false),
            };
            let context = time.multiplier_context();
            let (increment, new_time) = time.advance_fragment();
            Ok(
                json!({"value":hex(context.get()),"time_delta":hex(context.time_delta_from_multiplier(context.get())),
                "real_seconds":hex(context.real_world_seconds_since_last_update()),"world_age":double_hex(time.world_age_hours()),
                "delta_minutes":hex(time.delta_minutes()),"hour_increment":hex(increment),"new_time_of_day":hex(new_time)}),
            )
        }
        "cent" => Ok(
            json!({"value":hex(crate::inventory::floating_point_correction(float(&input["value"])?))}),
        ),
        "capacity" => Ok(json!({"value":context(input)?.get()})),
        "effective_capacity" => Ok(
            json!({"value":crate::inventory::effective_capacity(context(input)?,CapacityTraits {
                actor_present: boolean(input,"actor_present",true),
                character:boolean(input,"character",false) || input.get("parent").and_then(Value::as_str) == Some("character"),
                corpse:boolean(input,"corpse",false) || input.get("parent").and_then(Value::as_str) == Some("corpse"),floor:boolean(input,"floor",false),
                organized:boolean(input,"organized",false),disorganized:boolean(input,"disorganized",false),
            })}),
        ),
        "base_action" => action_vector(input),
        "thermal_action" => {
            let nodes = array(input, "nodes")?
                .iter()
                .map(|node| {
                    Ok(ThermalNode {
                        skin_celsius: float(&node["skin"])?,
                        skin_surface: float(&node["surface"])?,
                        part: match string(node, "part")? {
                            "hand" => ThermalPart::Hand,
                            "forearm" => ThermalPart::Forearm,
                            "upperarm" => ThermalPart::UpperArm,
                            "other" => ThermalPart::Other,
                            part => return Err(format!("unknown thermal part {part}")),
                        },
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(json!({"value":hex(crate::survival::timed_action_modifier(&nodes))}))
        }
        "body_multiplier" => {
            let body = crate::survival::body_multipliers(
                float(&input["primary"])?,
                float(&input["secondary"])?,
            );
            Ok(
                json!({"fluids":double_hex(body.fluids),"energy":double_hex(body.energy),"fatigue":double_hex(body.fatigue)}),
            )
        }
        "inventory_trace" => inventory_trace(input),
        "net_action" => net_action(input),
        _ => Err(format!("unsupported compat_core family: {family}")),
    }
}
