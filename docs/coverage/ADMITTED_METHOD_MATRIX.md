# R3 admitted method and fixture matrix

This is a **fixture-backed semantic case map**, not instrumented method, instruction or branch coverage. A row identifies the original method or literal Lua function, the observable fields/events compared in its controlled fixture, representative case IDs, semantic branch cases present in that corpus, and important untested branches/dependencies. An exact comparison admits that observation boundary and corpus; it does not prove every possible input or the complete original object's behavior.

The projection retains and hash-verifies **116 original Code attributes** in fifteen classes. Retention does not prove execution. Some supporting methods are not exercised, some execute only behind controlled inputs, and some effects are intentionally outside the comparison schema. In particular, do not infer that all 116 methods or their branches are behaviorally admitted.

## Evidence and interpretation

- Java corpus: ignored `local/reference/oracle-vectors.jsonl`, 5,417 vectors, SHA-256 `46cea5f283f9194339b9b5d35c877c0b1f0c0b4aebe21de623ea5e1abb0a040c`. Its manifest records source/projection/member Code hashes, stub sources and three independent Java process repeats.
- Literal Lua corpus: ignored `local/lua_oracle/lua-vectors.jsonl`, 936 vectors, SHA-256 `09f8a0d8b3c15480aba1cae6a0f12188e2d92dd1a40e56c52366d94b743cd52a`. The Lua manifest records installed file/function/stdlib hashes and three independent installed-Kahlua repeats.
- Reference JAR: SHA-256 `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`.
- Integrated debug/release pass counts and deliberate-corruption results belong to the current `local/reports/` artifacts. This matrix is not a substitute for rerunning those reports against these corpus hashes.
- The case IDs below are actual corpus keys. A family range means all cases in that family, not a claim that each case traverses every listed branch. Inspect the vector's input, ordered steps and expected states to select a concrete example.
- Constructors and callbacks are admitted only for compared state. Native effects, arbitrary callback mutation, exceptions from real host callbacks, network packets and full scene execution remain separate boundaries.

## Java action progress

Class prefix: `zombie/characters/CharacterTimedActions/`. All float fields use raw bits, and traces compare state after each listed operation.

| Original method / descriptor | Fixture IDs and compared semantic cases | Untested or external boundary |
| --- | --- | --- |
| `BaseAction.<init>(Lzombie/characters/IsoGameCharacter;)V` | `base_action-0001`–`0049`; constructor runs before controlled initial field injection. Defaults also feed Lua action fixtures. | Only modeled/observed defaults are admitted; injected fields do not prove default behavior of every constructor field. |
| `BaseAction.update()V` | All 49 base traces; `0008` covers max=-1, `0015` max=0, `0026` NaN current time. Steps include positive, zero, fractional, negative and infinite multipliers; history assignment, negative clamp, sentinel delta and normal delta are compared. Two zero-progress updates exercise the pause/stall boundary. | The multiplier is a supplied GameTime result; global game pause and whether the world calls update are outside this method fixture. UI progress and real local-player rendering are not compared. |
| `BaseAction.finished()Z` | All base states and wait true/false steps; max=-1/0/1, progress before/at/after threshold and NaN comparisons. | Force-complete is not interpreted as finished by this method. Character-level queue decisions are not inferred. |
| `BaseAction.hasStalled()Z` | All base states; started=true, negative time, changed history and repeated zero updates. | Other started=false caller sequences beyond those admitted by fixtures; the full action scheduler. |
| `BaseAction.reset()V` | Reset step in every base trace; clears current/force flags while retaining last/prev/delta/wait/started. | Reset of unmodeled engine state is not claimed. |
| `BaseAction.setJobDelta(F)V` | Set-delta step in every base trace uses 1.5f, checking unclamped delta and current=max*delta, including sentinel/overflow cases. | A general corpus over all float arguments is not claimed. |
| `BaseAction.resetJobDelta()V` | Reset-delta step in every base trace; compare current/delta/history semantics. | Any UI consumer side effects are external. |
| `BaseAction.forceStop()V`, `forceComplete()V` | Direct force steps in all base traces and original Lua automatic-sync update branches; independent force flags are observed. | Character queue removal/animation consequences of these flags are separate. |
| `BaseAction.start()V` | Start step in all base traces and all Lua action traces; clears force flags. | `isCurrentState(PlayerActionsState)` is controlled false. Weapon-model hiding branch is unadmitted. |
| `BaseAction.setWaitForFinished(Z)V` | Client automatic `LuaTimedActionNew.start`; wait gate observed after start and completion updates. Base traces also explicitly toggle the field. | Other consumers of this field are unverified. |
| `BaseAction.perform()V`, `stop()V`, `complete()V` | Called by literal Java Lua-wrapper lifecycle in `lua_action-0001`–`0063`. State and subsequent Lua/network event order are compared. | Progress UI is stubbed; sound ID remains the controlled default; stopTimedActionAnim is a no-op boundary. LoopAction=true suppresses the alternate perform animation path. These visual/sound effects are not admitted. |
| `BaseAction.setAllowedWhileDraggingCorpses(Z)V` | Retained support only; no dynamic execution or behavior claim from this corpus. | Constructor's optional nonnull table branch is not exercised. |

## Java Lua-wrapper lifecycle and authoritative completion

| Original method / descriptor | Fixture IDs and compared semantic cases | Untested or external boundary |
| --- | --- | --- |
| `LuaTimedActionNew.<init>(Lse/krka/kahlua/vm/KahluaTable;Lzombie/characters/IsoGameCharacter;)V` | All 63 Lua-action traces; complete callback present/absent in metatable selects automatic/custom sync, max -1/0/3, transaction starts -1, original table max is Double. | Converter/table are controlled host stubs. Optional constructor properties other than admitted max/loop are not broadly exercised. Constructor fields absent from output are not claimed equivalent. |
| `LuaTimedActionNew.valid()Z` | `lua_action-0001` (Boolean true), `0004` false, `0007` number, `0010` nil; repeated across client/custom/duration variants. Boolean-only acceptance and callback event are observed. | Protected-call error-array shape and real Lua converter/error behavior are outside this wrapper stub; actual Lua functions have a separate VM oracle. |
| `LuaTimedActionNew.start()V` | Offline/automatic-client/custom-client groups, including `0025`; base reset before Lua start, current=0, wait flag, transaction creation ID 1 and subclass started flag. | Network creation is a logged boundary, not a live packet or real ID allocator. Debug chat is disabled. |
| `LuaTimedActionNew.update()V` | All Lua traces; `lua:update:<currentbits>` records base-before-Lua order. `0049` covers stop-before-start, looped and rejected paths; `0050`–`0063` cover network durations -1/0/1/19/20/21/INT_MAX, looped true/false and simultaneous done+rejected precedence. | Callback is non-mutating. Network done/rejected/duration/looped results are injected. Arbitrary callback edits/errors and asynchronous transport are unadmitted. |
| `LuaTimedActionNew.getTime()I`, `setTime(I)V` | Update sentinel/duration replacement in `lua_action-0025`, `0049`–`0063`; integer max and widened float table max are both compared. | Standalone setter argument space is not exhaustively tested. |
| `LuaTimedActionNew.perform()V` | Every Lua trace; base perform then Lua perform then automatic-client transaction removal. Custom/offline skip removal. | Base animation/UI effects and actual removal transport are excluded. |
| `LuaTimedActionNew.complete()V` | Every Lua trace; Lua complete occurs offline and is skipped on client, after base complete. | Full callback implementation is a boundary return, not executed gameplay. |
| `LuaTimedActionNew.stop()V` | Every Lua trace plus `0049`; Lua stop, auto-client removal, cancellation when transaction ID is nonzero (including initial -1), and started clearing are ordered. | Actual network packet contents, animation and sound cleanup remain external. |
| `zombie/core/Action.<init>()V` | All 26 `net_action` traces create the original Action object and controlled connection wrapper. | The connection/player host implementation is stubbed. |
| `Action.set(Lzombie/characters/IsoPlayer;)V` | `net_action-0001`–`0026`: last IDs 0,1,-1,127,-128; zero skip, assigned signed byte and subsequent allocator value. | Concurrent allocation and real connection ownership are not admitted. |
| `Action.setTimeData()V` | All net-action traces: fractional duration truncation, negative fallback, zero/subunit duration, long wrap; `0026` exercises overflow and later time reset. | Server clock and emulator fallback are supplied boundaries. |
| `ActionManager.update()V` | All net-action traces: Request does not perform, Accept before/at/after end, perform true→Done and false→Reject, queue removes terminal actions so later update cannot reperform. | Server mode, null network connection and non-mutating perform result are controlled; client timeout path, packet serialization and multi-action concurrency are unadmitted. |
| `ActionManager.lambda$update$0(Lzombie/core/Action;)Z` | Terminal queue cleanup in net-action traces distinguishes Done/Reject from nonterminal states. | General concurrent queue mutation/interleaving is not tested. |
| `ActionManager.lambda$update$1(Lzombie/core/Action;)Z` | Retained for the unexecuted client timeout branch; no coverage claim. | Client timeout behavior is unadmitted. |
| `ActionManager.<init>()V`, `getInstance()Lzombie/core/ActionManager;`, `<clinit>()V` | Supporting queue/singleton setup in the private oracle. | Not standalone candidate admission; initialization concurrency and the real engine's other static users are outside the fixture. |
| `NetTimedAction.<init>()V` | All `net_duration` cases create the original object before injecting action data. | Only subsequently compared duration/perform observations are admitted. |
| `NetTimedAction.getDuration()F` | `net_duration-0001`–`0086`; absent action `0085`, failed duration callback `0086`, Double→float narrowing, -1 sentinel and ×20; subunit, fractional and overflow input values. | Lua return values/success are controlled host inputs; unexpected returned types are not generally admitted. |
| `NetTimedAction.getAdjustedDuration(F)F` | Server false groups skip adjustment; server true groups `0043`–`0084` exercise success/failure and second Double→float narrowing. Event records the first narrowed float given to adjustment. | Real adjustMaxTime is checked separately in the installed-Kahlua corpus, not by this stubbed callback. |
| `NetTimedAction.perform()Z` | Boolean true/false/null across the duration corpus; null completion raises inside original try/catch and returns false. Missing action fails before callback. | Actual Lua exception propagation, debug logging and action side effects beyond the controlled result are unadmitted. |

## Inventory ownership, capacity and consumption

Class prefix: `zombie/inventory/`. Item object keys and game IDs remain distinct in the output.

| Original method / descriptor | Fixture IDs and compared semantic cases | Untested or external boundary |
| --- | --- | --- |
| `ItemContainer.floatingPointCorrection(F)F` | `cent-0001`–`0728`; signed zero, NaNs/infinities, negative values, cent half-thresholds, saturation limits and deterministic random raw float bits. | Other caller rounding placements and broader input space are not implied. |
| `ItemContainer.getCapacity()I` | `capacity-0001`–`0144`; occupied/unoccupied, vehicle/item/ordinary cap, negative/extreme capacities; `0134` combines occupied and vehicle. | Occupancy/vehicle/containing context is injected. |
| `ItemContainer.getEffectiveCapacity(Lzombie/characters/IsoGameCharacter;)I` | `effective_capacity-0001`–`0592`; organization/disorganization including both (`0004`), null actor, character/corpse parent and floor bypass. | Actual trait storage, player identity and item weight/hasRoomFor are unadmitted. |
| `ItemContainer.getType()Ljava/lang/String;`, `getVehiclePart()Lzombie/vehicles/VehiclePart;` | Unconditional accessors feed capacity/effective-capacity cases with floor/type and null/nonnull vehicle branches. | Returned host objects are controlled; their full behavior is not compared. |
| `ItemContainer.AddItem(Lzombie/inventory/InventoryItem;)Lzombie/inventory/InventoryItem;` | `inventory_trace-0001`–`0008` and named ancestry cases; normal move, same-object duplicate, equal-ID alias, null item, containing-cycle rejection, processing cell present/absent, six parent types and ordered events. | Other overloads, real factories, mutating/throwing callbacks, concurrent mutation and full equipment state are unadmitted. |
| `ItemContainer.Remove(Lzombie/inventory/InventoryItem;)V` | Same inventory traces; identity matching, nonexistent alias, before-remove/null-owner/dirty ordering, character hands and corpse/trough/mannequin/hot-save calls. Named nested-bag case checks an ancestor character. | Null-item Remove with real equipment host, reentrant callback mutation and concurrent lists remain unadmitted. |
| `ItemContainer.chainContainsContainingItem(Lzombie/inventory/ItemContainer;I)Z` | `chain-minus-one-id-bypass`, `chain-container-id-match`, `chain-visited-cycle-break`, plus bag-item rejection in `inventory_trace-0007`. | General concurrency and arbitrarily large ancestry graphs are untested. |
| `ItemContainer.containsID(I)Z`, `getItemWithID(I)Lzombie/inventory/InventoryItem;` | Duplicate and alias traces distinguish a matched ID's existing object from the supplied instance. | Other item lookup overloads are unadmitted. |
| `ItemContainer.getCharacter()Lzombie/characters/IsoGameCharacter;` | Direct character and `nested-bag-character-hands-ancestor`; ancestry loses owner after bag removal; visited-cycle fixture exercises termination. | The sixteen-level traversal exhaustion limit is specified from bytecode but lacks a dedicated >16-level runtime fixture. |
| `ItemContainer.getParent()Lzombie/iso/IsoObject;`, `getContainingItem()Lzombie/inventory/InventoryItem;` | Accessors feed the six parent-type, nested-bag and cycle traces. | Host object internals and arbitrary callback edits are excluded. |
| `ItemContainer.setDirty(Z)V`, `setDrawDirty(Z)V` | Retained support and called by ItemUse. Inventory mutation compares dirty fields from its direct mutation path. | ItemUse's output does not compare its container dirty flags; do not admit these setters independently from their retention/call presence. |
| `InventoryItem.Use(ZZZ)V` | `item_use-0001`–`0122`; no-disappear early return, forced decrement, wrapping MIN_VALUE, qualified/unqualified replacement, ignore replacement, unowned item, factory failure, keep-on-deplete, replacement before removal, synchronization and direct depleted list removal. `0120`–`0122` use a controlled HandWeapon subclass receiver to exercise the original instanceof branch. | The HandWeapon host class is a stub, not execution of its original implementation. Entity superclass behavior, real factory, condition copying, renderer synchronization, full replacement object state and actual network packets remain explicit boundaries. Only output fields/events are admitted. |
| `InventoryItem.getCurrentUses()I`, `setCurrentUses(I)V` | Use traces observe decrement/retention/wrapping directly in uses. | Other consumers and concurrent mutation are untested. |
| `InventoryItem.isDisappearOnUse()Z`, `isKeepOnDeplete()Z` | Both script flag values across Use traces show early-return and inverse keep-on-deplete behavior. | Script item is a controlled property service; full script loading and customization are unadmitted. |
| `InventoryItem.getID()I`, `getContainer()Lzombie/inventory/ItemContainer;` | ID/ownership values drive actual ancestry and move cases. | Other object/entity identity APIs are outside the fixture. |
| `InventoryItem.setColorRed(F)V`, `setColorGreen(F)V`, `setColorBlue(F)V`, `setCustomColor(Z)V` | Successful replacement traces compare RGB raw bits and custom-color state. | Arbitrary color float arguments and rendered appearance are not admitted. |
| `InventoryItem.setColor(Lzombie/core/Color;)V` | Retained and executed while replacement metadata is copied. | The Color object's complete stored state is not in output; this setter is not independently admitted. |
| `InventoryItem.setModelIndex(I)V` | Replacement traces compare model_index; visual sync invocation is controlled. | Actual model/animation changes are unadmitted. |
| `InventoryItem.isFavorite()Z`, `setFavorite(Z)V`, `setFavorite(ZZ)V` | Both favorite values propagate to replacement metadata. The one-argument setter passes sync=false to the two-argument method. | The two-argument sync=true branch is not separately exercised by this fixture. |

## Time, temperature and stat fields

The original GameTime class is renamed only inside the isolated oracle to `oracle.ReferenceTime`. Its method Code bytes remain original; this keeps it separate from the controlled multiplier supplied to BaseAction.

| Original method / descriptor | Fixture IDs and compared semantic cases | Untested or external boundary |
| --- | --- | --- |
| `zombie/GameTime.getMultiplier()F` | `time_multiplier-0001`–`0089`: offline/absent-player/sleep/client/server, fast-forward, out-of-game client bypass (`0049`), locked FPS including zero (`0085` onward), ordered float factors and differing minutes/day. | Mode flags, debug slow-motion, server option and player-presence services are injected. Full scheduling/synchronization is unadmitted. |
| `GameTime.getDeltaMinutesPerDay()F` | Same family checks literal 30/minutes across 0/30/60/1440 inputs. | Other calendar/time normalization is not implied. |
| `GameTime.getSlomoMultiplier()F` | Returns the controlled debug slow-motion value used in time cases. | The actual debug-option implementation is not admitted. |
| `GameTime.getTimeDeltaFromMultiplier(F)F` | Same family observes sequential division by 0.8f, bias, 60f, including infinite/NaN results from zero minutes. | Standalone arbitrary multiplier/bias input space is not exhausted. |
| `GameTime.getRealworldSecondsSinceLastUpdate()F` | Same family compares 0.016666668f*FPS multiplier. | Wall-clock measurement and FPS multiplier assignment are outside this helper. |
| `GameTime.getWorldAgeHours()D` | `time_multiplier-0057`–`0084`: before/at/after 07:00, negative/large nights and float-before-double rounding. Observation occurs before advance. | Whole day/calendar rollover and save/network time are unadmitted. |
| `GameTime.getNightsSurvived()I`, `getTimeOfDay()F`, `getMinutesPerDay()F`, `setTimeOfDay(F)V` | Unconditional accessors are used by the time outputs and original arithmetic fragment. | Other writers, world persistence and thread access are unadmitted. |
| `GameTime.update(Z)V`, **only bytecode interval [469,514)** | Same family compares exact original arithmetic/freeze block, returned increment and updated time. Freeze still adds +0 (`0085` checks -0→+0). Relative freeze branch is preserved in the exposing helper. | The rest of update—including global pause, bucket events, calendar, players, synchronization and world mutations—is explicitly not admitted. |
| `zombie/characters/BodyDamage/Thermoregulator.getTimedActionTimeModifier()F` | `thermal_action-0001`–`0100`: below/at/above 20/33 boundaries, four part categories, normal/reversed multi-node order and surface factors. | Node generation, body temperatures, clothing and complete thermoregulator integration are supplied inputs. |
| `Thermoregulator.updateBodyMultipliers()V` | `body_multiplier-0001`–`0045`: primary/secondary signs, zero, NaN/infinite inputs and mixed f32 weighted terms widened to f64. | The physiological update which produces these totals is not admitted. |
| `zombie/core/math/PZMath.abs(F)F`, `sign(F)I` | Original support methods execute in body-multiplier traces. | Their standalone raw return values are not independently compared. Do not infer a separate exhaustive math-library admission. |
| `PZMath.clamp(FFF)F` | Stat traces compare resulting clamped values, including negative/large/NaN/signed-zero inputs. | General reversed/NaN bounds beyond the defined stat fixtures remain untested. |
| `zombie/characters/Stats.<init>()V` | All stat traces instantiate original empty Map state before optional initial value injection; null initial uses the definition fallback. | Unobserved constructor fields and the entire stat map are not claimed equivalent. |
| `Stats.get(Lzombie/characters/CharacterStat;)F` | `stats_trace-0001`–`0086`; empty entry fallback and stored values. `0077`–`0081` use actual static THIRST; `0082`–`0086` actual PAIN. | Other stats, map serialization and synchronization are unadmitted. |
| `Stats.set(Lzombie/characters/CharacterStat;F)Z` | Same traces compare clamping, stored value and changed flag, including equal values, ±0 and NaN. | Real network/stat observers are outside this scalar Map boundary. |
| `Stats.add(Lzombie/characters/CharacterStat;F)Z`, `remove(Lzombie/characters/CharacterStat;F)Z` | Same traces compare separate f32 addition and negate-then-add with threshold crossing and saturation. | Full thirst/pain rates, damage physiology and concurrent updates are not admitted. |
| `Stats.reset(Lzombie/characters/CharacterStat;)Z` | Every stat trace resets to actual or injected definition default and compares changed flag. | Whole-map resetStats is unadmitted. |
| `Stats.isAtMinimum(Lzombie/characters/CharacterStat;)Z`, `isAtMaximum(...)Z`, `isAboveMinimum(...)Z` | Every stat state compares these predicates, including NaN's distinction from a direct greater-than test. | Other predicates and UI interpretation are unadmitted. Descriptors are `(Lzombie/characters/CharacterStat;)Z` for all three. |
| `zombie/characters/CharacterStat.clamp(F)F`, `isAtMinimum(F)Z`, `isAtMaximum(F)Z`, `getDefaultValue()F` | Original helpers execute through the compared Stats methods and definition fallback. | General custom definitions outside supplied bounds/defaults remain unadmitted. |
| `CharacterStat.<clinit>()V`, `register(Ljava/lang/String;FFF)Lzombie/characters/CharacterStat;`, constructor, registration lambda, `getId()Ljava/lang/String;`, `getMinimumValue()F`, `getMaximumValue()F` | Actual initializer produces 24 recorded definitions. THIRST/PAIN objects are selected for ten trace cases; the private stat-definitions export records metadata. | Standalone registry mutation, duplicate registration, all other definitions' behavioral use and concurrency are not candidate admissions merely because initializer/getters ran. |

## Literal installed Lua behavior

These rows execute the installed unmodified function slices in the installed Kahlua VM. They are separate from the controlled Java LuaCaller boundary above.

| Installed method | Fixture IDs and compared semantic cases | Untested or external boundary |
| --- | --- | --- |
| `media/lua/shared/TimedActions/ISBaseTimedAction.lua`: `adjustMaxTime` | `pain_duration-0000`–`0399`; max≤1 guard, unhappy/drunk factors, hand/forearm pain sum, ignore-hands (`0001`), both mood factors (`0012`), temperature multiplier and f64 operation order after host f32 widening. | Real mood/body objects, arbitrary body-part enumeration, complete action queue and host converter implementation are supplied services. |
| `media/lua/shared/TimedActions/ISDrinkFromBottle.lua`: `getDuration` | `drink_duration-0400`–`0419`; instant/noninstant (`0401`), negative/zero/fractional uses and literal duration arithmetic. | Constructor normalization and scheduler use are outside this helper. |
| Same file: `drink` | `drink-0420`–`0935`; ownership false (`0438`), clean/tainted, percentage snap and floor, thirst floor, poison threshold, IronGut/WeakStomach precedence (`0440`), server damage event (`0429`), fluid amount, ordered sync and absent getSickness failure (`0420`, 17 cases). | Stats/fluid/ownership/traits are explicit hosts. A controlled getSickness alias is not evidence that the installed engine has that method. Error tag normalization preserves the raw VM observation separately; full fluid mixing, packets and external item mutation are not admitted. |

## Explicit exclusions and next evidence

- R3's compared state and event arrays do not include every field in the acquired objects. Missing fields are not automatically equal. Native callbacks, mutating/throwing callback implementations, equipment state, renderer outputs and complete physiology remain unadmitted.
- Core scalar/action regions above make no direct RNG draws. Their caller-supplied factories/callbacks can hide original engine RNG consumption; this corpus does not prove whole-game RNG ordering. JDK/PZ-wrapper RNG vectors belong to the separately admitted R2 corpus; cellular automaton, location and ThreadLocalRandom lifecycle remain outside it.
- The >16-level getCharacter ancestry limit, optional Lua-constructor flags and alternate BaseAction visual cleanup branches are concrete next fixtures if those branches are admitted. They are listed as untested rather than counted as passing.
- R4 adds integrated movement/perception/native/ownership traces. R5 adds whole save files. R6 adds candidate pixel/PCM comparisons. Those gates are not closed by this R3 matrix.


## Retained Code attribute inventory

This inventory is generated from the projection manifest so every retained original method has an exact descriptor and Code-attribute hash anchor. It is a **retention inventory**, not a dynamic execution/coverage report. The semantic tables above define the admitted observation scope; support rows below add no independent parity claim. Synthetic accessors/stubs are recorded separately in the private manifest and are not original retained Code.

| Original owner and method | JVM descriptor | Code attribute SHA prefix | Admission routing |
| --- | --- | --- | --- |
| `zombie/inventory/ItemContainer.floatingPointCorrection` | `(F)F` | `b80d73655d8a75a5` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getCapacity` | `()I` | `5e7def2f5420391c` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getEffectiveCapacity` | `(Lzombie/characters/IsoGameCharacter;)I` | `ae3abae9c8014334` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getContainingItem` | `()Lzombie/inventory/InventoryItem;` | `74e7e846dd0d3801` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.chainContainsContainingItem` | `(Lzombie/inventory/ItemContainer;I)Z` | `aa743fe57aaf370f` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.AddItem` | `(Lzombie/inventory/InventoryItem;)Lzombie/inventory/InventoryItem;` | `382fbed79c12aeb4` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.Remove` | `(Lzombie/inventory/InventoryItem;)V` | `90813282228f2f84` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.setDrawDirty` | `(Z)V` | `faa4b5feba33ce43` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.setDirty` | `(Z)V` | `58f63a5f9b0a3693` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getParent` | `()Lzombie/iso/IsoObject;` | `fc2727af93aae9df` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getType` | `()Ljava/lang/String;` | `cbd782840564d275` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getItemWithID` | `(I)Lzombie/inventory/InventoryItem;` | `39977259bf2a24be` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.containsID` | `(I)Z` | `a1e24f1090087ff9` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getCharacter` | `()Lzombie/characters/IsoGameCharacter;` | `79c31c28232fda09` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/ItemContainer.getVehiclePart` | `()Lzombie/vehicles/VehiclePart;` | `75316faef1fa774d` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.Use` | `(ZZZ)V` | `34930c6431f24bcd` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.isDisappearOnUse` | `()Z` | `4cf09bdaa3f35458` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.isKeepOnDeplete` | `()Z` | `a9a91492efd546a5` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setCurrentUses` | `(I)V` | `8afaa11424a465be` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.getCurrentUses` | `()I` | `c632f7e06741cf80` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setColor` | `(Lzombie/core/Color;)V` | `3aef4c60640235c5` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setColorRed` | `(F)V` | `8e68c89e07f88431` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setColorGreen` | `(F)V` | `6ad985ece4795219` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setColorBlue` | `(F)V` | `9d64651997f3c819` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.getID` | `()I` | `9bdd692cdc530f0a` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.isFavorite` | `()Z` | `504562ef5e83aa9c` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setFavorite` | `(Z)V` | `1347f451f86073cb` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setFavorite` | `(ZZ)V` | `eeefa14533734fbe` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setCustomColor` | `(Z)V` | `654971138539f691` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.getContainer` | `()Lzombie/inventory/ItemContainer;` | `5b58104e54ef25ce` | See semantic row above; caller-observed fields/events only |
| `zombie/inventory/InventoryItem.setModelIndex` | `(I)V` | `e73136a443443905` | See semantic row above; caller-observed fields/events only |
| `zombie/core/math/PZMath.clamp` | `(FFF)F` | `e8c5a62ee4bc807a` | See semantic row above; caller-observed fields/events only |
| `zombie/core/math/PZMath.sign` | `(F)I` | `d91ef8e1e61e46f2` | See semantic row above; caller-observed fields/events only |
| `zombie/core/math/PZMath.abs` | `(F)F` | `2b84c046844a0e77` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterStat.<init>` | `(Ljava/lang/String;FFF)V` | `fe6705053cd7f71a` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.register` | `(Ljava/lang/String;FFF)Lzombie/characters/CharacterStat;` | `7f8e3e17e9fb9774` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.getId` | `()Ljava/lang/String;` | `790596d8c3df725b` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.getMinimumValue` | `()F` | `fa8ac7b6864f40da` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.getMaximumValue` | `()F` | `5156b35c103c69b7` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.clamp` | `(F)F` | `efd3163be301b9db` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterStat.getDefaultValue` | `()F` | `17dcd6efeed3a115` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterStat.isAtMinimum` | `(F)Z` | `561d0ba216f32b97` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterStat.isAtMaximum` | `(F)Z` | `f2574f957384d79b` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterStat.lambda$register$0` | `(FFFLjava/lang/String;)Lzombie/characters/CharacterStat;` | `fcf3acdaeca2cb7e` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/CharacterStat.<clinit>` | `()V` | `de648a8c544f82b9` | Definition metadata/setup; THIRST/PAIN caller fixtures only |
| `zombie/characters/Stats.<init>` | `()V` | `59e236eb185382e1` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.get` | `(Lzombie/characters/CharacterStat;)F` | `532f22ef3406f9c3` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.set` | `(Lzombie/characters/CharacterStat;F)Z` | `3e830a2f52635e0e` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.add` | `(Lzombie/characters/CharacterStat;F)Z` | `dd79f8e019fc7a24` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.remove` | `(Lzombie/characters/CharacterStat;F)Z` | `070d0afd44466e24` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.reset` | `(Lzombie/characters/CharacterStat;)Z` | `cdc3a594e95d0e64` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.isAtMinimum` | `(Lzombie/characters/CharacterStat;)Z` | `10a0d8ef3093341b` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.isAtMaximum` | `(Lzombie/characters/CharacterStat;)Z` | `e3319fefe7b7a62a` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/Stats.isAboveMinimum` | `(Lzombie/characters/CharacterStat;)Z` | `c1fb27dab95549d0` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.<init>` | `(Lzombie/characters/IsoGameCharacter;)V` | `754c99d490119ffb` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.forceStop` | `()V` | `a8735078ab26cda4` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.forceComplete` | `()V` | `9081046ab34ebd09` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.hasStalled` | `()Z` | `206799a736da5119` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.setJobDelta` | `(F)V` | `967b2145458d6e3c` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.setWaitForFinished` | `(Z)V` | `71c7f9ff990fa7a9` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.resetJobDelta` | `()V` | `ece9747adff31fce` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.update` | `()V` | `18750d56c9524686` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.start` | `()V` | `0c3efa94e922d31b` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.reset` | `()V` | `51dad0770dbb88ac` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.stop` | `()V` | `c3a67013cbe2a8a9` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.finished` | `()Z` | `999fb226fdc8ae42` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.perform` | `()V` | `8cee37ca7b948f61` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.complete` | `()V` | `811700c56108eb7a` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/BaseAction.setAllowedWhileDraggingCorpses` | `(Z)V` | `0411e3b3f42d4787` | Retained optional-constructor support; unexercised |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.<init>` | `(Lse/krka/kahlua/vm/KahluaTable;Lzombie/characters/IsoGameCharacter;)V` | `56190ee3927a9232` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.update` | `()V` | `77d210007c89c8a6` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.valid` | `()Z` | `8403e16294901f9f` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.start` | `()V` | `39f805cc8e9e2473` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.stop` | `()V` | `51129e234ad7d708` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.perform` | `()V` | `6915c20a88cf126b` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.complete` | `()V` | `d67b1ccbb8a0ac60` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.getTime` | `()I` | `502ec7f3b772b253` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/CharacterTimedActions/LuaTimedActionNew.setTime` | `(I)V` | `20bdec194689b798` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/BodyDamage/Thermoregulator.getTimedActionTimeModifier` | `()F` | `8ae4c4ac2290d086` | See semantic row above; caller-observed fields/events only |
| `zombie/characters/BodyDamage/Thermoregulator.updateBodyMultipliers` | `()V` | `fdf53e658694a646` | See semantic row above; caller-observed fields/events only |
| `zombie/core/Action.<init>` | `()V` | `3aba3d2dc59c6aab` | See semantic row above; caller-observed fields/events only |
| `zombie/core/Action.setTimeData` | `()V` | `dfae893cb796cd6e` | See semantic row above; caller-observed fields/events only |
| `zombie/core/Action.set` | `(Lzombie/characters/IsoPlayer;)V` | `b1aa0200da09fd74` | See semantic row above; caller-observed fields/events only |
| `zombie/core/NetTimedAction.<init>` | `()V` | `bac16dbe808f4624` | See semantic row above; caller-observed fields/events only |
| `zombie/core/NetTimedAction.getDuration` | `()F` | `48ed63d31d1203db` | See semantic row above; caller-observed fields/events only |
| `zombie/core/NetTimedAction.getAdjustedDuration` | `(F)F` | `319966819e5ded0d` | See semantic row above; caller-observed fields/events only |
| `zombie/core/NetTimedAction.perform` | `()Z` | `bf0f67f0a6a759f2` | See semantic row above; caller-observed fields/events only |
| `zombie/core/ActionManager.<init>` | `()V` | `3979d7e83522da59` | See semantic row above; caller-observed fields/events only |
| `zombie/core/ActionManager.getInstance` | `()Lzombie/core/ActionManager;` | `74fc8c8ee8d4e0fe` | See semantic row above; caller-observed fields/events only |
| `zombie/core/ActionManager.update` | `()V` | `352e9f3597a32484` | See semantic row above; caller-observed fields/events only |
| `zombie/core/ActionManager.lambda$update$1` | `(Lzombie/core/Action;)Z` | `a149bc48350207b7` | Retained client-timeout support; unexercised |
| `zombie/core/ActionManager.lambda$update$0` | `(Lzombie/core/Action;)Z` | `9b05fe0ab1af84af` | See semantic row above; caller-observed fields/events only |
| `zombie/core/ActionManager.<clinit>` | `()V` | `6d51bb6fa953a655` | See semantic row above; caller-observed fields/events only |
| `zombie/core/random/RandAbstract.<init>` | `()V` | `53d936ed8052f606` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(ILjava/util/Random;)I` | `7ecfce48059a4fa2` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(JLjava/util/Random;)J` | `f5c7c47e78c0e6a6` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(IILjava/util/Random;)I` | `b39dc7499e441dad` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(JJLjava/util/Random;)J` | `256ec7302dc83410` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(FFLjava/util/Random;)F` | `ef160c9affa4d41a` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(I)I` | `a82a8ca7a75aa7c9` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(J)J` | `9f814151e064718d` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(II)I` | `cd7ae7c70f80865e` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(JJ)J` | `a24fa87f55285f64` | R2 boundary/support; outside this R3 matrix |
| `zombie/core/random/RandAbstract.Next` | `(FF)F` | `2929fd4f0054e186` | R2 boundary/support; outside this R3 matrix |
| `zombie/GameWindow.WriteString` | `(Ljava/io/DataOutputStream;Ljava/lang/String;)V` | `55ac6d31be3338df` | R2 boundary/support; outside this R3 matrix |
| `zombie/GameWindow.ReadString` | `(Ljava/io/DataInputStream;)Ljava/lang/String;` | `6b71dd109b1a1da0` | R2 boundary/support; outside this R3 matrix |
| `zombie/GameTime.getRealworldSecondsSinceLastUpdate` | `()F` | `6202880a196f233b` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getSlomoMultiplier` | `()F` | `f5ed789c7088062a` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getDeltaMinutesPerDay` | `()F` | `04a3858cf420ccf1` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getTimeOfDay` | `()F` | `f5380d0453855df6` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.setTimeOfDay` | `(F)V` | `0ce39a388a1bf81b` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getNightsSurvived` | `()I` | `5483c2ce5770b2b3` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getWorldAgeHours` | `()D` | `631e86476fce662d` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getMinutesPerDay` | `()F` | `384c574c4afba0d5` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getMultiplier` | `()F` | `350d3e409b4efe7d` | See semantic row above; caller-observed fields/events only |
| `zombie/GameTime.getTimeDeltaFromMultiplier` | `(F)F` | `2b08ce55aadb4954` | See semantic row above; caller-observed fields/events only |
