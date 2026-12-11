# Compiled Java coverage anchor

R1 has a complete structural and instruction-site map for the pinned game namespace, plus explicitly bounded behavior specifications and fixture consumers. Structural indexing does not mean that all game methods are behaviorally understood or ported.

## Reproduce and query

From the implementation workspace:

```powershell
py tools/class_index/index_methods.py
py tools/class_index/query_methods.py --owner zombie/GameWindow --method logic
py tools/class_index/query_methods.py --owner zombie/GameTime --method getMultiplier --incoming
py tools/class_index/verify_javap.py
```

The indexer reads the installed JAR and never loads target classes. It rejects a different JAR fingerprint until the reference contract is deliberately updated. Source SHA-256: `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`.

The archived structural summary records every top-level game package, ownership, dependencies, totals, roots, native counts and self-checks. Ignored `local/coverage/method-sites.json.gz` holds every method descriptor and its instruction-site references, code hash and exception table. Ignored `native-methods.json` lists every native declaration and descriptor. No acquired bytecode bodies are copied into tracked files.

Measured coverage: **5,125 classes, 57,918 methods, 55,968 methods with Code, 392 native declarations**. The tool walks **4,133,100 bytecode bytes and 1,975,118 instructions**, checks **155,720 branch destinations**, and indexes **335,156 invocation sites, 277,281 field sites, 53,798 type sites, including 7,957 invokedynamic sites**. Exception ranges/handlers and direct branches must land on valid instruction boundaries. All selected root class/name selectors must exist.

These checks establish parsing coverage. They do not establish that a branch executed, that dispatch resolves to one implementation, or that a side effect is equivalent in Rust. Counts include private/generated/nested methods and declarations. Third-party classes outside `zombie/` are referenced targets rather than fully analyzed bodies in this index.

The archived independent javap cross-check passes for nine representative classes (GameWindow, GameTime, RandAbstract, ItemContainer, BaseAction, Thermoregulator, SoundManager, IsoChunk, SpriteRenderer). Call, field and type opcode-site totals agree with the JDK disassembler. This is a structural cross-check, not runtime parity.

## Subsystem roots and integration ownership

The integration coordinator owns this map and consumes it for R1 and the fixture roadmap. A bounded contributor receives a method family and disjoint implementation paths when that family is selected; the table does not create standing teams. Every one of the 55 package rows in the summary has an explicit owner, consumer, dependencies and status.

| Domain | Primary entry methods | Mapped overloads | Present behavioral status and next consumer |
| --- | --- | ---: | --- |
| Update/time/world | GameWindow.logic/frameStep/mainThreadStep; IngameState.update/updateInternal/updateManagers; IsoWorld.update/updateInternal/updateWorld/updateThread; GameTime.update | 11 | Symbolic sites indexed. Selected action/time-dependent helper fixtures use injected clock boundaries; whole world/update ordering is unverified. R3/R4 consume exact call and field sites. |
| Save/load | GameWindow.save/WriteString/ReadString; IsoChunk.Save/LoadFromBuffer/LoadFromDisk/LoadFromDiskOrBufferInternal/LoadChunk; GameTime.save/load | 17 | Selected string codecs have real-method fixtures. Chunk/save payload, backpatching, compression, dictionary and DB state remain unverified for R5. |
| Rendering | GameWindow.render/renderInternal; IngameState.render/renderInternal/renderFrameInternal; RenderThread.renderLoop/renderStep; SpriteRenderer.render/renderQueued/NewFrame | 18 | Indexed only; raw framebuffer repeatability and Rust pixel comparison remain R0/R6 evidence. |
| Sound | SoundManager.Update/update1/update2/update3/update4/startEvent/stopEvent/updateEvent | 8 | Indexed only; native FMOD bodies remain opaque. Event traces and mixer PCM comparisons are R0/R6 consumers. |
| Networking | GameServer.main/mainLoopDealWithNetData; GameClient.update/mainLoopDealWithNetData/mainLoopHandlePacketInternal | 5 | Indexed only for integrated transport. Selected Action scheduler fixtures isolate callbacks/time; live packet/ownership behavior remains unverified. |
| Scripting | LuaManager.init/RunLua/RunLuaInternal; LuaEventManager.triggerEvent/RunQueuedEvents/RunQueuedEventsInternal | 15 | Indexed only for VM integration. Selected methods invoke explicit stubbed callbacks in oracle fixtures; full Kahlua/Lua host behavior is not admitted. |

The summary now lists exact JVM descriptors for **220 root overloads in 25 domains**. Added roots make action, inventory, survival, RNG/time, AI, navigation, population, physics, vehicles, crafting, fluids, regions/basements, animals, climate/erosion, global objects, assets/content, animation, input/UI and fire boundaries explicit.

| Additional domain | Verified inspection roots | Present behavior and consumer |
| --- | --- | --- |
| Actions/transactions | BaseAction update/finished/start/stop; LuaTimedActionNew valid/start/update/stop/perform/complete; ActionManager.update; NetTimedAction duration/adjustment/perform | Selected projected method regions have R3 fixtures. Packet contents, mutating callbacks and complete engine lifecycle remain unverified. |
| Inventory | ItemContainer AddItem/Remove/capacity/effective-capacity/ancestry; InventoryItem.Use | Selected overloads and state/event boundaries have R3 fixtures. Other overloads remain indexed only. |
| Survival | Stats get/set/add/remove/reset; Thermoregulator update/action-modifier/body-multipliers | Scalar/action modifiers are admitted by fixtures; whole physiology update remains future work. |
| RNG/time | GameTime multiplier/world-age/delta; RandAbstract.Next; RandInterface.NextBool; WorldGenParams getRandom/setSeedString | JDK-backed wrapper and selected clock fixtures exist. Cellular, thread-local, location and world scheduling coverage is separate. |
| AI | StateMachine changeState/update/stateAnimEvent | Symbolic roots only; R4 encounter fixtures consume the map. |
| Navigation | PolygonalMap2 init/squareChanged/addRequest/cancelRequest/updateMain/updateThread | Symbolic roots only; native, asynchronous and route completion behavior remains R4 work. |
| Population | ZombiePopulationManager init/register/virtualize/chunk add-remove/updateRealZombies/updateMain/updateThread | Symbolic roots only; activation, ownership and native population behavior remain unverified. |
| Physics | WorldSimulation create/destroy/update/activateChunkMap/deactivateChunkMap | Symbolic roots only; native solver outputs require their own fixtures. |
| Vehicles | VehicleManager serverUpdate/clientUpdate/vehiclePosUpdate/clientUpdateVehiclePos | Symbolic roots only; vehicle/world/network integration remains unverified. |
| Crafting | CraftRecipeManager Init/getCraftDataForPlayer/isValidRecipeForCharacter; HandcraftLogic startCraftAction/stopCraftAction/performCurrentRecipe | Symbolic roots only; definitions, ingredients, resources, callbacks and output construction remain unverified. |
| Fluids | FluidContainer adjustAmount/transferTo/Transfer/save/load; FluidContainerUpdateSystem.updateSimulation | Symbolic roots only. Literal drinking Lua uses explicit scalar host boundaries, not full fluid composition parity. |
| Regions/basements | IsoRegions init/update/squareChanged; Basements parse definitions/access and onNewChunkLoaded | Symbolic roots only; geometry/persistence integration remains unverified. |
| Animals | AnimalManagerWorker loadChunk/unloadChunk/save; BaseAnimalBehavior update/goAttack | Symbolic roots only; behavior, genetics, production and persistence remain unverified. |
| Weather/erosion | ClimateManager update/updateEveryTenMins/save/load; ErosionMain updateMapNow/loadChunk | Symbolic roots only; timing, random inputs and evolving world state need future fixtures. |
| Global objects/farming host | SGlobalObjectSystem update/chunkLoaded/receiveClientCommand/load/save | Compiled host roots only. Lua farming modules and their long-running state are separate observations. |
| Assets/content | AssetManager load/unload/reload; ScriptManager Load/LoadFile/loadScripts; ZomboidFileSystem.init | Symbolic roots only; content/mod enumeration, async loading and script initialization remain unverified. |
| Animation | AdvancedAnimator init/update/updateInternal | Symbolic roots only; source assets, evaluation and rendering are R6 consumers. |
| Input/UI | GameKeyboard.update; Mouse.update; UIManager init/update/updateUIElements | Symbolic roots only; input timing and rendered UI feedback remain separate evidence. |
| Fire/hazards | IsoFireManager StartFire/Update/AddBurningCharacter | Symbolic roots only; spread, damage, random draws and lighting/audio effects remain unverified. |

Every package also has three deterministic `inspectionBoundaryCandidates` where available, taken from its real declared methods with exact descriptors, visibility and native status. These are secondary inspection anchors for helper/data packages; the tool does not pretend they are externally called runtime entry points. `entryDomains` relates packages to the hand-selected roots. All 55 packages have an owner, dependency map, explicit status and inspection anchors. All selected class/name selectors and candidates are validated against the parsed JAR.

Root selection names a starting boundary, not an exhaustive list of externally reachable functions. Outgoing package counts are actual symbolic invoke sites per package; field dependencies are recorded per method in the private graph. JVM array owners are normalized to their component package for this dependency summary.

## First behavior specifications and fixture boundaries

The private Java harness retains original constant pools and Code attributes for selected methods; injected services and projected members are enumerated and hashed in `local/reference/oracle-manifest.json`. A fixture proves behavior only within that projected boundary. The corresponding Rust API contract is [java-compat.md](../contracts/java-compat.md), with core action/inventory contracts in the integration workspace.

| Admitted family | Exact reference method boundary | Behavior preserved | Important remaining boundaries |
| --- | --- | --- | --- |
| cent | ItemContainer.floatingPointCorrection `(F)F` | Float multiply/truncate/remainder threshold/divide, including negative and NaN behavior | Full capacity caller context |
| capacity | ItemContainer.getCapacity `()I` | Occupied seat integer division before context-dependent cap | Vehicle/object services injected |
| effective_capacity | ItemContainer.getEffectiveCapacity `(Lzombie/characters/IsoGameCharacter;)I` | Context branches and organization arithmetic/conversion | Trait/object membership injected; other weight callers remain unverified |
| base_action | BaseAction.update `()V`, finished `()Z`, reset `()V`, setJobDelta `(F)V` | Ordered float progress and sentinels, wait gate, partial reset and unclamped assignment | GameTime multiplier and actor/UI callbacks injected; separate Java Lua-wrapper fixtures admit controlled callback order, not complete live lifecycle |
| inventory_trace | ItemContainer.AddItem `(Lzombie/inventory/InventoryItem;)Lzombie/inventory/InventoryItem;`, Remove `(Lzombie/inventory/InventoryItem;)V` | Identity/duplicate/cycle handling and ordered mutation/callback events in admitted traces | All equipment, world, script and native callback implementations outside the slice |
| thermal_action | Thermoregulator.getTimedActionTimeModifier `()F` | Node order, thresholds, body-part factors, f32 accumulation | Skin state and nodes injected; full thermoregulator update unverified |
| body_multiplier | Thermoregulator.updateBodyMultipliers `()V` | Squaring in f32 then widening weighted terms for double accumulation | Whole survival/body simulation and physiological inputs |
| net_action | Action.setTimeData `()V`, ActionManager.update `()V`, Action.set `(Lzombie/characters/IsoPlayer;)V` where admitted by harness | Server-time end boundary, truncation/sentinel paths, signed-byte ID behavior and accepted/reject outcomes | Actual network transport, Lua callback and emulator duration services injected |
| random | RandAbstract.Next overloads `(I)I`, `(J)J`, `(II)I`, `(JJ)J`, `(FF)F` and JDK Random | No-draw bounds, reversed/equal endpoints, overflow/truncation, random stream and ID transitions | Cellular-automaton/ThreadLocalRandom/full draw-site capture remains unimplemented |
| string_stream | GameWindow.WriteString `(Ljava/io/DataOutputStream;Ljava/lang/String;)V`, ReadString `(Ljava/io/DataInputStream;)Ljava/lang/String;` | Count and UTF-16 units, empty/null, limits and malformed/truncated exceptions | Entire save file layout and cross-version interchange |
| string_buffer | GameWindow$StringUTF save/load helper, reached directly in the isolated fixture; GameWindow ByteBuffer WriteString/ReadString are the corresponding engine call sites | Signed-short UTF-8 prefix, replacements and consumed bytes in admitted wrapped buffers | Outer thread-local delegate methods are not directly executed by this fixture; caller endian/capacity/slices and helper reuse need explicit qualification |
| numeric | Pinned reference JDK arithmetic/Math/UTF-16 hashing | Integer wrapping/division/shift and float conversion/NaN/zero bit behavior | Other Math/StrictMath/JOML/native math calls |

Fixture counts and actual pass/fail status belong to the pinned corpus and integrated differential reports, not this structural table. The expanded Java corpus has 5,417 cases across 17 families; the literal installed-Kahlua corpus adds 936 cases. The [admitted method matrix](ADMITTED_METHOD_MATRIX.md) ties R3 method/observable boundaries to concrete case IDs, semantic branch cases and untested dependencies. Changing either corpus requires its new hash and fresh comparisons. Never count unavailable oracle fixtures as passing.

## Interpretation rules

- `invokevirtual` and `invokeinterface` targets are constant-pool declarations. Actual receiver classes, overrides, default methods and reflective calls may differ.
- `invokedynamic` sites include bootstrap descriptors and method-handle arguments when present. A bootstrap argument handle is a potential implementation target, not proof it is invoked in a scene.
- Field sites record owner/name/descriptor and bytecode offset. They do not establish ownership, synchronization, aliasing or which callback mutates a field at runtime.
- A native declaration identifies an opaque boundary, not a native implementation. JNI lookup, external library versions, returned buffers, callbacks and completion order require separate evidence.
- Branch/handler structural checks prove valid extents for parsing. Runtime branch coverage and behavioral equivalence are separate metrics.
- No full-game equivalence percentage is derived from these totals. Unadmitted methods remain `symbolically indexed / behavior unverified`.
