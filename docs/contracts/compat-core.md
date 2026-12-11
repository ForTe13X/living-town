# Selected compatibility core contracts

This crate is a private research implementation of selected inspected methods. It is not a complete survival simulation or a claim of full game equivalence. A formula implemented from disassembly becomes admitted only after its genuine Java-bytecode oracle vectors pass.

Reference JAR SHA-256: `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`. Evidence is under `../zomboid-bevy-research/evidence/private-bytecode/` relative to the implementation workspace.

## Action boundaries

`actions::BaseAction` retains scalar fields of `zombie.characters.CharacterTimedActions.BaseAction`. Constructor defaults are current=-2f, last=-1f, prev=0f, max=60, delta=0f, other modeled primitive fields false. `update(multiplier)` preserves f32 operation order, history assignment, negative-time clamping and -1/0 duration handling. Its multiplier is the observed result of GameTime.getMultiplier, not a substitute fixed-step clock. Progress UI, character animation and sound callbacks are external host behavior.

`reset()` intentionally clears only current time and force flags; history, delta, started and wait remain. `start()` clears force flags and does not set started; the original caller manages that field. `set_job_delta` does not clamp its input. `finished()` does not interpret the force-complete flag. Adapters must preserve these distinctions rather than infer behavior from method names.

`actions::ServerAction` models Action.set's signed-byte ID allocation and Action.setTimeData's server milliseconds, f32→long truncation/saturation, negative-duration fallback and wrapping end-time addition. `update` models the accepted/action-end/perform-result state gate in ActionManager; network packets and logging are external. Client progress and server completion are separate clocks. `network_duration` models the narrowed adjusted Lua duration's -1 sentinel and ×20 conversion; full Lua callback conversion is outside this helper.

`actions::LuaAction` models the original Java wrapper's start/update/valid/perform/complete/stop ordering with non-mutating callback results recorded as host inputs. The transaction starts at signed byte -1; its Lua table maxTime begins as the constructor's Double. Base update happens before the Lua update event. Automatic client synchronization can set force flags and replace the -1 duration using an integer network duration divided by 20f, with the table receiving widened float and Java maxTime receiving truncating float→int. Client stop removes the transaction and sends cancellation for a nonzero ID; only automatic client stop clears started. Visual UI/animation/sound host calls and actual network packet contents remain outside this callback projection.

`NetDurationInputs` and `net_duration_projection` model original NetTimedAction protected-call branches: missing action, failed duration/adjustment, Double→float narrowing before adjustment, the -1 sentinel and ×20 conversion, and Boolean/null completion results. Ordered callback events identify the boundary. This is the original Java wrapper behavior under controlled Lua return values, separate from the actual Lua-method oracle below.

## Inventory boundaries

`floating_point_correction`, `CapacityContext::get` and `effective_capacity` preserve inspected bytecode branches and float/integer conversion order. Character/corpse/floor refer to the container parent/type; `actor_present` separately describes the argument supplying traits.

`InventoryGraph` distinguishes object identity (`ObjectKey`) from game ID (`Item.id`). Its selected AddItem overload does not enforce capacity. It checks containing-item ancestry by ID, returns an existing object for duplicate ID, and records dirty-slice, old-container removal, processing registration, parent callback, item callback and hot-save calls in observed order. Remove matches by identity and performs remove-from-hands before searching, then before-remove, list removal, container nulling, dirty flags, parent callback and hot-save. Character ownership can come from a containing bag's ancestor; the actual helper visits at most sixteen containers and stops when returning to the original container.

The graph records non-mutating callback boundaries. A callback which changes containers/items, exceptions from host callbacks, concurrent mutations and specialized container overloads are not admitted by this graph model. The inspected ancestry check returns false immediately for ID -1, compares container IDs as well as containing-item IDs, and terminates repeated-container traversal with false.

`inventory::ItemUseState::apply` separately implements InventoryItem.Use's decrement, replacement creation, metadata copying, synchronization and direct depleted-list removal path. The replacement factory, condition-state copying and external packet effects are explicit recorded host boundaries. Keep-on-deplete is the actual inverse of the script disappear flag. Controlled HandWeapon subclass fixtures exercise the original Use instanceof branch; they do not execute the complete original HandWeapon implementation.

## Survival and time boundaries

`survival::timed_action_modifier` iterates nodes in input order, preserves separate f32 operations and applies hand/forearm/upper-arm weights. It does not clamp the result. `body_multipliers` computes f32 squares and weighted terms before widening them to f64 accumulators. Neither helper advances the full thermoregulator, body damage, thirst or food model.

`time::TimeMultiplier` is a host-input boundary for observed sequential f32 multiplication, offline-sleep special case, time-delta conversion and hour increment. `ReferenceTimeInputs` adds the inspected server/client fast-forward and sleep selectors, 30/minutes-per-day conversion and f32 world-age arithmetic before f64 widening. Its time-of-day update is the isolated GameTime.update arithmetic fragment; even freeze adds positive zero, so negative-zero input becomes positive zero. It does not advance the entire event/calendar/network state.

`survival::StatCell` represents a single Map<CharacterStat,Float> entry and its default fallback. Set clamps through comparison-based PZMath semantics, stores even unchanged values, and returns the Java float comparison change result. Add performs one f32 addition; remove negates then adds. Above-minimum negates the minimum predicate rather than using a greater-than test, which matters for NaN. Full stat-map serialization and synchronized network packets remain external boundaries.

`survival::adjusted_action_duration` implements the installed Lua method's double arithmetic with Java-returned float pains/temperature widened before Lua operations. `drink` and `drink_duration` implement selected original Lua consume boundaries. Their genuine installed-Kahlua/literal-Lua oracle comparison passes the admitted corpus. The missing `Stats.getSickness` host method is represented explicitly; a controlled alias is a fixture boundary rather than a game fix. Seventeen fixtures establish that thirst removal and synchronization occur before the missing-method failure. Full fluid mixing/amount side effects and external inventory mutation remain outside the scalar drink model. Fixture iteration counts over 100,000 return an explicit unsupported error instead of a purported matching result.

## Oracle evaluator

`evaluate_vector(family: &str, input: &serde_json::Value) -> Result<Value, String>` accepts `cent`, `capacity`, `effective_capacity`, `base_action`, `thermal_action`, `body_multiplier`, `inventory_trace`, `net_action`, `time_multiplier`, `stats_trace`, `item_use`, `pain_duration`, `drink`, `drink_duration`, `lua_action`, `net_duration`. Unknown families return an unsupported-family error. Raw f32/f64 bits use eight/sixteen hex digits. Longs use decimal strings. Float arithmetic is not reordered or fused deliberately.

`base_action` input has `initial` fields `current,last,prev,delta,max,wait,started,force_stop,force_complete`, and `steps`. Supported operations: update (multiplier), reset, reset_delta, set_delta (value), wait (wait), force_stop, force_complete, start, started (value). Output contains one state after each step; no implicit initial state.

`inventory_trace` receives ordered `containers`, `items`, `ops`; names and keys are strings. Output preserves their input ordering. Callback events are per-operation ordered arrays. `current_cell` defaults true and controls the processing-registration callback boundary.

`net_action` receives last_id, start_ms, duration, fallback_ms, steps. Steps accept, reject, update (now_ms, perform), set_time (start_ms,duration,fallback_ms). Each state records ID allocator state, transaction state, all time fields and whether perform was invoked.

## Verification status

Five unit tests cover sentinel/reset separation, ID wrap/clock gates, custom capacity correction, identity versus ID, callback ordering and thermal thresholds/mixed precision. Standalone Clippy passed with warnings denied.

The private genuine-bytecode corpus comparison passed 2,142/2,142 core vectors in both debug and release: cent 728, capacity 144, effective capacity 592, base action 49, thermal action 100, body multipliers 45, server action 26, inventory traces 12, GameTime 89, Stats 86, ItemUse 122, Java Lua-action wrapper 63 and network duration/perform 86. The genuine Kahlua/literal-Lua corpus separately passed 936/936 in both builds: pain duration 400, drink 516, drink duration 20. Total selected core comparison: 3,078 passing vectors. Its transport defaults use 30 minutes/day, matching the oracle setup; defaults are fixture initialization rather than a universal gameplay option. These are bounded corpus results, not complete engine equivalence.
