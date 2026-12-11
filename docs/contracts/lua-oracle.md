# Literal installed Lua oracle

The oracle executes three unmodified function slices from the installed game scripts in the installed Kahlua compiler/VM and its standard library. It does not replace the functions with independently reconstructed formulas. Host engine services are explicit fixtures, so this is a selected function oracle rather than a complete game session.

```powershell
py tools/lua_oracle/build_corpus.py
```

The builder compiles the generic Java transport using available `javac`, then runs the bundled Java 25 runtime with the exact reference JAR. It creates only ignored `local/lua_oracle/` files. Installed game files remain read-only. Corpus, source/host hashes, commands, raw outputs, JVM errors and three-run repeatability live there.

The VM uses the original class bytes and resources through an isolated loader. Only `zombie.core.Core.debug=false` is stubbed for this boundary. This isolates the VM from full engine initialization and avoids mixing signed game packages with the unsigned diagnostic host class. Kahlua's `debugOwnerThread` is explicitly bound to the transport thread for `pcall`. The installed `stdlib.lua` is loaded with the game's directory as process working directory; its hash is recorded.

## Literal source boundaries

| Family | Installed source | Function |
| --- | --- | --- |
| pain_duration | media/lua/shared/TimedActions/ISBaseTimedAction.lua | adjustMaxTime |
| drink | media/lua/shared/TimedActions/ISDrinkFromBottle.lua | drink |
| drink_duration | media/lua/shared/TimedActions/ISDrinkFromBottle.lua | getDuration |

Function slices are extracted from a `function Owner:method(` declaration to the next top-level function declaration, preserving the selected source text. File hash, selected-slice hash and first line are recorded. Acquired function bodies are not copied into tracked tooling; the generated combined script stays private under `local/`.

## Host contract and schema

`pain_duration` inputs: `max_time` as f64 bits; integer `unhappy`, `drunk`; four `pains` as f32 bits for hand/forearm nodes; `ignore_hands`; `temp_modifier` as f32 bits. Output: `{value:f64_bits}`. Mood/body methods return injected host values. Float host returns widen to Kahlua doubles before the original Lua arithmetic. Four-node enum/index boundaries are explicit fixture services.

`drink_duration` inputs: `uses` as f64 bits and `instant` boolean. Output: `{value:f64_bits}`. This invokes the duration helper directly; it does not claim that the constructor accepts all these raw inputs without normalization.

`drink` inputs: `uses`, `percentage` as f64 bits; `thirst`, `poison`, `sickness`, `fluid` as f32 bits; booleans `owned`, `tainted`, `iron_gut`, `weak_stomach`, `server`, `stats_has_sickness`. Output: `{thirst,poison,fluid,events,exception}`. Output state fields are f32 bits. Event strings preserve order: `sync_thirst`, `set_poison`, `send_damage`, `adjust_fluid`.

Character stats and fluid calls are controlled hosts: stats mutation narrows parameters to float, thirst clamps to [0,1], poison to [0,100], and fluid adjustment narrows the original Lua result to float. Inventory ownership, traits, server status and callbacks are injected. This validates literal script logic and the stated host boundary; it does not validate all actual engine state updates or synchronization.

## Preserve the missing getSickness anomaly

The script calls `stats:getSickness()` in the tainted-water branch. The indexed compiled `zombie.characters.Stats` class has no method by that name. `stats_has_sickness=false` therefore deliberately leaves the method absent in the host. The literal function first removes thirst and emits its sync callback, then raises `Object tried to call nil in drink java.lang.RuntimeException` before fluid reduction when the poison short-circuit permits the call.

The expected `exception:"missing_getSickness"` is a documented normalization of that specific controlled missing-method error. Its raw Kahlua message remains outside expected data in the vector's observation. Any unexpected error fails corpus generation rather than becoming a passing fixture. `stats_has_sickness=true` installs an explicit controlled host alias to exercise the remaining branch; this is neither an engine repair nor evidence that such an alias exists during normal gameplay.

## Measured results

The initial corpus has **936 vectors**: 400 pain duration, 516 drinking state/event cases and 20 duration cases. Three independent Java/Kahlua process runs produce zero differences. Seventeen cases preserve the partial mutation followed by the missing-method error. The candidate core comparison also reports all 936 passing within this host contract; the integration owner records final debug/release corpus reports.

Corpus SHA-256: `09f8a0d8b3c15480aba1cae6a0f12188e2d92dd1a40e56c52366d94b743cd52a`. Full literal-Lua module loading, Java bridge converters, live world/player state, networking and game audiovisual behavior remain separate boundaries.
