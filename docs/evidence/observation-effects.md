# Full-game observation-effects probe

The capture agent was compared against an agent-free full-game JVM at a deliberately small main-menu boundary. **All thirteen queries succeeded in six fresh processes. Each arm repeated identically across its three trials. The full raw comparison has three differences: the instrumented game's version string explicitly adds `agents=1`. The other twelve query results match in all six processes.**

This is measured evidence about passive instrumentation at the listed scalar/content boundary. It is not a claim that instrumentation leaves game timing, world state, rendering or audio unchanged.

## Actual setup

Both arms load the same ordinary local `ReferenceProbe` Lua mod through the game's normal mod loader and `OnMainMenuEnter` event. The mod queries real, fully initialized game objects and content. It does not use a projected class, a stubbed Stats implementation, a custom Lua VM or the diagnostic agent's command channel.

Each trial has its own private cache. Both arms use the same native-access flags, 3072 MiB heap, offline mode, Java classpath and copied game options. The instrumented arm adds only the `-javaagent:<snapshot>=<empty-command-directory>` flag, apart from each trial's intentionally distinct cache/agent-output path. The comparator verifies the remaining command arguments agree and all six resulting options files have the same hash.

The capture-agent snapshot includes the real GameWindow logic and RenderThread hooks. No video, PCM, input or Lua command was submitted to it: all six command directories remain empty. Consequently this measures its passive hook/loading effect, not the overhead or consequences of active recording.

All trial processes were started by the probe runner and stopped through their own returned process object/PID. Existing gameplay and Bevy processes were not enumerated or stopped. The acquired installation was not modified by the tooling; mods, caches and logs are under ignored `local/observation-effects/`.

## Measured query results

The values below are the actual strings returned through the engine's Lua/Java host and ordinary logger. They are compared as ordered JSON records; no raw-float-bit or framebuffer equality is implied.

| Query | Agent-free result | Instrumented result |
| --- | --- | --- |
| Core version | `42.22.2 3d39148846` | `42.22.2 3d39148846 agents=1` |
| Bullet version | `1.0.0.28` | Same |
| Loaded item count | `5092` | Same |
| Legacy recipe count | `0` | Same |
| Craft recipe count | `965` | Same |
| Apple definition display name | `Apple` | Same |
| Apple definition weight | `0.20000000298023224` | Same |
| Fresh real ItemContainer capacity | `50` | Same |
| Capacity after requesting 5000 | `100` | Same |
| Effective capacity for capacity 45 / null actor | `45` | Same |
| Actual cent correction of 1.005 | `1.0099999904632568` | Same |
| Actual cent correction of -1.005 | `-1` | Same |
| Real Stats thirst set/remove/add trace | `0.699999988079071,0.5999999642372131,1` | Same |

Unlike the earlier static initializer inspection, this directly observes the loaded engine's version accessor. It establishes the runtime display identity **42.22.2**, revision **3d39148846**, for this pinned installation. It does not authenticate the seller or add publication rights.

The version difference is retained in the raw report. Original `Core.getVersion()` bytecode calls `IntegrityReport.currentSummary()` before building its return value; the measured suffix is consistent with that observer/integrity metadata. No attempt was made to hide the agent or remove the suffix. The comparator intentionally exits with status 1 for these raw mismatches.

## Results and provenance

Authoritative private evidence from this run is at:

`local/observation-effects/comparison`

An unchanged evidence copy is also available at `local/reference/observation-effects/comparison` for this checkpoint.

It contains each trial's `launch.json`, ordinary stdout/stderr, captured query JSONL, snapshot agent JAR, a launch manifest and `comparison.json`. The coordinator may copy this evidence into the main workspace's ignored evidence directory; preserve these original provenance records and hashes.

- Processes: **6**; three agent-free and three instrumented.
- Query observations: **78 successful / 0 unavailable**.
- Within-arm repeatability: **3/3 identical outcomes in each arm**.
- Raw cross-arm differences: **3**, each at `core.version`.
- Separately named non-identity boundary: **12 keys / 72 observations / 0 differences**. This secondary result does not erase the three raw version mismatches.
- Agent-free canonical outcome SHA-256: `528ffd0cf5737f91a2ca094f68635d4c212621c5e853a1dfd3c0ca6bdd9fdc04`.
- Instrumented canonical outcome SHA-256: `0c99d31583ee860eeb9144ffc46eafee8dd110efe50f575ebc09a89a3ef65e64`.
- Probe Lua SHA-256: `9a5a2336d7a724b75d393824a7ff5db4d33a1f734b7d7e23079c37b99a02309a`.
- Capture-agent snapshot SHA-256: `e98c698a0fef42fc23fa83091d1d78082016e1ca71ce0648cf5c4a35b84ef322`.
- All six post-run options files: `26ece92e2d05d44a291803801a18c9a3ceb9f6ccf21eb25915b54fd4bccdaeae`.
- Reference JAR: `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`.

`getFileWriter` returned nil in this main-menu context. A preliminary smoke attempt therefore produced no result file and was excluded from the final six trials. The final identical probe prints its JSON records through the ordinary game logger in both arms. The process runner captures those lines and requires all thirteen records plus a completion marker before accepting a trial. No query was silently dropped. Raw unavailable/error fields would remain in logs, while capability status would be compared explicitly; all final queries succeeded.

## Reproduce

From the implementation workspace, using a fresh run-set name:

```powershell
tools/observation_probe/run_probe.ps1 -Trials 3 -RunSet comparison-new
py tools/observation_probe/compare_probe.py local/observation-effects/comparison-new
```

The default agent JAR path points to the isolated capture worktree; pass `-AgentJar` to select another explicitly recorded snapshot. The runner snapshots the options template before its trials, launches only its own processes, and refuses to overwrite a run with an existing launch record. The comparator verifies actual agent instrumentation markers in instrumented logs and their absence in agent-free logs.

Expected result with this build is repeatability within each arm and the explicit version marker difference. A different outcome or agent build must create a new report; it is not covered by the hashes above.

## Limits remaining for R0 and later stages

This closes the coarse original-versus-instrumented scalar/content observation check. The ordinary mod itself is present in both arms, so it is not a mod-free baseline. It does not measure active recording overhead, native DSP pass-through effects, exact update scheduling, RNG interleaving, visual/PCM repeatability, whole-world state or candidate equivalence. R0's separate three-scene raw-capture repeatability measurements must address their own observation boundaries and unresolved inputs. Integrated encounter, save and candidate visual/audio parity remain R4–R6 work.
