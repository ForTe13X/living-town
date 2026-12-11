# Historical Changelog & Archived Checkpoints

This file archives the completed historical R0–R3 compatibility research checkpoint moved out of [EXEC_PLAN.md](EXEC_PLAN.md). Active procedural sandbox work and regional engineering records remain in [EXEC_PLAN.md](EXEC_PLAN.md).

## Prior compatibility checkpoint

The following record captures the completed R0–R3 reference research. Its remaining fidelity milestones describe the former plan. Use `./tools/dev.ps1 -Action VerifyReference` for its Java and Lua corpus. The active sandbox criteria are in [EXEC_PLAN.md](EXEC_PLAN.md).

Goal: finish **R0–R3, four of the eight fidelity milestones**, with screenshots and a lengthy coherent gameplay recording with commentary. The complete simulation/save/visual/audio fidelity target remains intact. R4–R7 are later milestones, not completed by a method corpus or by reference footage.

Primary specification: `../zomboid-bevy-research/fidelity-plan.html`. Reference JAR SHA-256: `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`. Direct runtime identity is **42.22.2 / 3d39148846**; passive instrumentation adds the observed `agents=1` version suffix.

### Gate status

| Gate | Current state | Authoritative evidence |
| --- | --- | --- |
| R0 freeze and reproduce reference | Reference qualification verified, with measured raw audiovisual nonrepeatability and unresolved inputs explicitly retained under the original gate | `docs/reference-manifest.md`, `docs/evidence/observation-effects.md`, `docs/evidence/reference-repeatability.md`, private manifests and accepted capture |
| R1 compiled-method coverage map | Verified structural and bounded behavior map | `docs/coverage/COVERAGE.md` and the local structural receipts, `ADMITTED_METHOD_MATRIX.md` |
| R2 differential harness and language layer | Verified for the admitted corpus in debug and release, including deliberate corruption detection | `local/reports/differential-debug.json`, `differential-release.json`, original-code and Kahlua manifests |
| R3 actions/inventory/survival region | Verified for the admitted method boundaries, semantic cases and explicit host stubs | `docs/contracts/compat-core.md`, `docs/contracts/oracle.md`, method/fixture matrix, combined differential reports |
| Visual deliverables | Eight-minute cast rendered and inspected; Bevy screenshots inspected | `local/evidence/survival-lab-reference-cast.mp4`, SRT, walkthrough manifest, narration validation, `bevy-final/` |

R0 closes reference qualification, not deterministic whole-engine replay. The three-scene raw framebuffer and PCM measurements failed exact equality; their unreset inputs remain explicit. Whole-world execution, exact save files, candidate pixels/PCM and native replacement behavior remain unproven.

### Verified implementation

- Rust workspace: `java_compat`, `pz_formats`, `compat_core`, `diff_runner`, `bevy_client`; exact Bevy 0.20.1 and Rust 1.97.1, committed `Cargo.lock`.
- **6,353 vectors / 20 families**, zero candidate mismatches or setup errors in both debug and release. The comparator detects an injected wrong expected value.
- **5,417 Java vectors** repeat identically across three fresh Java-25 processes. Fifteen projected classes retain and hash-verify **116 original Code attributes**, plus the explicitly identified original time-arithmetic fragment. Retention is not dynamic method coverage.
- **936 literal-Lua vectors** execute verbatim installed functions in the installed Kahlua VM and repeat identically across three fresh processes. Seventeen missing-getSickness partial failures are preserved, not repaired.
- Full instruction map: 5,125 classes, 57,918 methods, 392 native declarations, 1,975,118 instructions; all instruction extents and direct branch/handler destinations checked. Independent `javap` cross-check passes for nine classes. Root selectors cover 25 domains / 220 overloads; every package has explicit ownership, dependencies and inspection status.
- Full-game passive-observer check: six fresh original-engine JVMs, three per arm, 78 successful queries. Each arm repeats; three raw version-marker differences are retained. The other twelve query keys match across all trials. This does not establish active-recording or whole-game equivalence.
- Workspace formatting, clippy with warnings denied, and tests run against the integrated sources. Logs live under `local/`.

### Evidence delivered locally

The accepted native walkthrough is `walkthrough02`, not the earlier diagnostic takes. It used original-game Lua/action APIs with programmatic input; no desktop UI automation was needed. All twelve chapter markers occurred without controller action errors. The player died after the zombie encounter; the commentary follows that failure.

The cast is approximately **8 minutes, 1920×1080 H.264, stereo game audio plus authored English voice and timed subtitles**. Its source contains 6,340 VFR frames and native float32 mixer PCM at 32 kHz / six channels. Readback counters report no dropped queue frames or read failures. The viewing mix and H.264 are media, not bit-exact candidate reference buffers.

Bevy's current application is a live compatibility inspector. It displays an explicitly labeled original-game image and evaluates Rust vectors. It does not present that image as Bevy gameplay rendering. Screenshots come from Bevy's own screenshot API.

### Reproduce

```powershell
.\tools\dev.ps1 -Action VerifyReference
.\tools\dev.ps1 -Action Coverage
.\tools\dev.ps1 -Action Client
```

Run from the repository root. `VerifyReference` requires the acquired reference installation and regenerates its private corpora.

### Next bounded task (historical R4–R7 scope)

R0–R3 is the requested four-of-eight checkpoint. The former next milestone was R4: a bounded world encounter matched update-by-update, including movement, perception/navigation, native request/results and combat ownership. R5 added complete binary save interchange; R6 candidate visual/PCM fidelity; R7 integrated the verified slice and educational release decision.
