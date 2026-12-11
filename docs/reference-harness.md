# Private reference harness

Run from the repository root:

```powershell
py tools/reference_harness/generate_corpus.py
```

The default JAR is `<reference-install>/projectzomboid.jar` (overridable via `--jar` or `PZ_INSTALL_DIR`). The harness compiles its original transport and dependency stubs using the host `javac` (17 works), then executes using the **bundled Java 25 runtime** beside the reference JAR. It does not start the game, its native libraries, or its network subsystem.

Outputs are ignored private files under `local/reference_harness` and `local/reference`. Nothing is written to the acquired installation. The projected `.class` files and acquired outputs must not be committed or published.

## What executes

`class_slice.py` parses original class files and retains their constant-pool entries at the same indexes. Selected member `Code` attribute payloads, including stack maps and exception tables, are copied byte-for-byte. Unrelated members are removed; straight-line constructor/accessor stubs append constant-pool entries. The manifest hashes each original class, projected class, and retained original Code attribute. Original class names and method descriptors are retained.

The extended projection **retains and hash-verifies 116 original Code attributes** across fifteen classes, plus a literal original time-update arithmetic fragment. The corpus executes selected method boundaries in this projection. Retention and matching Code hashes do not establish that every retained helper ran, or measure dynamic method/instruction/branch coverage. The [admitted method matrix](coverage/ADMITTED_METHOD_MATRIX.md) separates compared behavior from retained support and untested branches.

- `ItemContainer`: cent correction, capacity/effective capacity, object AddItem/Remove, containing-chain cycle checks, ID lookup and parent accessors.
- `BaseAction`: constructor and progress, start, flags, reset, delta, finished and stalled methods.
- `Thermoregulator`: timed-action thermal modifier and body multipliers.
- `Action`: constructor, ID assignment and server-time data.
- `ActionManager`: server update and queue-cleanup lambdas.
- `RandAbstract`: constructors and the actual bounded/range overloads, driven by a supplied JDK Random.
- `GameWindow`: stream string write/read overloads.
- `GameWindow$StringUTF`: original UTF-8/short-prefix helper methods.
- Renamed `oracle.ReferenceTime`: actual `GameTime` multiplier, delta, world-age and accessor methods. Renaming isolates it from the separate controlled multiplier supplied to BaseAction fixtures. The original `update(Z)V` bytecode interval 469–514 is retained instruction-for-instruction in an exposing helper, including its freeze branch; this does not execute the complete world update loop.
- `Stats`, `CharacterStat`, `PZMath`: original stat get/set/add/remove/reset/clamp and thermal abs/sign helpers. CharacterStat's original static initializer, registration and constructor execute the real built-in definitions; THIRST/PAIN fixtures select these actual objects. Generic limit fixtures inject separate controlled definitions. `stat-definitions.json` records the actual ordered built-in definitions.
- `InventoryItem`: original Use and primitive metadata/flag accessors. Its entity superclass and unrelated interfaces are isolated; controlled constructors supply state. Factory, condition-copy, visual-sync and network effects remain explicit logged boundaries.
- `LuaTimedActionNew`, `NetTimedAction`: original construction/lifecycle/validity/update and callback conversion methods. Lua table, converter and caller are controlled boundary stubs, not a claim of full Lua-VM equivalence; the separate actual-Kahlua harness covers admitted Lua functions.

The projected classes are not recompiled from decompiler output or reconstructed formulas. `Oracle.java` only supplies inputs, invokes methods, reads outputs and serializes raw bits. Generic language-operation fixtures use direct Java expressions; JDK random fixtures use the actual bundled `java.util.Random`.

## Controlled boundaries

Dependency stubs deliberately provide:

- `GameTime` multiplier and server milliseconds, rather than the full game loop or synchronization model.
- Occupied-seat status, actor traits, parent types and original collection initial state.
- Character visual-state hooks, progress UI and isolated sound/network dependencies.
- Thermal node inputs/body-part identities; actual projected PZMath abs/sign/clamp now execute.
- Inventory item IDs/ownership and callbacks. Callbacks record **ordered events**; their full implementations do not run.
- A nonnull processing cell by default, or an explicitly null one.
- Server mode, no connected client, action completion callback return values, and no packet writes. `ActionManager.update` makes the actual completion/cleanup decision.
- For Lua action fixtures, callback values and transaction-manager query results are injected. Callback ordering is recorded, including the updated currentTime at Lua update. Packet cancellation is logged, not transmitted. BaseAction animation cleanup is an explicit no-op boundary; game visual/equipment cleanup is not admitted.

Synthetic ItemContainer and Thermoregulator constructors initialize fields to JVM defaults. This is a controlled fixture state, **not** the complete original constructor state. Inventory fixtures start dirty/drawDirty false intentionally. Original BaseAction and Action constructors do execute.

The UTF-8 helper is created fresh per vector rather than being fetched from the full GameWindow thread-local instance. The corpus verifies method behavior, not thread-local interaction or multithreaded encoder reuse.

## Corpus and repeatability

The current corpus contains 5,417 vectors: numeric 3,183; string codecs 28 each; RNG sequences 36; cent correction 728; capacity 144; effective capacity 592; BaseAction traces 49; body multipliers 45; thermal action 100; server-action traces 26; inventory mutation 12; time arithmetic 89; stat transitions 86; item use 122; Lua action lifecycle 63; network duration 86. The generated manifest is authoritative for counts after subsequent extensions. Random vectors contain many draws and exceptional-bound operations; trace vectors contain multiple updates/commits.

Generation executes the same ordered inputs in three fresh Java processes. All outputs must agree exactly before a corpus is admitted. A Java reflection/linkage/setup failure is emitted as `oracle_error` and aborts generation; it cannot become an expected gameplay outcome.

Raw integer bits and f32/f64 bits are encoded as lowercase fixed-width hex. Long JSON values use decimal strings; arrays and callback event order are preserved. See `docs/contracts/oracle.md` for family input contracts and the generator for concrete examples.

Successful Java↔Java repetition proves only these isolated inputs repeat under the recorded configuration. It does not prove full-game determinism, candidate equivalence, save interchange, pixel identity or PCM identity. Rust results must be compared separately against this corpus; source-level tests that restate the formulas are insufficient.
