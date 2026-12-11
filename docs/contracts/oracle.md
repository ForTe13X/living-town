# Oracle vector interchange

Vectors are JSON Lines objects with `family` (string), `case` (stable string), `input` (object), `expected` (object). Float32 fields use lowercase eight-digit raw-bit hex strings; float64 uses sixteen digits. Java long values use decimal strings. Return exceptions by Java simple class name. Preserve ordered arrays and events.

Families initially: numeric, random, string_stream, string_buffer, cent, capacity, effective_capacity, base_action, thermal_action, body_multiplier, net_action. Oracle setup failures are separate errors and must not become expected outputs. Each vector records extraction provenance through the corpus manifest. Method slices are actual Code attributes from the reference JAR with explicit stub boundaries; they are not a full-game oracle.

Schema refinements are coordinated with the reference-harness writer before integration. Root composes the candidate evaluator with workers' public APIs.

## Implemented families

- `numeric`: input `op,a,b`, integers as decimal strings and float arguments as raw-bit hex; output `bits` or `exception`. `string_hash` instead accepts UTF-16 `units`.
- `random`: input `seed` decimal string, optional `pz_id`, and ordered `ops`. Results are `{op,value}` or `{op,exception}`; int/long values decimal strings, float values raw hex, bytes hex, booleans JSON booleans. Final `state` is the JDK 48-bit state decimal string; `pzId` is original wrapper bookkeeping.
- `string_stream` / `string_buffer`: input UTF-16 `units` array or null; output `hex,decoded_units` or `hex,exception`. Decode-only input `{mode:"decode",hex}` yields `decoded_units,consumed` or `exception`.
- `cent`: `{value:f32hex}` → `{value:f32hex}`.
- `capacity`: `{capacity:i32,occupied:bool,vehicle:bool,containing:bool}` → `{value:i32}`.
- `effective_capacity`: same plus optional `parent` (`object`, `none`, `character`, `corpse`), `floor`, `actor_present`, `organized`, `disorganized`. `character`/`corpse` booleans also select parent when `parent` is absent. Trait actor is nonnull by default.
- `base_action`: `{initial:{current,last,prev,delta,max,wait,started,force_stop,force_complete},steps:[...]}`. Float fields raw hex. Steps: `update` with multiplier; `set_delta` with value; `reset`, `reset_delta`, `start`, `force_stop`, `force_complete`; `wait` with wait boolean. Output `states` contains all initial-state fields plus `finished,stalled` after each operation.
- `thermal_action`: `{nodes:[{skin:f32hex,surface:f32hex,part:"hand"|"forearm"|"upperarm"|"other"}]}` → `{value:f32hex}`.
- `body_multiplier`: `{primary:f32hex,secondary:f32hex}` → `{fluids:f64hex,energy:f64hex,fatigue:f64hex}`.
- `net_action`: `{last_id:i32,start_ms:string,duration:f32hex,fallback_ms:string,steps:[...]}`. Steps accept/reject, update with now_ms and perform boolean, set_time with start_ms/duration/fallback_ms. Output after each step: id,last_id,state,start_ms,duration,end_ms,performed. `performed` resets per step. Original manager queue removal means a terminal action does not perform again on later updates.
- `inventory_trace`: containers `{name,id,parent,containing?}`, items `{key,id,owner?}`, ops `{op:"add"|"remove",container,item}`; optional current_cell boolean defaults true. Output per-operation states: result item key/null, ordered containers with items/dirty/draw_dirty, owners, ordered callback event strings. Parent choices additionally include trough/mannequin. Input states deliberately start dirty flags false; original container constructor is outside this fixture.

Oracle families admit selected method behavior only; external stub functions and constructors are documented in `docs/reference-harness.md` and the private projection manifest.

## Extended families

- `time_multiplier`: server/client/player_present/all_asleep, lock_fps, server_fast/client_fast/ingame, fast_forward f64hex, minutes_per_day/multiplier/fps_multiplier/bias/per_object/slow_motion/time_of_day f32hex, nights i32, freeze boolean. Output value/time_delta/real_seconds/delta_minutes/hour_increment/new_time_of_day f32hex and world_age f64hex. World age is observed before advancing time. Freeze sets a +0 increment then the original code still adds it to time.
- `stats_trace`: min/max/default f32hex, initial f32hex or null, steps set/add/remove with value or reset. Optional `stat:"THIRST"|"PAIN"` selects an actual original static definition instead of injected min/max/default. Output per-step value f32hex, changed, at_min, at_max, above_min booleans.
- `item_use`: uses i32, disappear, parent object/character/none, owned, replace_on_use string/null, module, favorite, model_index, colors f32hex triple, factory_success, server, optional hand_weapon and steps force/ignore_replace/sync booleans. Output states uses/owned/container_items/replacements/events. The original item key is `original`; replacements are named replacement1 onward. Metadata setters execute; factory/condition-copy/visual/network implementations are bounded stubs.
- `lua_action`: client/custom_sync, initial BaseAction fields, valid_return true/false/number/nil, steps valid/start/update/perform/complete/stop with multiplier/done/rejected/net_duration/looped as applicable. Output states current,last,prev,delta,max,wait,started,force_stop,force_complete,transaction_id,valid,table_max,events. `started` is the subclass field; initial table max is a Double. Valid callbacks emit `lua:isValid`; update emits `lua:update:<currentbits>` after base progress. Stub-created transaction ID is 1. Base animation cleanup is outside the admitted boundary.
- `net_duration`: action_present/server/success/adjust_success, duration/adjusted f64hex, complete_result true/false/nil. Output duration f32hex, performed boolean and ordered getDuration/adjustMaxTime:<f32hex>/complete callbacks. The original Java methods perform both narrowing conversions and multiplication; Lua callback returns are controlled inputs.
