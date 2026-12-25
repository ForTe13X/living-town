# Survival Lab Reports & Verification Index

Canonical repository index of execution plans, engineering evidence dossiers, automated quality gates, and wave milestones (`v215` baseline through `v55+` Living World Waves 1–10).

## 1. Authoritative Anchors

| Document | Scope |
| --- | --- |
| [`docs/EXEC_PLAN.md`](../docs/EXEC_PLAN.md) | Active PCG V2 (`v300`/`v400`) and Living World (`v47`–`v55+`) execution anchor and historical `v215` deterministic regional record |
| [`docs/CHANGELOG.md`](../docs/CHANGELOG.md) | Archived historical R0–R3 reference compatibility checkpoint (`6,353` differential vectors) |
| [`docs/evidence/REPORT.md`](../docs/evidence/REPORT.md) | Consolidated historical regional engineering report (`298` evidence files in [`docs/evidence/`](../docs/evidence/)) |
| [`docs/evidence/dual-gpu-baseline-p1.md`](../docs/evidence/dual-gpu-baseline-p1.md) | Dual-GPU parity baseline and CIE Lab `b*` visual verification record |
| [`docs/evidence/landscape-frame-baseline.md`](../docs/evidence/landscape-frame-baseline.md) | Live landscape update interval and streaming CPU profiling baseline |
| [`docs/terrain-climate-plan.md`](../docs/terrain-climate-plan.md) | Continuous terrain relief, coastal/inland hydrology, and seasonal climate roadmap |
| [`docs/building-generation.md`](../docs/building-generation.md) | Architectural grammar, design schools, and room/fixture siting specification |
| [`docs/illinois-district-patterns.md`](../docs/illinois-district-patterns.md) | Measured Midwest block proportions, freight corridors, and commercial frontage studies |

## 2. Living-World Wave Milestones (Waves 1–10)

| Wave | Milestone Scope | Key Verified Artifacts & Code Paths |
| --- | --- | --- |
| **Wave 1** | Living-world unification, `SLSAVE01`/JSON persistence, spatial acoustics, HUD unification, worldgen cache hygiene | `crates/sandbox_world/src/save_binary.rs`, `crates/sandbox_world/src/sku_custody_v52.rs`, `crates/sandbox_world/src/dining_v53.rs`, `crates/bevy_client/src/hud.rs` |
| **Wave 2** | Executable `G1`–`G8` Advanced Critic Gates replacing proxy shortcuts | `crates/sandbox_world/src/frontier_critic_engine.rs`, `crates/bevy_client/tests/advanced_critic_gates_g1_g8.rs`, `crates/sandbox_world/src/completion_metrics.rs` |
| **Wave 3** | Interactive player driving (`Car`/`Rv`/`Bicycle`), cutaway vehicle custody, `613+` GLB/KTX2 asset pipeline remediation, RTX 4090 long playthrough captures | `crates/art_baker/src/glb_opt.rs`, `tools/validate_asset_library.py`, `crates/bevy_client/src/native_movie.rs` |
| **Wave 4A–4B** | Exact `dt`/yaw-invariant VAT motion vectors, 3D prepass pixel-truth CI, dihedral curvature/cavity AO baking, `C4` mod-90° paving, `3,840`-variant indirect horizon massing | `assets/shaders/crowd_vat.wesl`, `tools/ci_dual_gpu_visual_diff.py`, `crates/worldgen/src/regional/urban_v3_ribbons.rs`, `crates/bevy_client/src/city_block_indirect.rs` |
| **Wave 4C** | `StageDag` parallel waves & `240 m` Voronoi halos, 64-bit `BLAKE3` elevation datum signing, unified visual-acoustic material ontology (`41` families), `SLSYNTH1` synthesis cache | `crates/worldgen/src/regional/layer.rs`, `crates/worldgen/src/regional/datum_signing.rs`, `crates/art_baker/src/material_ontology.rs`, `crates/art_baker/src/synth_cache.rs` |
| **Wave 5A** | Ring-1 toroidal continuum granular tracks & two-way shallow-water wakes, inertia-bounded tool/melee solver, 36-garment 2D-sewing-pattern OGC cloth & 48 `GroomLab` hair guides (`243`-somatotype `--fit-triptych`) | `crates/sandbox_world/src/physics_kinetics.rs`, `assets/shaders/ring1_continuum.wesl`, `crates/sandbox_world/src/biomech_v12.rs`, `crates/sandbox_world/src/resident_dna.rs` |
| **Wave 5B** | `P16` `512²` VRCS `8×8` tile retirement, `P18` OpenPBR wet-porosity/sheen & Beer–Lambert spectral water, `P7` `SLSHRD01` Merkle-sharded `102.4k` resident migration, `P8` `<=6`-room BFS acoustics & SPSC ring, `P6` Truth Tracks | `crates/sandbox_world/src/county_shards.rs`, `crates/sandbox_world/src/acoustics_3d.rs`, `assets/shaders/water.wesl`, `crates/bevy_client/src/site_observation.rs` |
| **Wave 5C** | `P19` UN-guided ontological pseudo-survey (`SLSURV01` `ISIC`/`ICATUS`/`COICOP`/`WCO HS`) & `P20` BSC `Xar<T>` zero-realloc slab arrays + Rattle-style executable contracts | `crates/sandbox_world/src/pseudo_survey.rs`, `crates/sandbox_world/src/xar_contracts.rs` |
| **Wave 7–8** | Daily-life verb/restroom/SKU parity (`wave7_parity_nav_sku_fx`), `P14b` 16-seed `v300`/`v400` seam & `nav_topology` fuzz critic, `P15` `16 km` `PackedHorizonArena` & `HorizonFrustumHiZCuller`, `P17` `32 B` NEE-AT `AdaptiveLightTree`, `P21` *Farcamp* reversible wilderness wave ecology | `crates/sandbox_world/src/farcamp_wave.rs`, `crates/sandbox_world/tests/wave7_parity_nav_sku_fx.rs`, `crates/sandbox_world/tests/wave8_sota_gaps.rs`, `crates/bevy_client/src/lighting_cycle.rs`, `crates/bevy_client/src/assembly_view/distant_lod.rs` |
| **Wave 9–10** | Systemic visual/terrain/vehicle/weather remediation, stratified `P19` survey realization & active upstream prior steering, live runtime `P21` *Farcamp* fold/unfold/migration wiring with zero double-counting & walkable spawns, thread-safe atlas cache atomic temp-file writes, and `G3` Wave 10 orphan-wiring closure | `crates/sandbox_world/src/pseudo_survey.rs`, `crates/sandbox_world/src/farcamp_wave.rs`, `crates/sandbox_world/src/lib.rs`, `crates/sandbox_world/src/frontier_critic_engine.rs`, `crates/worldgen/src/region.rs`, `crates/worldgen/src/regional.rs` |

## 3. Executable Quality & Truth Gates

| Gate / Suite | Command / Entrypoint | Verified Scope |
| --- | --- | --- |
| Workspace Format & Lint | `cargo fmt --all -- --check` & `cargo clippy -- -D warnings` | Zero formatting drift, zero Clippy warnings |
| Asset Library Ontology & PBR | `python tools/validate_asset_library.py` | `613` full-PBR GLBs, `41` material ontology families, zero missing Rust refs |
| Visual CIE Lab `b*` & Budget CI | `python tools/ci_dual_gpu_visual_diff.py --self-test` | Biome color neutrality & `<= 16.7 ms` `p95`/`p99` frame budget gate |
| Advanced Critic Gates (`G1`–`G8`) | `cargo test -p bevy_client --test advanced_critic_gates_g1_g8` | Frame-rate invariance, hysteresis, zero-orphan live wiring (incl. `FarcampWaveField`), shader hygiene, zero-alloc/24-voice cap, material/overdraw, Lab `b*`, WCAG AAA & honest ledger |
| Honest Completion Ledger (`T1`–`T8`) | `cargo test -p sandbox_world --lib completion_metrics` | Live anti-gap-blindness rubric across Tracks `T1`–`T8` |
| SOTA Seam, Survey & Wave Ecology | `cargo test -p sandbox_world --test wave8_sota_gaps` + `pseudo_survey` + `farcamp_wave` + `xar_contracts` | 16-seed `v300`/`v400` seams, `P19` closed-loop census realization, `P20` `Xar<T>` contracts, `P21` conserved wave fold/unfold & named-citizen isolation |

## 4. Open Engineering Debt (Honest Ledger Tracking)

In line with anti-gap-blindness reporting (`crates/sandbox_world/src/completion_metrics.rs`), the following items remain tracked outside static unit tests:
- Post-Wave-10 RTX 4090 live visual & long playthrough re-verification across all `--visit` presets.
- Multi-hour interactive human playtesting and `>8 h` desktop soak telemetry.
- Branch integration (`feat/p0-p5-living-world`) and public release synchronization once Wave 10 verification signs off.
- Private local recordings, traces, and reference artifacts remain strictly under ignored `local/` (`CRATE_LOCAL_DIRS=0`, `PAID_OUTSIDE_LOCAL=0`).
