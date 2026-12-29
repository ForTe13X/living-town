# Procedural sandbox execution anchor

## Fields and forests

Use the [play and profiling guide](vegetation.md) to find a field, follow its woodland margin and measure the route. The [measurement record](evidence/vegetation.md) separates timed frames from the hypothetical cost of a larger population. Near plants and distant proxies must follow the same living terrain. Keep camera paths, benchmark populations and shader inputs out of world generation and saved state.

## Occupied towns and the use of fitted rooms

Start with the [play guide](occupied-towns.md) and [engineering evidence](evidence/occupied-towns.md) for current work on the regional engine. The versioned atlas, occupied parcel, storey plan and installed fitting determine what the user can actually do at a site.

* Follow a route from a county road to a legal parking place, entrance and landing. The same terrain and access rules apply to residents who approach from outside or from another floor.
* Place a service only where a person can reach and operate it. A household can share a kitchen or washroom. A business can assign different jobs on different floors. An installation can offer several actions, while its approach limits concurrent use.
* Link an action to a claim, available utilities, stock and payment where applicable. Check what is reserved, released or consumed on completion, departure, interruption and reload.
* Fit the visible equipment, contacts and moving parts to those decisions. The [Houdini workshop](../tools/houdini/README.md) can rebuild the portable geometry. The game runs from the checked-in kit.

Keep site discovery in visits and camera behavior in the client. Test unfamiliar building plans and combinations of services, then play through ordinary interactions on several seeds and floors. Earlier milestones below describe their own generators and checks.

## Living-world architecture (`v47`–`v55+`) & Wave 1–17 unification

Active procedural sandbox work has advanced beyond the legacy `v215` regional grid baseline onto the unified **`v300`/`v400` PCG V2 / `v47`–`v55+` living-world architecture** (`feat/p0-p5-living-world` / local `main`, with Wave 14 on `origin/wave14-p24-polyglot-zen`, Wave 15 on `origin/wave15-realism-fab-qa`, Wave 16 on `origin/wave16-fab-debt-and-distant-grass`, and Wave 17 on `wave17-chlorophyll-trees-and-eteru-mist`). All historical `v215` and earlier regional milestones are preserved below as the deterministic regional-generation record.

### Wave 17 forest hierarchy and interactive ground mist

- **P33** introduced a canopy hierarchy with 16 × 16, 8 × 8 and 4 × 4 cells per tile. The tree counts summarize a density model. Ring 2 uses the first level in 96 m tiles and Ring 3 uses the second in 384 m tiles.
- The original 10 million stems over 15.04 km² test exercised synthetic tiles. Retention counts and estimated storage cannot establish a count of GPU draw calls or a speedup. The 12 px projection and 60 m distance checks are model helpers. The live renderer switches ownership at the boundary of streamed outdoor chunks. See the [current measurements](evidence/vegetation.md).
- **`P34` `Atelier Eteru` (`0swBuFWfUek`, `Rust + Bevy 0.20`) Multi-Layer GPU Fluid Ground-Mist & Unified `AetherWind` (`assets/shaders/{ground_mist_fluid.wesl,ground_mist_render.wesl}`, `crates/bevy_client/src/assembly_view/{ground_mist.rs,mod.rs}`):**
  - Implemented a 4-pass `@workgroup_size(8, 8, 1)` toroidal `128×128 @ 0.50 m` (`64×64 m`) incompressible 2D Eulerian fluid compute solver (`mist_advect_and_inject` Semi-Lagrangian advection + direct body/foot footprint clearing + counter-rotating Kármán dipole wake vortices + expanding landing/stride rings + equilibrium refill; `mist_vorticity_and_divergence` with workgroup-shared vorticity confinement curl-back; 6-iter ping-pong `mist_jacobi_pressure`; `mist_project_velocity`; `0` texture taps, `0` unwrapped `globals.time`, `4` persistent `ShaderBuffer`s, `0` steady-state heap/asset allocations).
  - Implemented an 8-layer terrain-hugging volumetric `GroundMistMaterial` (`ground_mist_render.wesl`, `0` texture taps via bit-exact u32 PCG wisp turbulence + zero-readback `mist_field`, grazing-angle anti-slice fade `smoothstep(0.10, 0.36, |V.y|)`, smooth quadratic dome height taper, `@if(DEPTH_PREPASS)` soft-z feathering, and `rec709_luma`-modulated Henyey-Greenstein forward scattering) coupled to deterministic `AetherWindState` (`sample_aether_wind`) and weather/time regimes (`0.0` clear midday washout; billowing dawn/night/wetland/fog mist; indoor & subterranean culling).
  - Verified `ground_mist` `5/5` PASS (both WESL->WGSL compiles incl. `DEPTH_PREPASS`, dipole `+ω/-ω` symmetry, `76.3%` Jacobi divergence reduction, symmetric landing rings + refill, `0` steady-state allocs), `headless_plugins` `12/12` PASS (`0` schedule ambiguities), `g3_wave17_chlorophyll_forest_and_eteru_fluid_mist_live_wiring` (`12/12` `G1`–`G8` + Wave 14–17 `G3`), **`24/24` `sl_pipeline.py qa --tier 2 --out-dir local/qa_wave17`** PASS (`0` Clippy warnings), and live RTX 4090 Vulkan Plates (Woodland Chlorophyll aggregates, Nocturnal & Dawn Fog Courtyards, Wetland Dawn Mist, Clear Midday zero-washout check) + `240`-frame `30 fps` `AVX-512VBMI` Fluid Mist MP4 (`0` black frames, `peak = -6.00 dBFS`, `0` clipped samples).

### Wave 16 — `P30` UE Fab 9-Dimension Asset Remediation, `P31` `@EvaFrise` Distant Grass & ForestTools Habitats, and `P32` `@TimurMurMurik` Ubiquitous Water–Sand Continuum Physics (verified on `wave16-fab-debt-and-distant-grass` & RTX 4090)

- **`P30` Idempotent UE Fab 9-Dimension Static GLB Remediation & Validator Pairing (`crates/art_baker/src/{glb_opt.rs,main.rs}`, `tools/validate_asset_library.py`, `assets/kits/{models,vegetation}/`):**
  - Added parallel `rayon` `art_baker remediate-fab-batch` (`remediate_glb_fab_debt` / `remediate_fab_batch`) executing all 6 safe, idempotent static-GLB remediations (`FAB-GEO` generic DCC rename, `FAB-PBR` binary metallic snap & non-emissive crushed-albedo lift `>= 0.045`, `FAB-UV`/`FAB-TEXEL` dominant-face triplanar reprojection + MikkTSpace tangents strictly on shared tiling `../shared_pbr/` surfaces, `FAB-LOD` `<stem>_LOD1` decimation outside `scenes[0].nodes`, `FAB-COL` tight-fit `UBX_`/`UCP_` proxy nodes outside `scenes[0].nodes`, and `FAB-META` `asset.extras.ue_fab` stamping), while auto-skipping `characters/`, `skins`, `animations`, morph `targets`, and `character_manifest.json` SHA-256-pinned assets (`7/613` skipped).
  - Refined `tools/validate_asset_library.py --fab-audit` sibling LOD pairing & `character_manifest` collision recognition without relaxing any of the 8 asset CI gates.
  - Executed root batch remediation across all `613` GLBs (`606` static GLBs updated; Pass 2 `--dry-run`: **`0` modified**, 100% idempotent; `scene0_tris = 1,100,111` unchanged; `0` errors across all 8 CI gates): lifted **`FAB-PBR 500 -> 601/613`**, **`FAB-TEXEL 513 -> 549/613`** (`median 6.5 px/cm`), **`FAB-UV 556 -> 567/613`** (`1.03×` stretch, `0` degen), **`FAB-GEO 608 -> 609/613`** (`0` generic names), **`FAB-LOD 195 -> 612/613`** (`440` LOD chains), **`FAB-COL 43 -> 612/613`**, and **`FAB-META 8 -> 491/613` (`61.4×` full 9-dim PASS lift; `-86.6%` total warnings `1,868 -> 250`)**.
- **`P31a` `@EvaFrise` `FT DistantGrass v2` Single-Noise Terrain Shader & FG↔BG Seam Blend (`assets/shaders/natural_soil.wesl`, `crates/bevy_client/src/assembly_view/{substrate.rs,outdoors/grass_wind.wesl}`):**
  - Added pure integer-PCG `ft_distant_grass_eval` inside `natural_soil.wesl` (`0` extra texture bindings, `0` extra texture taps -> `G4 <= 16` runtime / `<= 18 <= 20` static, `0` unwrapped `globals.time`): tangent-projected virtual blade parallax (`0.12–0.22 m`), root-to-tip micro-AO (`0.68–1.08`), `5–18 / 18–95 / 95–165 m` FG↔Mid↔BG envelope with Nyquist screen-space anti-shimmer damping, wrapped `[0, 3600)` wind-wave gust streaks phase-locked to `grass_wind.wesl`, and live PBR radiance-gated sun-facing faux SSS translucency (verified dark at night in Plate D).
  - Upgraded `grass_wind.wesl` with a `22–38 m` outer tip-settle fade band + synchronized `MOTION_VECTOR_PREPASS` and ground-up normal harmonization; wired bounded `compute_soil_wind_time_secs` into `substrate.rs` (`8/8` PASS).
- **`P31b` `@EvaFrise` `ForestTools` Smart Habitat Clustering, Bi-Directional Exclusion & Climbing Ivy (`crates/bevy_client/src/assembly_view/{outdoors.rs,outdoors/habitat_cover.rs,civic.rs,third_places.rs}`):**
  - Added `HabitatClusterKind` (`MotherTreeUnderstory`, `RiparianSedgeCluster`, `MeadowWildflowerDrift`, `WoodlandEdgeShrubs`) and compact `0.5 m` (`64×64` = `8 KiB`) O(1) `FoliageExclusionGrid` masking road/sidewalk splines, building footprints/porches, water basins, and tall trunks with smooth overhead `canopy_shade` drip rings (`outdoors.rs` `14/14` PASS).
  - Added `emit_climbing_ivy_vines` (`Column`, `WallFace`, `LintelBeam`; `Surface::GroundedBark` + shingled ovate `Surface::CutTurf` sprays, `G6`-clean) wired live onto `CivicPlaza` pergola columns, lintel beams (`>= 2.65 m` headroom), and planter retaining walls (`civic.rs` `3/3`, `third_places.rs` `6/6`).
  - Repaired `habitat_cover.rs::botanical_card_mesh` double-tinting (`botanical_card_vertex_tint` luma-normalized neutral AO instead of dark linear RGB multiplication over `prairie-understory-Diffuse.ktx2`), restoring sunlit emerald meadow/forest ferns verified in live RTX 4090 before/after captures.
- **`P32` `@TimurMurMurik` Dynamic Ubiquitous Physics — Coupled Granular Avalanches, Wet-Sand Adhesion, Chromatic Caustics & Cellular Foam (`assets/shaders/{ring1_continuum.wesl,water.wesl}`, `crates/bevy_client/src/assembly_view/continuum_field.rs`):**
  - Widened the race-free Ring-1 compute snapshot (`wave_h_prev`, keeping exactly `4` persistent `ShaderBuffer`s) to `vec4(wave_h, granular_h, pore_wetness, wave_vel)` so `continuum_step_grid` executes symmetric mass-conserving 4-neighbor granular angle-of-repose avalanches (`wet_sand_repose_slope`: dry `0.625`, damp capillary cohesion peak `0.966` at `w=0.35`, saturated `0.325`), adhesion-modulated wind healing (`0.48×` damp -> `1.60×` flooded), lateral capillary moisture diffusion, and shallow-water wave-crest breaking dissipation + shoreline run-up moisture absorption while retaining `DOOM` VRCS `Dormant0x0` wave retirement (`continuum_field.rs` `8/8` PASS).
  - Upgraded `water.wesl` (`<= 3` taps, `0` extra taps) with pure-WGSL `chromatic_water_caustics` (RGB-dispersed Voronoi + wave-interference caustic lattice attenuated by Beer–Lambert transmittance on natural beds and delicately on `is_pool` submerged floors), multi-scale `cellular_bubble_foam`, and thin-water backwash meniscus grazing sheen.
- **Wave 16 Verification (`G3`, `T0`–`T2` QA & Tier 3 RTX 4090 Proof):**
  - Added `g3_wave16_fab_remediation_evafrise_foliage_and_ubiq_physics_live_wiring` (`11/11` `G1`–`G8` + Wave 14–16 `G3`), verified **`24/24` `python tools/sl_pipeline.py qa --tier 2 --out-dir local/qa_wave16`** PASS (`0` Clippy warnings, `29/29` `art_baker`, `44/44` Wave 16 `bevy_client` unit suites, `148/148` Unified Critic, `--release` roofline guards PASS), and captured + visually inspected native RTX 4090 Vulkan Plates B/C/D/M/W/F + `240`-frame `30 fps` `AVX-512VBMI` Courtyard MP4 (`0` black frames, `peak = -6.00 dBFS`, `0` clipped samples).

### Wave 15 — `P25`–`P29` UE Fab Realism, Embodied Locomotion (`A33`–`A36`), Common-Sense/Road/Passage Planning & Consolidated 4-Tier QA Pipeline (verified on `wave15-realism-fab-qa` & RTX 4090)

- **`P25` Epic Games UE Fab 9-Dimension Asset Taxonomy & Playable-Distance Visual Craft (`crates/art_baker/src/material_ontology.rs`, `tools/validate_asset_library.py`, `crates/bevy_client/src/assembly_view/{third_places.rs,civic.rs,facade.rs,non_grid.rs}`, `assets/shaders/{water.wesl,parallax_city_facade.wesl}`, `crates/bevy_client/src/{character_registry.rs,character_cast.rs,explorer_figure.rs}`):**
  - Adopted all 9 official UE Fab terminological dimensions (`FabQualityTier` `Raw/High/Medium/Low`, `FabAssetType`, `FabCollisionKind` `UBX_/UCP_/UCX_`, `FabTexelDensityBand`, `FabSurfaceMetadata`) in `art_baker` (`26/26` PASS) and `tools/validate_asset_library.py --fab-audit` (`613/613` GLBs, `0` errors across all 8 CI gates + 9 Fab dimensions: `FAB-TIER 613/0/0`, `FAB-PBR 500/113/0`, `FAB-TEXEL 513/100/0` median `7.71 px/cm`, `FAB-UV 556/57/0` `0` degen `1.06×` stretch, `FAB-GEO 608/5/0` `0` flipped/floating, `FAB-LOD 195/418/0` `23` chains `1,100,111` tris, `FAB-COL 43/570/0` `0` AABB err, `FAB-RIG 613/0/0`, `FAB-META 8/605/0`).
  - Eliminated courtyard foreground terracotta apron z-fighting via 4 mathematically disjoint concentric octagonal masonry rings + 2D SAT unit test (`third_places.rs`), upgraded `PoolWater` (`water.wesl`, `G4 <= 3` taps, `0` extra taps in `is_pool`) to dark architectural mirror Fresnel reflections with `0.18 m` capillary wet-stone collars, 16 chamfered coping bevels, and contact AO plinth skirts; upgraded island trees (`civic.rs`) to 7-point curved trunks with feathery layered ovate leaf/sakura rosettes (zero faceted polyhedra) and multi-floret cruciform hydrangeas.
  - Upgraded courtyard/urban building facades (`non_grid.rs`, `facade.rs`, `parallax_city_facade.wesl`) with `16–22 cm` recessed reveals, projecting stone sills, mullions/transoms, and warm interior parallax; added procedural 5-weave OpenPBR garment maps + tailoring seam AO + anisotropic hair (`character_registry.rs`, `character_cast.rs`), AND fixed inverted upper-torso triangle winding on outer coats (`smooth_cc0_outer_coat_mesh` in `explorer_figure.rs`), eliminating daytime color split and nocturnal chest blackout across day & night RTX 4090 captures.
- **`P26` Embodied Locomotion & Micro-Choreography (`A33`–`A36`) (`crates/sandbox_world/src/{biomech_v12.rs,animation_critic.rs,frontier_critic_engine.rs}`, `crates/bevy_client/src/{unified_motion.rs,character_gaze.rs}`, `crates/bevy_client/tests/gate1_v52_acceptance.rs`):**
  - Added live-wired `evaluate_terrain_foot_plant` (2-bone knee-pole IK across `2.0%` road crown, `15 cm` curbs, `<= 8.33%` ADA curb-cuts, `17.5 cm` stair risers + sub-frame heel-strike/toe-off triggers), `compute_narrow_passage_shoulder_yaw` (`±14–22°` C2-quintic turn-in), `evaluate_crosswalk_curb_scan` (eye-lead look-left-right saccades in `character_gaze.rs`), `compute_locomotion_dynamics_overlay` (accel lean, stop settle, wind-angled umbrella tilt), and `evaluate_quintic_transition_jerk`, expanding `animation_critic` to **`36/36` (`A1`–`A36`)** (`A33=99.0`, `A34=98.8`, `A35=98.6`, `A36=98.7`) and Unified Master Critic to **`148/148`**.
- **`P27` Common-Sense Domain SLISP01, Civil Road Cross-Sections & Continuous `PassageTopologyAudit` (`crates/sandbox_world/src/{survival_lisp.rs,axiomatic_ontology.rs}`, `crates/worldgen/src/regional/{urban_v3_ribbons.rs,passage_audit.rs}`):**
  - Extended `#![forbid(unsafe_code)]` `SLISP01` with `(defprogram-adjacency ...)` (`10` canonical hospital/hotel/industrial/shop/civic rules) and `(defcommonsense-rule ...)` (`5` weather/night/cargo/crowd rules, zero-alloc `evaluate_commonsense_bias`), coupled to `CausalFailureCode`, `CausalPlanFailureReceipt`, and `BuildingProgramGraph` Dijkstra + vestibule audits in `axiomatic_ontology.rs`.
  - Upgraded `urban_v3_ribbons.rs` with `2.0%` parabolic road crown (`crown_offset_at_lateral`), paired `<= 8.33%` `TactileCurbCut`s, `StormDrainGrate`s, `BusBayPullout`s, and strict `ped_through_zone_m >= 1.80 m` (`0` furniture intrusions across `3,952 / 4,047` items on Seeds `42 / 573114`), plus `#![forbid(unsafe_code)]` 5-link exterior↔interior `PassageTopologyAudit` (`100%` pass across Seeds `42 / 573114 / 99173` × 5 families + `7` synthetic defect traps, `0 cm` datum drift).
- **`P28` + `P29` Consolidated High-Perf Workflow Pipeline & 4-Tier QA Pyramid (`tools/sl_pipeline.py`, `tools/dev.ps1`, `crates/bevy_client/src/life_sim_hud.rs`, `crates/bevy_client/tests/{qa_tier1_consolidated_gates.rs,advanced_critic_gates_g1_g8.rs}`, `crates/sandbox_world/tests/qa_tier2_polyglot_roofline.rs`):**
  - Unified build/bake/verify/bench/capture/qa/cleanup into stdlib-only `tools/sl_pipeline.py` (pure-Python `BLAKE3` incremental cache, `E:\Dev\sl_target` / `E:\Dev\sl_tmp` auto-routing, `16C/32T` parallel scaling, `qa_report.json` + `qa_scorecard.html`), fixed `life_sim_hud` live resident inspector (`9/9` PASS), added `T1` (`18/18` `QA_T1_METRIC`) + `T2` `--release` polyglot/TN roofline guards + `g3_wave15_realism_fab_and_qa_live_wiring` (`10/10` `G1`–`G8`), and verified **`24/24` `sl_pipeline.py qa --tier 2`** steps PASS + Tier 3 live RTX 4090 Plates B–E & `30 fps` `AVX-512VBMI` MP4 (`240/240` frames, `0` black frames, `0` clipped audio).

### Wave 14 — `P24` 4-Language Polyglot (`Lisp -> Rust -> Zen AVX-512 ASM` + Optional `Fortran 2018`) & Tensor Network Acceleration (verified on `wave14-p24-polyglot-zen` & RTX 4090)

- **`P24.1` In-Crate `AVX-512VBMI` / `AVX2` Frame Compactor (`crates/bevy_client/src/native_movie/simd.rs`, `build.rs`):** Replaced external `w64devkit`/`gcc.exe` build-script compilation with safe-gated in-crate `global_asm!` `vpermb` + `{k1}` exact 48B opmask stores (`129.12 GB/s`, `0.070 ms/frame`, `7.63×` vs scalar, `0`-bit exact `0..=127` & `1440×900` canary-guarded).
- **`P24.2` + `P24.4b` `AVX-512F` 16-Ray Acoustics & `4,096`-Slot `SimEventWheel` (`crates/sandbox_world/src/{acoustics_simd.rs,acoustics_3d.rs,tiers.rs}`):** Wired 16-ray SoA packet leaf (`0.844–0.884 µs`, `23.96–24.76×` speedup) into `#![forbid(unsafe_code)]` `acoustics_3d.rs` and drop-in `4,096`-slot Hashed Timing Wheel `SimEventWheel` (`2.623 ms` 50k drain, `1.71×` vs `BinaryHeap`, `8/8` `save_unification_v54` round-trip).
- **`P24.3` Homoiconic `SLISP01` Compiler + `AVX-512F` Policy Lowering (`crates/sandbox_world/src/{survival_lisp.rs,policy_simd.rs}`):** Added `#![forbid(unsafe_code)]` `SLISP01` (`defmacro`, `defdistrict`, `defmaterial`, `deftransfer`, `defpolicy`, `defttn-coupling`, `defttn-regime-prior`, `12/12` sandbox attack rejections, CSE bytecode VM) lowering into `policy_simd.rs` (`14.07–22.0 µs` for `102,400` residents, `150.6×` vs VM / `20.4×` vs portable Rust).
- **`P24.4a` + `P24.5` `F16C` / Optional `Fortran 2018` Radiosity Bridge & TN Polyglot (`crates/art_baker/src/{f16c_simd.rs,fortran_gi.rs,tensor_field.rs}`, `crates/art_baker/fortran/afterlight_radiosity.f90`, `crates/bevy_client/src/{smooth_gi_tt.rs,smooth_gi_tt_simd.rs}`, `crates/sandbox_world/src/{tensor_network.rs,ttn_simd.rs}`):** Added `F16C` `vcvtph2ps` (`65,536/65,536` `0`-bit exact), optional `LoadLibraryA`/`dlopen` Fortran 2018 `.dll` radiosity bridge (`gfortran 13.2.0` `4.44e-16` parity, bit-identical default Rust fallback, `SLGI01` `0.000e0` diff), `42 -> 6` FMA `7×` algebraic `SLGI01` pre-contraction + 16-ZMM `AVX-512F` `16×16` grid, and 16-lane `AVX2+FMA` `HybridRingTtn` (`135.8–137.7 µs` 15k steps, `2.97×`, `5.55e-17` parity), gated by `g3_wave14_p24_polyglot_and_tn_live_wiring`.

### Wave 13 — `P23` Empirically Proven Tensor-Network & Wire-Cost Integration (`3/3` Live Wired, Verified on Rust `--release` & RTX 4090)

- **Proven Win #1 — Exact `ChristallerTtn` + `HybridRingTtn` Regional Ecology (`crates/sandbox_world/src/tensor_network.rs`, `farcamp_wave.rs`, `lib.rs`, `#![forbid(unsafe_code)]`, zero flat 1D MPS):**
  - Implemented deterministic log-domain exact belief/tensor contraction over the `420`-settlement Christaller hierarchy (`1 Metro -> 16 Regional -> 108 Town -> 295 Village`) plus exact $4\times 4$ ring transfer-matrix contraction over the 16 cross-tree regional trade/river shortcut edges, with `BLAKE3` state digest and `serde` round-trip.
  - Wired live into `FarcampWaveField` and `Sandbox::ensure_farcamp_wave()` (folding/unfolding wilderness chunks injects ecological regimes into the nearest settlement node, propagates exact conditional posteriors to regional neighbors, modulates `P21` inverse-CDF arrival clocks, and enforces `checked_conservation_balance` with error `2.22e-16`).
  - Measured Rust `--release`: `N=10` tree `max_l1 = 4.441e-16` / `mean_l1 = 2.143e-16` (`1.94×10¹⁵×` vs independent marginals, `logZ_err <= 3.553e-15`), `N=10` loopy wheel (+3 shortcuts) `HybridRingTtn` `max_l1 = 5.829e-16` (vs `0.494` tree-only), `N=420` `ChristallerTtn` = `111.94 KB` / `tree_full = 33.73 µs` / `tree_path = 26.62 µs`, `HybridRingTtn` = `114.95 KB` / `hybrid_full = 39.74 µs` (`11.1×` faster than NumPy) / `hybrid_path = 41.88 µs`.
- **Proven Win #2 — `TT-SVD` ($\chi = 6$) `SmoothGiTensorTrain` & `SLGI01` Codec (`crates/art_baker/src/tensor_field.rs`, `crates/bevy_client/src/smooth_gi_tt.rs`, `lighting_cycle.rs`, `#![forbid(unsafe_code)]`, strictly excluding direct shadows & OpenPBR):**
  - Implemented self-contained safe IEEE-754 `f16` codec, cyclic Jacobi SVD, 4-mode `TT-SVD` ($\chi = 6$, ranks `[1, 6, 6, 4, 1]`) compressing `16×16×24×4` (`48.0 KB` dense `f16`) smooth sky-diffuse + urban canyon bounce GI into **`2,596 B` `SLGI01` + `BLAKE3`** (**`18.93×`** container / **`19.44×`** raw `f16` payload), with frame-amortized temporal contraction costing **`42` FMAs**, `0` extra GPU texture taps, and `0` steady-state heap allocations.
  - Measured Rust `--release` (bit-identical `art_baker == bevy_client` `BLAKE3`): Seed `573114` `rmse = 0.2380%`, `psnr = 52.47 dB` (`2f9be0d47f793005`); Seed `42` `rmse = 0.2052%`, `psnr = 53.76 dB` (`bf8dc0904ebf74c7`).
  - Wired live via `SmoothGiTensorTrainResource` in `lighting_cycle.rs`, verified live on RTX 4090 (`1440×900`, `0` GPU errors): **Plate B** Courtyard 3D crop `mean 42.36 -> 44.58` (`+2.22`), `DR 103.30 -> 105.81` (`+2.51`), `Blk% 36.92% -> 35.75%` (`-1.17 pp`), `LapV 567.3 -> 584.4` (`+17.1`), `R-B +1.22` warmer bounce; **Plate D** Night `21:14` `mean 47.20 -> 47.55` (`+0.35`), `p50 28.41 -> 29.49` (`+1.08`), `Blk% 31.40% -> 31.12%` (`-0.28 pp`), `LapV 195.5 -> 196.7`, zero fog washout (`Wht% 0.08%`).
- **Proven Win #3 — `P7` Euclidean Wire-Cost (`Compact-KL`) Commute Shards & `3/3` Live-Wiring Gate (`crates/sandbox_world/src/county_shards.rs`, `pseudo_survey.rs`, `frontier_critic_engine.rs`):**
  - Implemented exact 2D Cauchy convex-hull mean-width (`convex_hull_mean_width_2d`), balanced `Compact-KL` partitioner (`optimize_commute_wire_cost_shards`), `CountyShardedAgentStore::{assign_shard_via_wire_cost_plan, new_seeded_with_wire_cost_plan, rebalance_via_wire_cost_plan}` preserving `102,400`-resident `SLSHRD01` Merkle & funds invariants, and read-only `PseudoSurveyDataset::optimize_p7_commute_shards` keeping `SLSURV01` signatures (`0xf67a477a8b0ba43b` / `0x96bf0b746f3149b9`) and `12/12` Balanced calibration bit-identical.
  - Measured Rust `--release` (`16×16` -> `16` balanced shards, floor `61.12`): **Seed `42`** cut `70.50%` (Row) / `51.06%` (Morton) -> **`12.18%`** (**`4.19×`** vs Morton, `mw = 63.76 = 1.043×` floor, `opt = 0.658 ms`); **Seed `573114`** cut `72.46%` (Row) / `35.71%` (Morton) -> **`13.07%`** (**`2.73×`** vs Morton, `mw = 65.02 = 1.064×` floor, `opt = 0.355 ms`).
  - Enforced **`3/3`** live callers in `audit_wave13_p23_live_wiring` (`frontier_critic_engine.rs`), verified `0` Clippy warnings across `art_baker`, `worldgen`, `sandbox_world`, `bevy_client`, `cargo fmt --check`, `validate_asset_library.py` (`613/613`), `ci_dual_gpu_visual_diff.py --self-test`, all `--release` test suites (`art_baker` `17/17`, `sandbox_world` `tensor_network 5/5`, `farcamp_wave 9/9`, `county_shards 5/5`, `pseudo_survey 5/5`, `xar_contracts 5/5`, `frontier_critic_engine 9/9` `144/144`, `completion_metrics 4/4` `94.1% net`, `wave8_sota_gaps 3/3`, `bevy_client` `smooth_gi_tt 2/2`, `lighting_cycle 13/13`, `surfaces 15/15`, `quality 2/2`, `gate1_m4_checks 6/6`, `headless_plugins 12/12`, `G1`–`G8` `8/8`), and rendered `chart_w13_p23_rust_benchmarks.png` + RTX 4090 `w13_plate_b.png` / `w13_plate_d.png` (`local/evidence/w13_p23/`).

### Wave 12 — Recursive SOTA Visual Challenge (`Iter 0 -> Iter 1 -> Iter 2`), `Plan` Cutaway, Unburied Reflecting Basin & RTX 4090 Showcase Reels (verified)

- **Cutaways, top-down `Plan` view, `v400` Apartments & tavern craft (`occlusion.rs`, `foreground.rs`, `facade.rs`, `non_grid.rs`, `chunk.rs`, `cellar.rs`, `interior_light/visibility.rs`, `interior_visibility.wesl`, `camera_lens.rs`, `hud.rs`):**
  - Preserved active `BuildingPlan` floors across `non_grid_towns`/`megaprojects`/`pcg_v2` filters (`preserved_active_legacy_id`, `grounded_legacy_pad_y` wired through `cellar::parcel_pad_y`, `lib.rs::explorer_position`, and `crowd.rs`), unburying Seed 42 `--visit apartment` Floor +3 (`+41.37 m` hillside) alongside `v400` `NonGridShellPiece` ray-cutaway occlusion (`LapV 624.7 -> 925.6`).
  - Added top-down orthographic `--camera-mode plan` + physical solar `sunlight_hours_day` HUD readout (`131.5 m² · 8.0 h · morning & afternoon`), sleek LINDEN translucent editorial HUD chrome, ultra-matte charcoal wall poché (`Surface::CinemaCloth`), dressed-limestone/cobble tavern apron (`emit_rotated_patio_apron`), and zero-leak `RotatedFocalMask` LINDEN cool-slate focal surround (`Plate A` `R-B split: +15.4 -> +25.6 -> +50.1`).
- **Green Microdistrict reflecting basin, botanical craft & zero-sink/zero-clip actors (`third_places.rs`, `civic.rs`, `outdoors.rs`, `character_cast.rs`):**
  - Replaced the flat fountain & unsubdivided `16×16` plaza slab with a `1 m` DEM-conforming subdivided `CivicPlaza` deck (`r < 2.60 m` basin cutout + 8-segment `Terrazzo` promenade ring) matching per-vertex draped `48×48` `CivicPlazaFlagstones2K`, completely unburying the octagonal `PoolWater` reflecting basin (`22.9 cm` depth), dark brushed-graphite coping, terracotta promenade rings, floating golden leaves, 16 blackened-steel warm-amber path bollards, slender multi-stemmed linden/cherry tree islands (`emit_blossom_canopy_tree`), and cascading true-hue hydrangea domes (`Plate B` `LapV: 171.0 -> 186.2 -> 567.3`, `3.05×` vs `Iter 1`).
  - Unified outdoor plaza grounding (`resolve_plaza_grounded_y_from_sample`) for 100% shoe-sole-flush pedestrian contact (`0` shin sinking across Plates B & C) and eliminated seated-sweater lumbar/hip and rain-slicker hem garment clipping (`+24 mm` seated lumbar offset, `0.68 m / 0.38 m` plane-clipped inward-tucked hems, OGC hem-pin sanitization).
- **Nocturnal streetlamps, fog-free ArchViz shadowed interiors & wet/pool shaders (`lighting_cycle.rs`, `interior_light.rs`, `quality.rs`, `surfaces.rs`, `patchy_wetness.wesl`, `water.wesl`):**
  - Calibrated `21:14` night (`EV 7.05`, Overcast `7.60`, midnight sky `[0.08, 0.12, 0.22]`, curbside `P17` NEE-AT residential/alley streetlamps) reversing `Iter 0` `71%` crush & `Iter 1` twilight washout (`DR 48.0 -> 119.9`, `p50 0.0 -> 28.4`, `R-B split -20.8 -> +27.0`, `LapV 75.1 -> 195.5`).
  - Zeroed `DistanceFog` & `VolumetricFog` inside `enclosed_archviz_indoor` (`is_viewer_or_camera_indoors`), ranked shadowed `~2700K` tavern pendants (`58k lm`, `shadow_maps_enabled: true`) around the active lens, and calibrated `EV 7.70..8.05` + `95..135` bounce (`Plate E` `DR 83.2 -> 144.3`, `R-B split +1.3 -> +93.6`, crisp table-leg shadows on Persian rug & parquet).
  - Eliminated flagstone shadow moiré (`shadow_normal_bias 0.45 -> 0.76`, `shadow_depth_bias 0.015 -> 0.022`, `4096` map, `CAS 0.28`), guarded `patchy_wetness.wesl` globals out of `PREPASS_PIPELINE` for Vulkan Deferred SSR, and deepened porous wet masonry vs `0.018`-roughness puddle mirrors (`Plate C` `LapV 266.3 -> 754.6`, `DR 88.7 -> 126.6`).
- **Root verification & live RTX 4090 `Iter 0 -> 1 -> 2` evidence (`local/evidence/w12_challenge/iter2/`):**
  - Verified `0` Clippy warnings across `art_baker`, `worldgen`, `sandbox_world`, `bevy_client` (`--lib --bins --tests -- -D warnings`), `cargo fmt --check`, `validate_asset_library.py` (`613/613` full PBR, `0` errors), `ci_dual_gpu_visual_diff.py --self-test`, targeted `bevy_client` Wave 12 lib tests (`249/249` incl. `18/18` `hud::`), `gate1_m4_checks` (`6/6`), `headless_plugins` (`12/12`, `0` schedule ambiguities), and `G1`–`G8` (`8/8`).
  - Captured and visually inspected all `7` `1440×900` RTX 4090 `Iter 2` challenge plates (`iter2_plate_{a..e}.png`, `iter2_plate_a_plan.png`, `iter2_plate_a_apt_iso.png`, `0` GPU validation errors; 5-axis composite rubric **`3.18 -> 3.89 -> 7.06 / 10.0`**, `+3.88`), `2` continuous `1440×900` `30 fps` H.264 + `48 kHz` stereo ALAC walkthrough reels (`wave12_courtyard_reflecting_basin.mp4` `14.40 s` / `432` frames, `wave12_tavern_archviz_shadows.mp4` `14.70 s` / `441` frames; `0` black frames, `0` clipped audio samples), and `chart_w12_recursive_challenge.png` (`1600×960`, `200 DPI`).

### Wave 11 — `P2` Visual Polish, Honest Closed-Loop `P19` Facility Calibration (`12/12` Balanced) & RTX 4090 `30 fps` Showcase Reels (verified)

- **Residual `P2` visual polish & nocturnal movie gating (`parking.rs`, `character_cast.rs`, `non_grid.rs`, `native_movie.rs`):**
  - Lowered `local_driver_seat(DrivenVisualKind::Car)` (`y = 0.11 -> -0.11`) clearing interior roof soffit by `>= 0.065 m` (`0` exterior hair poke-through), fixed rear tail-lamp housing flush symmetry (`fix_sedan_taillamp_mesh`), and tuned dark-smoke rear automotive glass (`polish_sedan_dark_glass_material`, `0` new untextured `StandardMaterial`s).
  - Lifted held rain umbrellas (`+0.21 m` canopy rim clearance, `~7.6° <= 12°` upright forward tilt via live `R_Hand` bone-chain compensation in `compute_upright_umbrella_hand_local_rot`), unified outdoor plaza walker grounding (`resolve_outdoor_actor_grounded_y`), and sculpted homestead winter footpath snowbanks into 5-station crowned/beveled terrain-grounded trapezoidal drift ridges (`emit_beveled_snowbank_berm`, `Surface::UpperLimewash`).
  - Calibrated `native_movie::is_settled_scene_frame_with_stride` (`dead_black <= 68%` when `non_trivial >= 25%`, `max_luma >= 12`, `span >= 18`) so `D8` dark-twilight night streets with warm `P17` doorway sconces record cleanly without rejecting nocturnal shadows while still blocking pitch-black/flat startup frames.
- **Honest closed-loop `P19` facility calibration across `420` settlements (`survey_facilities.rs`, `zoning.rs`, `regional.rs`, `pseudo_survey.rs`, `sandbox_world/src/lib.rs`):**
  - Added lazy `OnceLock<SurveyCalibratedFacilityAtlas>` gated strictly on `features.pcg_v2` (empty on frozen `v215`, `0.000 ms` cold boot, `SLREGN04` untouched), consuming `settlement_survey_density_budget` to place dry-ground non-overlapping clinics, schools/reading rooms, taverns/cafes/village inns, transit/freight depots, mid-rise apartments, grocers, civic plazas, and workshops with thin `FloorEdge` walls, universal restrooms, and domain fixtures, wired into `populate_regional_living_world`.
  - Kept UN/WHO `solve_facility_quotas` demand ratios 100% bit-identical (`Seed 42 sig=0xf67a477a8b0ba43b`, `Seed 573114 sig=0x96bf0b746f3149b9`, zero target gaming); lifted **Seed `42`** from Wave 5C `0.494` (`1/12` Balanced, `11` recs) -> Wave 10 `0.696` (`5/12`, `7` recs) -> **Wave 11 `0.940`** (`spatial=0.885`, `hier=1.000`, **`12/12` Balanced**, `0` recs, `eval=21.68 ms`) and **Seed `573114`** from `0.520` (`1/12`, `11` recs) -> `0.672` (`5/12`, `7` recs) -> **Wave 11 `0.921`** (`spatial=0.831`, `hier=1.000`, **`12/12` Balanced**, `0` recs, `eval=16.89 ms`).
- **Root integration gates & live RTX 4090 showcase evidence (`local/evidence/w11_showcase/`):**
  - Verified `0` Clippy warnings across `art_baker`, `worldgen`, `sandbox_world`, `bevy_client` (`--lib --bins --tests -- -D warnings`), `cargo fmt --check`, `validate_asset_library.py` (`613/613` full PBR, `41` ontology families, `0` errors), `ci_dual_gpu_visual_diff.py --self-test`, `worldgen --lib region` (`142/142`), `sandbox_world` (`pseudo_survey` `4/4`, `farcamp_wave` `8/8`, `completion_metrics` `4/4` `OVERALL=94.1% net`, `frontier_critic_engine` `8/8` `144/144` Master Critic, `wave8_sota_gaps` `3/3`, `wave7_parity_nav_sku_fx` `3/3`), and `bevy_client` (`parking` `9/9`, `character_cast` `117/117`, `non_grid` `17/17`, `native_movie` `24/24`, `G1`–`G8` `8/8`).
  - Captured and visually inspected `3` `1440×900` RTX 4090 polish screenshots (`shot_w11_01_rainy_umbrellas.png`, `shot_w11_02_sedan_headroom.png`, `shot_w11_03_winter_snowbanks.png`), `4` continuous `1440×900` `30 fps` H.264 + `48 kHz` stereo ALAC walkthroughs (`wave11_rainy_plaza_umbrellas.mp4` `17.63 s`, `wave11_night_sconces_nee_at.mp4` `17.63 s`, `wave11_tavern_archviz_dining.mp4` `16.23 s`, `wave11_sedan_drive_archviz.mp4` `13.43 s`; `0` pitch-black frames across `1,948` decoded frames, `0` clipped audio samples), and `chart_w11_p19_calibration_progression.png` (`1600×960`, `200 DPI`).

### Wave 10 — Full-Stack Defect Remediation (`D1`–`D16`), Live `P15`/`P17`/`P19`/`P21` Wiring & RTX 4090 Before/After Visual Proof (verified)

- **Architecture, terrain & ArchViz interior grounding (`D1`, `D4`, `D15`; `non_grid.rs`, `chunk.rs`, `outdoors.rs`, `explorer_figure.rs`, `coat_cloth.rs`, `distant_lod.rs`):**
  - Eliminated detached floating sky slabs, unsupported diagonal overpass ramps, unskirted floating concrete porch slabs, and inter-storey horizontal wall seam cracks across Ring-1 (`non_grid.rs`/`chunk.rs` grounded skirts to `min_corner_ground_y - 0.35 m`, `+0.02 m` wall band overlaps, subdivided terrain-conforming roads/rails/snow yards) and Ring-2 (`distant_lod.rs` per-segment `excluded_set` clipping and 4-corner terrain sampling).
  - Split `OakAndBrassTavern`, all 5 `RotatedInteriorArchetype`s, and `CivicInterior` into dual-mode `RotatedInteriorCutaway` (ISO) and `RotatedInteriorArchViz` (full-height plastered walls, oak wainscoting, mullioned `FacadeGlass` windows, plank ceiling/roof, warm brass sconces/pendants, 4-legged walnut chairs clearing seated diners without clipping), smoothed CC0 outer-coat cuff/waist seams, jittered Civic Commons plaza shrubs, and upgraded streetlamp heads to framed translucent lanterns.
- **Vehicles, megaprojects & `v400` `--visit` preset promotion (`D2`, `D3`, `D12`; `lib.rs`, `visit_region.rs`, `parking.rs`, `megaprojects.rs`):**
  - Grounded driven ArchViz sedans onto flat `v400` non-grid arterials with 4-wheel slope contact, closed exterior rendering, driver visibility, and terrain-clearing chase camera; re-sited `StartSite::CableBridge` onto the open pedestrian promenade clear of all pylon/abutment AABBs looking along the stay-cable span; promoted all modern `--visit` presets consistently to `ATLAS v400` while honoring explicit `--world-version`/`--hour`/`--weather` overrides; added rainy plaza umbrella crowds (`WetPuddles`) and `-2°C` `08:30` rural winter homestead siting (`WinterSnow`).
- **Frame-1 weather rendering, winter snow, `--observe` readiness & runtime warnings (`D5`, `D6`, `D7`, `D13`; `continuum_field.rs`, `surfaces.rs`, `third_places.rs`, `site_observation.rs`, `gameplay.rs`, `climate.rs`, `cellar_winter_arch_v53.rs`):**
  - Initialized `live.surfaces.extended` before Frame-1 `SimSet::Stream` and upgraded dry ArchViz 2K flagstone/cobble overlays in-place so Frame-1 `Rain` plazas render glossy puddles immediately; replaced the flat cyan fountain quad with an octagonal `Surface::PoolWater` Beer–Lambert disc + dressed-stone PBR masonry; calibrated winter lake-moderation cold-snap temperatures and `alpine-neve-snow` snowpack; gated `--observe` `01-arrival.png` on `PipelineCache` + non-HUD 3D scene center convergence (zero blank skyboxes or decapitated avatars across 6/6 captures); removed the redundant `SimClockTailSet` schedule hierarchy edge (`0` schedule warnings in `run.log`).
- **Live `P15` + `P17` GPU & night lighting (`D8`, `D9`; `lighting_cycle.rs`, `city_block_indirect.rs`, `distant_lod.rs`, `assets/shaders/gpu_indirect_facade_vs2.wesl`):**
  - Calibrated `20:00–05:00` night atmosphere/fog (`21:14` `mean_luma`: `92.3 -> 36.37`, `std_luma = 46.59`) so warm doorway sconces and lit windows pop; wired live `AdaptiveLightTree::to_shader_buffer()`, `sample_nee_at_light()`, shadowed hero lamp pool, NEE-AT `smooth_gain` preservation, camera-move re-selection, and bit-32 `pack_point_light_id`; wired live `build_culled_gpu_instance_shader_buffer()` SSBO upload, real active camera `Projection` FOV/aspect, smooth atmospheric horizon fade, `gpu_indirect_facade_vs2.wesl` instance placement, and live `PackedHorizonArena::sync_to_shader_buffer()` + `evict_outside_radius()`.
- **`P19` stratified survey, live `P21` `FarcampWaveField`, cache safety, `G3` & `reports/INDEX.md` (`D10`, `D11`, `D14`, `D15-G3`, `D16`; `pseudo_survey.rs`, `farcamp_wave.rs`, `sandbox_world/src/lib.rs`, `frontier_critic_engine.rs`, `worldgen/src/region.rs`, `worldgen/src/regional.rs`, `reports/INDEX.md`):**
  - Replaced CBD-only `P19` survey sampling with stratified concentric rings + `v400` `non_grid_towns` counting (`Seed 42 fit: 0.494 -> 0.696`, `ResidentialDwelling: 0.0014x -> 1.166x Balanced`, `eval = 14.18 ms`; `Seed 573114 fit: 0.520 -> 0.672`, `ResidentialDwelling: 1.087x Balanced`, `eval = 10.06 ms`) and wired active upstream `settlement_survey_priors` density steering.
  - Auto-initialized `P21` `FarcampWaveField` on live regional `Sandbox` creation with real chunk wilderness fold inputs, periodic closed-form + entangled border-migration cadence, consuming `&mut self` unfold (zero double-counting), and walkable spawn validation; fixed concurrent same-seed atlas cache writes (`bin.tmp.<pid>.<seq>.<tid>`); enforced all `4/4` Wave 10 live callers in `audit_wave10_p15_p17_p21_live_wiring`; added truthful `reports/INDEX.md` lifting `T8` from `90.0% raw / 80.5% net` to `97.5% raw / 88.0% net` and `OVERALL` to `99.1% raw / 5.0% gap / 94.1% net` (`milestone=v54`).
- **Root verification & live RTX 4090 evidence (`local/evidence/w10_after/` vs `local/evidence/w10_audit/`):**
  - Verified `0` Clippy warnings across `art_baker`, `worldgen`, `sandbox_world`, `bevy_client` (`--lib --bins --tests -- -D warnings`), `cargo fmt --check`, `validate_asset_library.py` (`613/613` full PBR, `41` ontology families, `0` errors), `ci_dual_gpu_visual_diff.py --self-test`, `G1`–`G8` (`8/8`), `worldgen` (`143` tests), `sandbox_world` (`farcamp_wave` `8/8`, `pseudo_survey` `4/4`, `xar_contracts` `5/5`, `frontier_critic_engine` `8/8` incl. `4/4` Wave 10 G3 live wiring, `completion_metrics` `4/4`, `wave8_sota_gaps` `3/3`, `wave7_parity_nav_sku_fx` `3/3`), `bevy_client` (`86` targeted + `G1`–`G8` tests), and visual before/after inspection of all 12 RTX 4090 `1440×900` captures (`01_rainy_plaza`..`06_winter_snow`, `01-arrival` + `02-later`).

### Wave 5C Part 1 (`P19` + `P20`) — UN-guided ontological pseudo-survey generator, BSC `Xar<T>` arenas & Rattle-style contracts (active)

- **`P19` UN-guided ontological pseudo-survey & pre-PCG macro-equilibrium engine (`crates/sandbox_world/src/pseudo_survey.rs`, `#![forbid(unsafe_code)]`):**
  - Added `PseudoSurveyParams` and `OntologicalSurveySynthesizer::synthesize` / `try_synthesize` (`< 0.25 ms`, deterministic 64-bit `BLAKE3` `SLSURV01` signature + verbatim JSON round-trip) coupling demographics, 12-section `ISIC Rev.4` workforce shares, exact `24.0000 h` `ICATUS 2016` time conservation (`A04`), `COICOP 01..13` regional spend & 5-tier `WCO HS` Leontief supply tonnage (`A01`), and 12-family `FacilityQuotaSpec` quotas (counts, `m^2`, capacities, storey histograms, 15-minute walksheds).
  - Projects regional demand onto a `16 × 16` `SurveyGridField` backed by `Xar<SurveyMacroCell>` via Alonso–Muth–Mills bid-rent + Christaller `K=4` central places (`T1`–`T6`) with doubly-constrained gravity `commute_od_flows`, live `axiomatic_ontology` `A01`–`A08` audits, and closed-loop `evaluate_survey_vs_realized_pcg(&PseudoSurveyDataset, &RegionalWorld) -> SurveyRealizationReport` verified live against `v300` Seeds `42` and `573114`.
- **`P20` BSC `Xar<T>` zero-realloc exponential slab arrays & Rattle-style executable contracts (`crates/sandbox_world/src/xar_contracts.rs`, `#![forbid(unsafe_code)]`):**
  - Added `Xar<T>` (32-slot exponential slab table `BASE = 16, 16, 32, 64, ...`, `O(1)` `leading_zeros` index resolution, zero element `memcpy` on growth, permanent per-slab pointer stability, `serde` round-trip) and overflow-safe conservation/contract gates (`ContractViolation`, `ContractAuditReport`, `verify_requires`, `verify_ensures`, `verify_finite_range`, `checked_conservation_balance`, `checked_partition_sum`, `checked_budget_sum_u64`, `wrapping_hash_mix64`, `wrapping_hash_combine64`, `wrapping_mod_add_u8`).

### Wave 5B — VRCS `512²` wave retirement, spectral water & OpenPBR wet-porosity/HDR, `SLSHRD01` Merkle migration, `<= 6`-room BFS acoustics & Truth Tracks (`P6`, `P7`, `P8`, `P16`, `P18`)

- **`P16` CPU + GPU Variable-Rate Compute Shader (VRCS) wave retirement & `512 × 512 @ 0.25 m` Ring-1 continuum (`crates/sandbox_world/src/physics_kinetics.rs`, `assets/shaders/ring1_continuum.wesl`, `crates/bevy_client/src/assembly_view/continuum_field.rs`):**
  - Added `ContinuumTileClass` (`Dormant0x0`/`Healing2x2`/`Active1x1`), `classify_vrcs_tiles_8x8`, `vrcs_retired_tile_fraction`, `ToroidalContinuumField::high_res_512()` (`128 × 128 m`, `0` scroll heap reallocs), and `step_vrcs_classified` (`< 1.5%` divergence vs uniform stepping across `30 / 60 / 144 Hz` while retiring `>= 75%` of quiescent tiles).
  - Wired `@binding(4) tile_rates` and a `var<workgroup>` `continuum_classify_vrcs_tiles` shared-reduction pass into `ring1_continuum.wesl` and `Ring1ContinuumPipelines` (`3`-pass compute dispatch with early wave retirement and `0` per-frame asset allocations).
- **`P18` OpenPBR wet-porosity/sheen ontology, Beer–Lambert spectral water, wet cloth & display-referred HDR (`crates/art_baker/src/material_ontology.rs`, `assets/shaders/water.wesl`, `assets/shaders/ogc_cloth_xpbd.wesl`, `crates/bevy_client/src/assembly_view/cloth_sim.rs`, `crates/bevy_client/src/lighting_cycle.rs`):**
  - Extended `PhysicalMaterialSpec` additively with `porosity_01` & `fuzz_sheen_01` across all 41 families plus `wet_diffuse_darkening_factor` and `wet_specular_and_sheen` (validated by `tools/validate_asset_library.py`).
  - Upgraded `water.wesl` transmittance to Snell slant-path Beer–Lambert RGB extinction `exp(-vec3(0.42, 0.14, 0.065) * optical_depth)` + analytical dual-lobe Henyey–Greenstein in-scattering (`<= 3` fragment taps), added `compute_openpbr_wet_cloth_response` & 1:1 CPU/WESL wet mass/drag damping in `ogc_cloth_xpbd.wesl` / `cloth_sim.rs`, and added `HdrDisplayCalibration` (`200 / 1000 nit`) paper-white HUD calibration in `lighting_cycle.rs`.
- **`P7` Unified `SLSHRD01` Merkle-sharded `102.4k` agent migration (`crates/sandbox_world/src/county_shards.rs`):**
  - Added `BLAKE3` per-shard & global `merkle_root_blake3` verification (`verify_sharded_merkle_integrity`) and atomic cross-shard migration (`migrate_resident_between_shards` / `migrate_agent_id_between_shards` / `migrate_border_crossing_residents`) preserving exact `AgentId`, `savings_cents`, and `102,400` population across `SLSHRD01` round-trips and tamper checks.
- **`P8` `<= 6`-room BFS coupled aperture acoustics & zero-alloc SPSC audio queue (`crates/sandbox_world/src/acoustics_3d.rs`, `#![forbid(unsafe_code)]`):**
  - Added `MultiRoomApertureGraph::solve_bfs_coupled_reverb`, click-free `MultiRoomCoupledReverbBus`, and lock-free fixed-capacity `SpscAcousticFrameQueue<const N: usize>` (`0` post-init heap allocations).
- **`P6` Truth Tracks multi-clip session, `4 m` interest-field frustum scorer & live completion probes (`crates/bevy_client/src/native_movie.rs`, `crates/bevy_client/src/site_observation.rs`, `crates/sandbox_world/src/completion_metrics.rs`):**
  - Added `MovieSessionClipSpec` / `MovieSessionBatch` in-process sequential multi-clip recording without `RenderApp`/world-atlas teardown, strictly read-only `InterestFieldFrustumScorer` (`4 m` grid, `20 × 11` frustum rays, `>= 4` nocturnal luminaires within `150 m`), and live P7/P8/P16/P18 verification probes wired into `T3`/`T5`/`T6` in `completion_metrics.rs`.

### Wave 5A — Ring-1 toroidal continuum tracks & wakes, inertia-bounded tool/melee physics & 36-garment OGC cloth + `--fit-triptych` critic

- **Ring-1 toroidal continuum granular tracks & two-way shallow-water wakes (`crates/sandbox_world/src/physics_kinetics.rs`, `assets/shaders/ring1_continuum.wesl`, `assets/shaders/water.wesl`, `crates/bevy_client/src/assembly_view/continuum_field.rs`):**
  - Added `ToroidalContinuumField` (`256 × 256` @ `0.50 m` = `128 × 128 m` Ring-1 sliding window via modulo `(gx.rem_euclid(N), gz.rem_euclid(N))` with zero heap reallocation on camera shift), mass-conserving `FootwearSpecV12` footfall and `Car`/`Rv`/`Bicycle` tire imprints (`|sum(delta_h)| < 1e-4` with pore-water darkening `[0..1]`), `dt`-invariant exponential healing (`1.0 - (-heal_rate * dt).exp()`), and 9-point isotropic 2D damped shallow-water wakes coupled two-way with `ArchimedeanBoatBody::step_with_continuum` (`< 1.5%` divergence across `30 / 60 / 144 Hz`).
  - Wired race-free two-pass `@compute @workgroup_size(8, 8, 1)` `ring1_continuum.wesl` and `Ring1ContinuumPlugin` into `water.wesl` (`3 <= 20` worst-case fragment taps, `% 3600.0` wrapped clock, `0` per-frame asset allocations, `0` untextured `StandardMaterial` literals).
- **Inertia-bounded physical tool & melee solver with 100% Player <-> `Tier0` NPC symmetry (`crates/sandbox_world/src/biomech_v12.rs`, `crates/sandbox_world/src/zeroclip_v14.rs`, `crates/sandbox_world/src/actions.rs`):**
  - Added `PhysicalImplementSpec::CATALOG_6` (`FellingAxe`, `MasonrySledge`, `LongswordBlade`, `Quarterstaff`, `BlacksmithHammer`, `UtilityKnife` with `I = m * (L^2 / 12 + d_grip^2)`), `4×` sub-stepped SO(3) stamina-bounded PD joint torque actuation (`step_inertia_bounded_tool_swing`, `< 1.5%` divergence across `30 / 60 / 144 Hz`), and `PhysicalToolAndMeleeSolver` (`resolve_swept_implement_contact` atop `swept_capsule_ccd` with `cos(theta_edge)` alignment, Coulomb friction-cone `ParryBind` / `ParrySlide`, and `r × J` lever-arm rebound at `0.852 us/step < 1.5 us/step`), wired live via `Sandbox::execute_physical_implement_swing`.
- **2D-sewing-pattern 36-garment multi-layer OGC cloth, 48 `GroomLab` helical lock-curl hair guides & 243-somatotype `--fit-triptych` critic (`crates/sandbox_world/src/resident_dna.rs`, `assets/shaders/ogc_cloth_xpbd.wesl`, `crates/bevy_client/src/assembly_view/cloth_sim.rs`, `crates/sandbox_world/src/completion_metrics.rs`):**
  - Added `GarmentSewingPatternSpec` & `compile_full_garment_pattern` (`12` inner tops + `12` bottoms including pleated/pencil/A-line skirts + `12` outer layers settled in `45°` A-pose), `compile_hair_lock_guides` (`48` hairstyles on OGC `layer = 3`), 1:1 CPU/WESL `ogc_max_excursion_m(inv_mass, layer)` (`0.035..0.220 m`) + ordered multi-layer (`0 -> 1 -> 2 -> 3`) Gram-Schmidt furniture-pinch escape, and `evaluate_somatotype_fit_triptych_critic()` (`243` `[-127, 0, +127]^5` somatotypes × `3` poses = `2,187` Front/3-Quarter/Profile frames, `0` skin/layer inversions, `max_fabric_strain = 0.0979 <= 0.120`), advancing Track `T3` to `99.5% raw / 5.0% gap / 94.5% net` (`OVERALL = 93.5% net`).

### Wave 4C — `StageDag` parallel waves, `BLAKE3` datum signing, unified visual-acoustic ontology & `SLSYNTH1` synthesis cache

- **Scale-locked surgical lot-cache invalidation, `StageDag` parallel waves & `240 m` Voronoi halos (`crates/worldgen/src/regional.rs`, `crates/worldgen/src/regional/layer.rs`):**
  - Replaced broad mid-pipeline `live_lots_cache.clear()` wipes (`STUDIO_TRANSFER`, `HIGHSTREET_COMPOUND`, `LIBRARY_PRINT`, plus redundant `SIDE_STREET` / `COMMERCIAL_BLOCK` wipes) with surgical bounds and settlement eviction (`invalidate_lot_caches_in_world_bounds`), preserving 100% bit-identical regional digests across seeds `42`, `573114`, and `99173` on both `v215` and `v300`.
  - Added topological wave scheduling (`StageDag::parallel_waves`, `StageDag::stage_wave`) and exact half-plane clipped `6 km` macro-bin Voronoi settlement ownership (`voronoi_nearest_settlement_owner`, `StageDag::macro_bin_voronoi_owners`) padded by `max_input_halo_m() == 240 m`.
- **Cryptographic elevation datum receipts (`crates/worldgen/src/regional/datum_signing.rs`):**
  - Added 64-bit `BLAKE3` `DatumGradeReceipt` and `RegionalWorld::audit_datum_grade_receipts` signing stage contact heights at water banks (`ShoreSite` + `v300` `InlandWaterBody`), trunk/county bridges, and all 48 `-2.60 m` `RootCellarPlan` stair thresholds, proving `0 cm` post-stage silent elevation drift across seeds `42` and `573114` while tripping on simulated `1 cm` height perturbations.
- **Unified physical/acoustic material ontology (`crates/art_baker/src/material_ontology.rs`, `tools/validate_asset_library.py`):**
  - Defined `PhysicalMaterialSpec` (`art_baker dump-material-ontology`) coupling dielectric (`M == 0.0`, IOR `1.30..=2.42`) vs conductor/mirror (`M >= 0.90`/`1.0`, effective Schlick IOR `>= 5.0`) PBR physics with 3D OBVHS `acoustic_class` (`stone|wood|velvet|glass`), `sabine_absorption_mid/hi`, `transmission_loss_db`, and `footfall_timbre` across all 41 `shared_pbr` families and 14 dedicated semantic families, enforced in `validate_asset_library.py` (`622/622` GLBs).
- **Content-addressed `SLSYNTH1` procedural synthesis cache & supercompression (`crates/art_baker/src/synth_cache.rs`, `crates/art_baker/src/ktx2_codec.rs`):**
  - Added deterministic `BLAKE3(recipe_id, version, params)` caching (`<cache_dir>/synth_assets_v1/`, `art_baker synth-cache-bench`) bundling procedural BC7/BC5 KTX2 triplets with `KHR_mesh_quantization`-style 16-bit (`i16x3` position, `i16x2` octahedral normal, `u16x2` UV0, `u16` indices) fixture meshes in byte-plane shuffled Zlib/deflate `SLSYNTH1` framing (`67.98%` reduction vs `f32` + raw BC7/BC5 KTX2, `82.59%` vs `f32` + raw RGBA8 KTX2, constant-`96 B` `O(1)` hit verification).

### Wave 4A & 4B — SOTA-frontier 3D pixel-truth CI, curvature baking, modulo-90° paving & 3,840-variant indirect massing

- **Exact `dt`/yaw-invariant VAT motion vectors & 3D prepass pixel-truth CI (`assets/shaders/crowd_vat.wesl`, `crates/bevy_client/src/assembly_view/crowd.rs`, `tools/ci_dual_gpu_visual_diff.py`):**
  - Replaced the fixed `0.35` VAT limb velocity step in `crowd_vat.wesl` with exact `dt`-scaled clip-phase advance (`[0, 2]` frames) and shortest-arc angular `delta_yaw` (`[-PI, PI]` rad) packed into `CrowdInstance::flags_lod.y >> 16` via `PrevVatKinematics`, achieving frame-rate-invariant limb + turning + root motion vectors across `30 / 60 / 144 Hz` with zero paused-frame ghosting.
  - Added 3D G-buffer/prepass geometric & kinematic pixel-truth verification (`evaluate_prepass_pixel_truth`, `--prepass-npz`) to `tools/ci_dual_gpu_visual_diff.py`, auditing front-facing normals (`dot(V, N) > -sin(10°)` separately on static geometry `>= 98%` and deforming VAT/person crowds `>= 97%`), static/dynamic motion-vector agreement (`<= 0.05 px` / `<= 0.25 px`), and glazing/weather surface mask purity.
- **3D discrete dihedral curvature & concave cavity AO baker (`crates/art_baker/src/glb_opt.rs`):**
  - Upgraded 1D vertical height AO to `bake_curvature_and_cavity_ao` across `0.1 mm`-quantized spatial edges so crease-split (`<= 30°`) hard `90°` joinery recesses darken organically (`concave_01`) while exposed outer bevel ridges retain crisp contrast (`convex_01`) within `[0.60, 1.0]` idempotent monochrome `COLOR_0` bounds.
- **`C_4`-symmetric modulo-90° kerb/OBB paving joints & junction-queued spline road wear (`crates/worldgen/src/regional/urban_v3_ribbons.rs`, `crates/bevy_client/src/assembly_view/non_grid.rs`):**
  - Added `UrbanRibbonAtlas::sample_paving_joint_mod90` & `quantize_paving_angle_mod90` (`0°` and `90°` map identically to `code_u8 == 0`, zero orthogonal branch-cut seam) and `SplineRoadRibbon::evaluate_lane_wear` (`0.50 m` lane-centre oil/rubber drip bands boosted `+0.15 * exp(-d / 14 m)` approaching controlled junctions and cleared across crosswalks), wired live into `non_grid.rs`.
- **3,840-state parametric shape × material facade variants & live Ring-2/3 regional horizon indirect massing (`crates/sandbox_world/src/city_block_slice.rs`, `crates/bevy_client/src/city_block_indirect.rs`, `assets/shaders/gpu_indirect_facade_vs2.wesl`):**
  - Expanded `ParametricFacadeVariant` (`10` genres × `6` setback tiers × `8` bay aperture rhythms × `8` procedural mullion/shoji/curtain-wall/factory-sash shader kits = `3,840` bijective code-driven variants at `0` extra texture taps) and wired `CityBlockStreamingState::refresh_for_camera_with_region` to compile real render-origin-relative Ring-2/3 `NonGridBuilding` envelopes directly into `GpuIndirectFacadeMaterial` SSBO buckets (`<= 20` draws).

### Wave 3 — Interactive driving, RTX 4090 long recordings & asset pipeline hardening

- **Interactive player driving & unified conveyance (`sandbox_world`, `bevy_client`):**
  - First-class interactive player driving (`Car`, `Rv`, `Bicycle`) integrated with vehicle custody, road/bridge/parking-surface locomotion, preserved `FLAG_IN_TRANSIT`, safe adjacent curb alighting, and `[E]` boarding/alighting for `SurfaceRail` and `Ferry`.
  - Live moving player custody for cutaway trips (`--visit bus-cutaway`, `--visit car-cutaway`, `--visit train-cutaway`) so the streamed 5×5 chunk ring stays loaded ahead of moving vehicles; IO task-pool stack sizing and settled interior-viewport gating (`native_movie.rs`) eliminate startup stack overflows, pitch-black intro frames, and leaked `.partial.mp4` files.
  - Terrain-grounded vehicle/curb placement (`terrain_y`), entity-scoped `VehicleCutawayRoof` hiding, raised-plaza obstacle collision parity with crowd steering, live weather/season propagation in `scenery_snapshot()`, heading-aligned ArchViz vehicle follow, true wall/roof occlusion silhouette gating, live moving-vehicle Doppler passbys, and `character_cast` seated dining unified with `Sandbox::dining_ledger`.
- **Asset pipeline hardening (`crates/art_baker`, `assets/shaders`, `tools/art_pipeline`, `tools/validate_asset_library.py`):**
  - `crates/art_baker/src/glb_opt.rs`: idempotent vertical AO (`extras.ao_baked = true` + `--rebake-ao` / `GlbOptConfig::rebake_ao` fresh-`1.0` mode preventing repeated `COLOR_0` darkening down to `0.36` / `0.216`), crease-angle vertex welding (`<= 30°` smooth threshold preserving crisp 90° box normals and planar UV projections), stripping unsupported `COLOR_1`/`COLOR_2` vertex attributes while preserving skins/animations/morph targets, and word-boundary semantic `classify_material` rules enforcing dielectric (`M = 0.0`) vs conductor (`M = 1.0`) physics across dedicated `clear-glass`, `mirror-glass`, `emissive-optic`, `ceramic-glaze`, `foliage-matte`, `soil-loam`, and `matte-polymer` families.
  - Shader dielectric hygiene: zeroed invalid non-zero `metallic` (`0.12` / `0.10` -> `0.0`) on glass and Shoji timber in `assets/shaders/facade_glass.wesl` and `assets/shaders/parallax_city_facade.wesl` while maintaining `G4` shader hygiene.
  - Full 626-GLB library remediation (face-normal box UV0 eliminating zero-area degenerate side triangles, 1× AO restoration, `COLOR_1`/`COLOR_2` removal, flipped-normal & tangent repair, glass/mirror/optic/semantic PBR realignment, `min_y = 0.0` floor grounding, orphan GLB/KTX2 removal, single-mip VAT KTX2s, and 8 permanent asset CI gates in `validate_asset_library.py` & `check_fixture_catalog.py`).
- **RTX 4090 long continuous gameplay recordings & visual truth audits:**
  - Continuous 30 fps `1440×900` H.264 + 48 kHz stereo ALAC RTX 4090 playthrough captures (`walk_explore_long.mp4`, `drive_transit_long.mp4`, `wide_explore_archviz_long.mp4`, `archviz_wet_plaza_long.mp4`) verified with `ffprobe`, CIE Lab `b*` / Q-019 dark-tile audits (`tools/ci_dual_gpu_visual_diff.py`), and direct keyframe visual inspection.

### Wave 2 — Engineering truth gates (`G1`–`G8`) & production hardening (`9d2733d`)

Replaced proxy critic shortcuts with executable runtime and static invariants modeled on the Kevin Ngo Game Dev Guide (`crates/bevy_client/tests/advanced_critic_gates_g1_g8.rs`, `crates/sandbox_world/src/frontier_critic_engine.rs`):

| Gate | Production invariant | Verified enforcement |
| --- | --- | --- |
| `G1` | Frame-rate invariance (`30 / 60 / 144 Hz`, `< 1.5%` divergence over `2.0 s`) | Exponential camera smoothing (`archviz_smooth_factor`, `IsoCameraFeelState`), dt-invariant OGC cloth XPBD damping/tether (`ogc_cloth_xpbd.wesl`), and locomotion cadence |
| `G2` | Streaming & LOD hysteresis (`0` boundary churn) | `UNLOAD_RADIUS` chunk retention, Ring 2/3 distant-LOD hysteresis, normalized crowd LOD bands (`18 / 65 / 250 m`), and surgical donor-block lot-cache eviction in `worldgen` |
| `G3` | Zero-orphan live wiring | Non-test live callers verified for `GpuIndirectFacadeMaterial` (skipping empty SSBOs), `local_astar` / `FlowFieldCache`, `CocktailPartyVoiceMixer`, and `DopplerVehiclePassbyClip` |
| `G4` | Shader hygiene & tap budget | Static parser across `assets/shaders/*.{wesl,wgsl}` enforcing `<= 20` worst-case fragment taps (`natural_soil.wesl`), zero unwrapped `globals.time`, inverse-transpose normal scaling & real `previous_world_position` motion vectors in `crowd_vat.wesl`, dt-invariant `ogc_cloth_xpbd.wesl`, and Bevy `ShaderCache` WESL->WGSL compilation |
| `G5` | Zero-per-frame allocation & polyphony | GPU-scrolled rain (`rain_mesh_build_count <= 1`), pooled ambient VFX (`MAX_AMBIENT_VFX_PARTICLES`), `0` steady-state `Assets<Mesh>` / `Assets<StandardMaterial>` growth, and `<= 24` active `AudioPlayer` voices |
| `G6` | Untextured material & overdraw discipline | `0` `AlphaMode::Blend` on canopy cutaways / gravel shoulders; woven/textured PBR on `cloth_sim.rs` and `ambient_vfx.rs`; tightly bounded utility allowlist |
| `G7` | Color-cast & frame-budget gate | Live 120-frame `[F1]` budget profiler (`TARGET_FRAME_MS = 16.7 ms`) and `tools/ci_dual_gpu_visual_diff.py` CIE Lab `b*` + Q-019 visual audits |
| `G8` | Accessibility & honest ledger | `>= 44×44 px` interactive UI targets, WCAG AAA/AA contrast on exported palette constants, `AccessibilitySettings::reduce_motion`, zero hardcoded `"Dual-Critic 18/18 PASS"` HUD strings, and `RuntimeValidationEvidence` gating in `completion_metrics.rs` |

### Wave 1 — Living-world unification & asset polish (`1899420`..`6f26711`)

- **Unified `SLSAVE01` / JSON persistence (`b24e3d3`):** Wired `FourTierSkuCustodyLedger`, `DiningServiceLedger`, and `CountyShardedAgentStore` cleanly into `Sandbox` with deterministic binary and verbatim JSON round-trips.
- **Live world-render wiring (`9306962`):** Connected live weather/puddles, `GpuIndirectFacadeMaterial`, 3-tier `HighRiseMassingProfiles`, live SKU shelf compilation, and camera/panic hardening.
- **Spatial acoustics & HUD unification (`7433ddc`, `a5d853e`):** Wired `HrtfPinnaElevationFilter` and `CoupledApertureReverbBus` DSP, unified venue sound modules with `acoustics_3d`, and unified HUD visibility, Z-order, HiDPI layout, and `[F12]` diplomacy UX.
- **Worldgen hardening & library polish (`a55467d`, `2050e90`, `1899420`):** Eliminated hardcoded paths and production panics in `worldgen`, added lot-cache invalidation across fringe/tract/urban donor passes, expanded the KTX2/GLB catalog, and hardened `tools/validate_asset_library.py`.

### Living-world milestones (`v47`–`v54`)

- **Systemic P0 visual remediation, root cellars & weather profiles, `v53`–`v54` (`3dd5b75`+):** Slim `0.20 / 0.11 m` poche cutaway walls, botanical linden plaza trees, monument stele clock, 3-tier high-rises with penthouse HVAC, 48 `-2.60 m` stone-vaulted `RootCellarPlan`s with bidirectional `BulkheadCellarStairLink`s, deterministic `WinterSnowDriftProfile` and `WetWeatherPuddleProfile`, 4-course `SeatedMultiCourseDiningSession` with continuous OGC held-prop cloth contact, bilateral `InterTownTradeTreaties` and `RivalGuildEmbargoStates`, HRTF pinna-elevation notch + coupled-aperture reverb, driver-keyed BLAKE3 PSO cache invalidation, and `144/144` Master Critic.
- **Sculpted CC0 v3.2 characters, 1,248-SKU interiors & rural compounds, `v51`–`v52` (`5ee106a`, `eabeb6e`):** Sculpted CC0 v3.2 rigs (`cc0_human_v3_sculpt_lod0/1/2`, `modular_wardrobe_v3_sculpt`), `Q-013` 24-town 1-draw 1,248-SKU retail interiors + 4-tier custody ledger, `Q-011` 96 outer rural compounds with 48 4-season crop plots and 24 `+3.20 m` barn hayloft mezzanines, `Q-014` 102.4k-agent `CountyShardedAgentStore` soak, 5-actor `GroupSocialCircle` with cocktail-party ducking and 48 kHz Doppler, co-op guilds & municipal elections, 8-venue `InteriorTransitionDspBus`, `Crowd4000FastPath`, and dual-GPU CI.
- **Unified `v300` PCG V2 default atlas, Two-Mode ISO/ArchViz & embodied kinematics, `v47`–`v50` (`3fe28d0`..`780e6ec`):** Default `< 10 s` `v300` PCG V2 worldgen across Z1–Z4 urban fabric and `[M]` worldview atlas, Two-Mode Isometric / ArchViz two-point perspective camera, HM08 biomechanical solver with `+2.00 mm` sole guard, `ResidentDNA` v2.1 + FACS facial speech/handoffs, `Q-004` `[F12]` civic/diplomacy UX, `Q-019` contrast/luminance guard, `Q-021` `acoustics_3d` convergence, and 48 kHz spatial stereo footwear audio.

---

## Historical regional baseline (`v215` and earlier)

**Fitted river street ends, v215.** An ordinary grid street can stop on dry ground with a rounded asphalt cap and a connected pedestrian apron. Reclaimed bank ground follows the existing river geometry. Surveyed crossings keep their signed routes and deck contacts. [Signed fits and native walks](evidence/river-street-ends-v215.md)

**Riverbank frontage setbacks, v214.** Ordinary houses and shops fit their foundations and private approaches outside a signed bank reserve. Released ground carries silt, grass, or woodland from the existing water geometry. The surveyed public routes connect the river edge to retained dry frontages. [Siting rules, measured plans, and native walks](evidence/riparian-frontages-v214.md)

**Fitted upper residential landings, v213.** The signed upper stair leads to a supported display bay with a framed print, opal sconce, and a shallow ledge where the hall has room. The house's design school determines the finish and artwork. The sconce uses its actual socket and shares the floor's room visibility. [Placement, finishes, and native walks](evidence/furnished-landings-v213.md)

**Playable inland ridges and denser vegetation, v212.** Asymmetric uplands use shared signed surfaces for the explorer, ground, and plants. The lake apron and reserved surfaces retain their grades. Younger trees fill suitable woodland edges, and grass, ferns, moss, and bank plants grow in more of the available ground. [Terrain, coverage, performance, and native walks](evidence/inland-relief-v212.md)

**Organic woodland floors, v211.** Natural canopy shelter now enters the signed forest material weights. Original humus, leaf litter, and moss maps complete the ground between the trees and plants. [Material, performance and native walks](evidence/woodland-floor-v211.md)

**Fuller woodland and ground cover, v210.** Wider branch forms fit inside the finished forest footprint. Signed grass, fern, moss, and bank patches fill suitable gaps. Lower-cost plants keep the new roots visible inside a bounded chunk mesh. [Habitat coverage, gameplay, and performance](evidence/mature-woodland-cover-v210.md)

**Graded coastal county roads, v209.** Selected dry county axes now climb across the lake apron. Paved edges, paint, and actor contact follow the fitted terrain. The fitter retains the datum at existing controls and caches each axis. [Road grades, native walks, and workload](evidence/coastal-county-road-grades-v209.md)

**Live landscape profiling.** Ordinary signed itineraries can run in a real game window with no recording. The v208 street, woodland, lake and pasture baselines measure update intervals and stream CPU. Lake and county road grades anchor the plan for larger terrain profiles. [Frame intervals and reproducibility](evidence/landscape-frame-baseline.md) · [Terrain sequence](terrain-climate-plan.md)

**Fitted residential roofs and cladding, v208.** Compact houses fit hip and gable profiles to their actual upper plates and street orientation. Paired wall and roof finishes, covered eaves and bracketed entry hoods carry the signed plans into the exterior and upstairs cutaway. [Roof, trim and material evidence](evidence/residential-envelope-v208.md)

**Street and park canopy, v207.** Elm rows and taller park trees fit finished pedestrian routes, curbs and lawn. Trunks occupy signed planting cells. A chunk mesh carries the static tall understory while selected nearby plants sway individually. [Canopy fit, original tree model and native evidence](evidence/district-canopy-v207.md)

**Playable natural lake grades, v206.** Generated lake banks rise into a shared surface for soil, roots, wildlife and the explorer. Lake water and existing road and parcel grades anchor the fit. Neighboring chunks reuse their grade controls. [Terrain fit, performance and in-game evidence](evidence/playable-lake-grades-v206.md)

**Broader grass and bank cover, v205.** Ordinary grass, ferns, sedges and rushes spread farther across their owned tiles at the same mesh vertex count. A bounded shade field supplies the same tree shelter and trunk exclusions during cover generation. The landscape audit measures where a shared gameplay height surface is needed. [Cover fit, render budget and terrain audit](evidence/broader-ground-cover-v205.md)

**Long and short district blocks, v204.** Outside their regular centers, metro, regional and town plats fit groups with two long blocks and one short street frontage. The roads, sidewalk strips, lots and county approaches use the same versioned boundaries. [Illinois measurements and generator fit](illinois-district-patterns.md)

**Stocked ordinary shop floors, v203.** Grade-only shops fit perimeter shelves and specialty-specific island runs around their arrival, checkout and stockroom approaches. The shop floor, collision, visible merchandise, and saved inventory use the same fixture addresses. [Floor fits, original display and native visits](evidence/ordinary-shop-sales-v203.md)

**Junction-connected secondary shopping streets, v202.** Ordinary commercial frontage extends along individual curbs from a connected, grade-checked collector junction. Each face has its own length, and water, slope and interruptions stop it. The Illinois study records block shape, district edges and freight access for the continuing street work. [Map sources, generated baseline and acceptance checks](illinois-district-patterns.md)

**Apartment maintenance roofs, v201.** An eligible tower continues its signed common stair onto the highest roof plate, with a covered stair head, guards and paved service contacts. Exhaust, plumbing and drainage follow the roof fit above the occupied program. [Roof plan, materials and native visits](evidence/tower-service-roofs-v201.md)

**Public corner commons, v200.** Eligible vacant corners connect two retained sidewalks with a paved route, resting bay, lawn and layered planting. The fit protects neighboring entrances, service approaches and existing public fixtures. [Signed plans, materials and native walks](evidence/corner-commons-v200.md)

**Fitted entrance joinery and masonry bearings.** Apartment and public fanlights sit under supported brick heads. Glazed and solid leaves use deeper joinery and hinge-local timber grain. Fitted regional workshop doors clear their folded canopies. [Geometry and gameplay](evidence/fitted-entrance-joinery.md)

**Road-connected Works districts, v199.** Ordinary industrial frontage now follows a bounded route from the actual public street to a retained production gateway. Workshop and service lots follow that connected corridor, with residential and commercial uses supplying the surrounding blocks. [District survey, route evidence and native visits](evidence/connected-works-v199.md)

**Apartment lobbies and shared landings.** Fitted entry halls use original terrazzo, school-specific wall fittings and selective bench bays. Landings carry actual storey signs and wall-mounted lights, and matching stair finishes follow the signed flights. [Placement, materials and gameplay](evidence/apartment-commons.md)

**Fitted apartment entrances and tower façades.** Grade entrances size the leaf, glazed head and wall infill together. Arts and Crafts brick façades use a recessed fanlight under a segmental arch, while stepped or straight lintels suit the other schools. Upper tower windows follow the rooms and stairs behind them. [Opening geometry, finishes and gameplay](evidence/fitted-apartment-facades.md)

**Layered street-front planting.** Ordinary facades fit grouped shrubs and low shade plants to their available frontage. Stone and clay containers carry rooted foliage, and window boxes mount beneath real shop sills. [Fit, mesh budgets and native replays](evidence/layered-street-frontages.md)

**Residential sidewalk connections, v198.** A retained village or district entrance can fit an owned, grade-checked approach on its own frontage. Concrete and brick-edged limestone distinguish the private walk from the public sidewalk. The materials also finish approaches on signed compact parcels. [Fit, finishes and gameplay](evidence/residential-front-walks-v198.md)

**Fitted door joinery and brick arch heads.** The visible arch follows radial brick joints, limestone bearings and a recessed divided fanlight. Houses and glazed fronts have separately finished frames, panels and hardware. Eligible two-storey houses use a fixed-height grade door fitted beneath the first storey seam. [Assembly and native replays](evidence/door-joinery-regional.md)

**Regional pasture and tended turf, v197.** Ground cover has distinct materials for rough grass and signed lawns. Drier grass retains visible soil in patches, and low roots group across eligible open ground. Existing road and walkway surfaces bound the shorter edge finish. [Land fit, original materials and native comparisons](evidence/landscape-turf-v197.md)

**Preserves freight and grocery replenishment, v196.** Fitted groceries give sealed cases a certified delivery bay, dry receiving bench and wall-backed public shelf. The player can unpack two jars at the bench, stock both together and collect them through regular inventory controls. [Site fit, fixtures and gameplay](evidence/preserves-market-v196.md)

**Continuous hospital grade cutaways.** Surrounding pavement and landscape fade beyond the signed ground-floor envelope. The active slab, stair openings and upper-storey aperture sight still follow their real floor geometry. [Cutaway design and native checks](evidence/clinical-grade-cutaway.md)

**Hospital ground-floor admissions, v195.** The front reception bay fits a paired check-in counter, separate visitor and clerk contacts, waiting seats and clear companion space. Signs and resilient floor finishes follow the signed public hall and examination route. [Clinic plans and native evidence](evidence/hospital-admissions-v195.md)

**Sheet-fed carton works and preserves packing, v194.** Eligible industrial gateways fit a converter in an existing warehouse and a case-receiving and packing bay in a linked preserves factory. A finite shipment supplies real cartons, and the player packs jars from the factory's existing finished stock. [Parcel fit, materials and gameplay](evidence/corrugated-works-v194.md)

**Construction yard surfaces and workrooms.** Signed routes and equipment positions locate truck pavement, pedestrian edges, slab pads and planted drainage margins. Finished precast workrooms gain fitted inspection, casting, curing and dispatch fittings at supported wall bays. [Surface, access and hall verification](evidence/industrial-yard-finish.md)

**Reclaimed aggregate and precast kerbs, v193.** Compact and standard industrial parcels fit separate staff walks and truck lanes on retained county roads. A loaded truck supplies the fitted precast mixer. The player can crush rubble, mix a cast, inspect its cure, and demould two kerbs at the dispatch pallet. [Site fit, materials and verification](evidence/construction-materials-v193.md)

**Mechanical oilseed works, v192.** County-road mill districts can fit a compact or expanded soybean press with a crop strip, separate staff and freight access, and signed receiving, pressing and packout rooms. Batches supply meal to the paired feed mill and put crude soybean oil into collectible stock. [Plans, machinery and verification](evidence/oilseed-works-v192.md)

**Original fitted openings, v191.** The ground-floor fitting uses the two wall jambs and the inner landing to place the sill, wall head and hinge. House and workshop hoods fit above the signed opening. [Initial geometry and native checks](evidence/door-heads-v191.md)

**Separate postal collection yards, v191.** Where the signed staff walk and parcel can accommodate them, Local and District branches fit a paved staff route and a compact or standard collection apron. A weather-protected staff door leads from the sorting room to an original roll cage. The player can carry a numbered parcel from the dispatch rack to its assigned cart. [Site fit, models and parcel handling](evidence/postal-collection-v191.md)

**Pavement edges and public entrances.** Gravel fades into the adjoining terrain along surveyed road bends and at curved approach gates. Rounded ordinary walk joins carry the curb through the curve. Fitted grade-only shop and post-office entries use a framed glazed leaf, transom, sill and a supported head at the signed opening. [Rendering rules and verification](evidence/pavement-entrances.md)

**Library print rooms, v190.** A branch library can select a nearby ordinary shop through its signed street route. The fitted rooms separate public intake and pickup from the copier and paper stock. The reception and optional bath gain fitted furnishings. A finite sheet becomes an inventory reading guide through a saved operating cycle. [Measured plans and native verification](evidence/library-print-v190.md)

**Civic crossings for connected neighborhood services, v189.** A fitted crossing shortens both public walks between a post office, fieldhouse and its bus stop when the signed sites justify it. The crossing fits beside existing berths and service routes. Its original verge markers, ramps and road bars also appear in normal player routing and a recorded shuttle yield. [Measured walks and native evidence](evidence/civic-crossings-v189.md)

**Continuous stitched roads and walk joins, v188.** The drawn pavement follows both survey legs through a bend, with a continuous gravel shoulder across chunk edges. Ordinary walkway turns and sidewalk connections carry rounded inside corners in the adjoining concrete. Matched native trips preserve route events, saved state and decoded game audio. [Road and walk geometry, and native checks](evidence/stitched-pavement-v188.md)

**Fitted hotel linen workrooms, v187.** Compact and Dining hotels fit a soiled cart, washer, dryer and folding station to their signed service rooms. The player can process numbered loads through timed machines and deposit usable clean linen into ordinary stock. Native ground and upper-floor visits include an exact restart halfway through the wash. [Measured fit, linen custody and native checks](evidence/hotel-laundry-v187.md)

**Furnished postal branches and verge-aware walks, v186.** Local and District branches fit waiting and writing areas, wall displays, staff storage and washroom fixtures to room supports and clear circulation. A branch can shift its doorway and pave a short bend around established planting when a straight approach is blocked. [Furnished plans, entrance fit and gameplay checks](evidence/postal-interiors-v186.md)

**Fitted Prairie Post branches, v185.** Local and District layouts use eligible road-served parcels with distinct public and staff routes. An original modular kit shows parcels moving from intake to sorting and dispatch, with custody saved at each stage. [Room plans, site fit and native checks](evidence/prairie-post-v185.md)

**Continuous road and passage edges, v184.** County bends follow their survey geometry, airport shoulders meet the natural verge, sidewalk corners and guide lines round through turns, and passage edging tapers into its landings. The regular camera adds FXAA over MSAA. Matched native captures cover both roads and pedestrian surfaces with the same saved routes. [Geometry and native checks](evidence/continuous-surface-edges-v184.md)

**Coach-to-subway interchanges, v183.** Coach districts can fit a compact street entrance, a retained and new platform on the same rail reservation, and a signed passenger route from the coach door. A narrow station leaves a public sidewalk alongside the stairs and lift. The new live board distinguishes bus and subway departures. The airport gateway also uses the swept shuttle outline for its asphalt edge. [Fitted plans, original assets and native travel](evidence/coach-subway-interchanges-v183.md)

**Scheduled regional coaches, v182.** A surveyed circuit can carry a passenger from the town transfer bay to an airport gateway and back. The coach shares the gateway with Airport Link and a town street with the local bus through saved traffic holds. A fitted body finish and signed boarding contacts identify the services in play. The next interchange fit connects a coach-served bus route to an operating subway platform. [Circuit measurements, assets, and transfer plan](evidence/airport-coach-circuit-v182.md)

**Coach street merges and continuous soil, v181.** Bay exits now fit a swept transition onto the retained town street. Seed 42 clears the full return leg to the airport gateway. The shoulder uses the same regional soil finish as the adjoining ground, and fixed game captures report the render pass for each frame. [Clearance and replay evidence](evidence/airport-coach-street-v181.md)

**Airport road handoffs and swept pavement, v180.** Gateway routing uses the actual shuttle's signed position and heading. Measured curves fit the joints between stitched roads and local streets, and the town bays render from the same body envelope used by generation. [Road handoffs and measured paving](evidence/airport-road-handoffs-v180.md)

**Airport-to-town transfer bays, v179.** Town bus stops paired with airports can fit a separate pull-through bay, signed transfer walk and a glazed waiting shelter. The physical pylon reads the existing local bus clock. A whole-vehicle road survey identifies where in-service coach approaches still need space to turn. [Measured layouts and service checks](evidence/airport-town-bays-v179.md)

**Fitted airport passenger halls, v178.** Municipal and regional terminals fit tiered public waiting areas with original seats, baggage carts and information boards. A generated traveler uses the same shuttle and saved clock as the player, with luggage secured in the moving cabin. Native routes cover a full regional trip and a municipal save resumed in motion. [Measured plans and gameplay](evidence/airport-passenger-halls-v178.md)

**Prairie Transfer forecourts, v177.** Rail stations fit compact waiting courts beside their existing bus-to-subway walks. Original furnishings and floor finishes follow the signed geometry, and departure boards read the actual bus and rail clocks. Native trips exercise the street, lift and underground platform together. [Measured layouts and gameplay](evidence/subway-transfer-v177.md)

**Airport ground shuttles, v176.** Existing county roads connect fitted town gateway turnouts and passenger-terminal curbs. Original shelters and seven-seat minibuses follow measured berth and door geometry. Dispatch, curb approach, pedestrian yields, and passenger custody share the same saved clock. [Fitted plans and verification](evidence/airport-link-v176.md)

**County airports and passenger terminals, v175.** Ordinary county approaches fit municipal or regional airport sites with separate curb, terminal, apron and runway footprints. The original ground-level plans separate check-in, departure waiting, arrivals and baggage claim. A timed flight keeps the player and one checked bag under the same saved trip record. [Illinois precedents, fitted plans and gameplay](evidence/airfields-v175.md)

**Playable subway trips, v174.** Suitable districts fit a second station beneath an existing road. A single reversible car follows the signed rail corridor, carries the player between platforms, and preserves custody when saved in motion. Plate, flooring, and cabin materials follow the measured car and station geometry. [Illinois references, measured plans, and rail service](evidence/subway-ride-v174.md)

**Subway access from Prairie Loop, v173.** Existing bus districts can fit a covered street entrance, a concourse, and an underground platform around an independent three-stop lift. Both below-grade levels retain their own ownership beneath existing street tiles. Admitted frontages can also fit a second stair and street exit. [Illinois precedents, measured plans, and gameplay](evidence/subway-access-v173.md)

**Neighborhood bus service, v172.** Fitted district loops carry a player and a generated commuter from an inhabited neighborhood to an existing civic destination. A swept street route, signed boarding contacts, and original stop furniture tie the scheduled shuttle to the ordinary world. [Illinois precedents, measured routes, and gameplay](evidence/bus-corridors-v172.md)

**Park-connected fieldhouses, v171.** Occupied neighborhoods can fit a signed public walk from a park to a new fieldhouse and a separate three-metre staff and handcart path to the street. Both approaches follow measured ground and use fitted paving. An original entrance canopy marks the public door. [Measured plans and native gameplay](evidence/park-fieldhouses-v171.md)

**Fitted recreation centers, v170.** Selected civic parcels fit a raised practice gym, signed equipment store, lobby, clubroom and changing wing around their existing road and staff approaches. Players can take and return actual basketballs from the court's finite cart. [Illinois precedents and fieldhouse evidence](evidence/recreation-centers-v170.md)

**Fitted standalone stockists, v169.** Existing industrial sheds fit independent loading and staff routes, short-steel receiving, opposed bulk racks, a packing bench, and a reachable enclosed reserve. Linked stockists keep the original finite steel and sleeve contacts. [Illinois drawings and warehouse evidence](evidence/stockist-warehouses-v169.md)

**Linked machine shops, v168.** A warehouse and an unprogrammed fabrication hall on the same industrial road approach can share a finite order of steel. Separate receiving, cutoff, turning, inspection and dispatch contacts establish the material path through the shop. [Illinois precedents, measured plans and gameplay](evidence/machine-shops-v168.md)

**Fitted side service courts, v167.** Grocers with a usable side connector fit a reverse turn across the retained sidewalk to a marked unloading apron. The van yields to an occupied crossing. Private asphalt, continuous sidewalk, and jointed concrete distinguish the street approach from the crate handoff. [Illinois precedents, signed plans, and gameplay](evidence/grocery-service-courts-v167.md)

**Grocery van deliveries, v166.** Eligible shops fit a reverse-in van bay on their retained service grade. A delivery worker carries the orchard lot from the rear sill through the existing door, credits the receiving bench, and leaves the empty van free to depart. [Parcel fit, van art, and gameplay](evidence/grocery-delivery-v166.md)

**Visible grocery handling, v165.** A stock clerk lifts a real produce lot, walks the signed fixture route, waits for a blocked aisle, and sets it down on the destination support. The occupied grade cutaway clears the overlapping flats and keeps the public sales floor readable. [Handling, cutaway, and native evidence](evidence/grocery-handling-v165.md)

**Working compound groceries, v164.** A signed rear receiving bench, stockroom, and sales display handle real apples from the regional orchard ledger. Compact and extended shops share the same transfer rules. The wider plan fits a produce island beside a clear cross-aisle. [Illinois precedents, generated plans, and gameplay evidence](evidence/compound-grocers-v164.md)

**Staffed market receiving, v163.** A porter loads the cart from actual reserve, waits on a shared aisle, fills the assigned stall and returns empty. Compact and extended annexes fit a separate worker wash station beside intake. [Illinois precedents, fitted plans, and gameplay evidence](evidence/market-porters-v163.md)

**Orchard-to-market receiving, v162.** Selected pavilions fit a curbside van bay, a grade-level receiving annex, and a cart path to both produce counters. Apples leave the shared orchard reserve and pass through receiving, sorting and held stock before a cart fills an actual stall. [Real receiving plans, fitted annexes, and native visits](evidence/market-receiving-v162.md)

**Covered public markets, v161.** Selected day-market courtyards fit shelter, paired vendor rows and unbroken public aisles. Shoppers can take and return finite produce, provisions and craft goods from their signed counters. [Illinois drawings, generated floor plans, and native visits](evidence/market-pavilions-v161.md)

**Working livestock barns, v160.** Generated compact and county barns receive finite pelleted feed from paired mills. Their staff aisle, side receiving door, gated pens and separate handling apron organize real in-game paths. Feed, walking, drinking and rest drive the hog poses. [Farm precedents, measured plans, and native gameplay](evidence/livestock-farms-v160.md)

**Connected feed mills, v159.** Ordinary county roads can join retained grain elevators to compact and county mills. Staff enter distinct receiving, processing, and dispatch rooms. Saved truck loads and prepared batches deliver usable feed to the fitted packout. [Illinois precedents, measured plans, and gameplay](evidence/feed-mills-v159.md)

**Road-served grain elevators, v158.** County-road farms can supply a compact or county elevator with a signed truck scale, separate vehicle and staff routes, finite reserve, silo space, and a reachable load-out. [Illinois plans, generated yards and transfer evidence](evidence/grain-elevators-v158.md)

**Equipped workshop floors, v157.** Ordinary workshops fit repair benches, parts trolleys, and backing racks around their existing grade and loft routes. New equipment has a measured clear working side and room to approach it. [Measured layouts and gameplay recording](evidence/workshop-floor-v157.md)

**Connected civic frontage, v156.** Civic demand reaches ordinary plots through signed public approaches and grade-checked road cells within 150 m. The facing street can retain its Works, commercial, or residential use where the civic trip exceeds budget. [Measured districts and native visits](evidence/civic-road-zoning-v156.md)

**Supported room lighting, v155.** The cutaway clears detached ceiling housings and retains light on the signed floor. Opal and guarded models mount to admitted opaque divider bays. Their backing follows the room and camera. Earlier saves keep their recorded fixture projection. [Mounted fixtures and native comparisons](evidence/grounded-lights-v155.md)

**Fitted public sales shelves, v154.** Grocers, bookshops and clothiers select fitted displays from their signed sales shelves where a public route reaches the facing side. Original wood, enamel, and textile finishes face the actual aisles. The street and interior views put finite goods on the same measured decks. [Fixture fit and native stock checks](evidence/retail-sales-v154.md)

**Fitted vocational studios, v153.** Eligible civic parcels can take a compact pottery workshop or a larger teaching studio with a separate washroom. Signed instructor, student and visitor positions support a real lesson and finite clay-and-water forming. [Classroom plans and evidence](evidence/vocational-studios-v153.md)

**Working hotel escalators, v152.** Mixed-use hotels fit a moving stair from the lobby to the signed transfer concourse where the original stairs, furniture and public paths still fit. Animated treads follow the rider's saved world clock. [Floor plans and verification](evidence/hotel-escalators-v152.md)

**Fitted residential front gardens, v151.** Completed compact homes fit planted beds between the private walk, sidewalk and house. Cottage, dry and formal plantings fit the measured setback and leave the lawn buffer and driveway available. [Frontage plans and native visits](evidence/residential-front-gardens-v151.md)

**Fitted cinema foyers and aisles, v150.** Compact, neighborhood and twin cinemas link the existing entry, concession, screen doors and clear row landings. Block parquet, fitted aisle carpet and framed programme boards follow those plans. [Plans and native visits](evidence/cinema-public-plans-v150.md)

**Fitted bank public halls, v149.** Compact, planted-office and public-terminal branches fit the entry, forms and teller route, waiting areas and public counters to their existing floors. Original polished aggregate, inlays, waiting textiles and enamel signs give those functions distinct finishes. [Plans and native evidence](evidence/bank-public-halls-v149.md)

**Fitted factory yards, v148.** Loading paint starts at the signed receiving door. A separate walk leads to the personnel door, with a staging pocket where freight, staff and parking clearances allow it. The nine-seed survey includes all three factory sectors. [Layout and comparison evidence](evidence/factory-yards-v148.md)

**Fitted civic forecourts, v147.** The signed approach expands into a paved threshold where the parcel and grade allow. Symmetric District aprons and one-sided Local forecourts share the old three-lane walk and use their district's materials. [Site plans and native visits](evidence/civic-forecourts-v147.md)

**Deeper civic parcels, v146.** An urban District hall can reserve two measured metres behind its existing frontage where the block has clear ground. The deeper meeting room and working rear table use the extra grade space. Both sizes keep the signed public stair and setback floor. [Parcel survey, blueprint and native visits](evidence/deep-civic-parcels-v146.md)

**Fitted civic furnishings, v145.** Upper District meeting and reading rooms fit noticeboards to opaque divider bays, and the meeting group gains a bounded woven textile. The same finished casework fits upper branch-library stock supports. [Room fit and native checks](evidence/civic-interiors-v145.md)

**Public upper District halls, v144.** A supported setback floor extends shallow civic lots with public meeting and reading rooms. The fitted stair, open well, book shelf, and resident shifts use the actual two-floor plan. [Blueprint and native checks](evidence/neighborhood-upper-v144.md)

**Working civic records rooms, v143.** Neighborhood halls give their existing records rooms a signed desk and reserve shelf for Archivists. The original worktop, archive furniture, and stationery share the same fixture geometry as the stock and resident routes. [Records furniture and native replay](evidence/neighborhood-records-v143.md)

**Fitted neighborhood civic halls, v142.** Retained service parcels select a hall by settlement tier, measured frontage and depth, and existing pedestrian and parking space. Reception and records have separate working sides, real stock and furniture set on the signed plan. [Hall plans and native checks](evidence/neighborhood-halls-v142.md)

**GPU-baked explorer clothing, v141.** The field surveyor gains fabric and leather detail while retaining the existing rig, palette and reachable hand contacts. Current worlds use the fitted atlas and archived versions select their original material. [Asset contract and native comparisons](evidence/explorer-outfit-v141.md)

**GPU-baked walnut furniture, v140.** The existing lounge cabinet uses a finer quarter-cut walnut color, normal, and roughness on the measured casework. The appender retains the original geometry and supports. [Material bake and native comparisons](evidence/parlor-walnut-v140.md)

**Working frontage courts, v139.** Service yards and shop courts fit compact or extended work aprons to unused paving beside the inherited stalls and protected drive lanes. Live goods use the existing operator's stock and save ledger. [Measured frontage plans and native visits](evidence/frontage-operations-v139.md)

**Upper branch-library reading floors, v138.** A supported setback can add a public stair, reachable reading tables, and live book stacks to an admitted library. The grade circulation keeps routes on both sides of the stair. [Measured floor plans, finishes, and native visits](evidence/library-upper-v138.md)

**Living-room cabinet compositions, v137.** Reading groups, catchalls, and pottery displays fit the usable side cabinet in generated homes. Three design schools give each recipe its own forms and surfaces, with two finishes per design. [Interior reference library](interior-reference-library.md) · [Fitted catalogue and native checks](evidence/living-compositions-v137.md)

**Fitted bedroom accents, v136.** Private bedrooms use original floor lamps and nightstands from their district’s design school. Bedside, writing, and ambient groups follow the room’s existing furniture and working contacts. [Measured supports and native comparisons](evidence/domestic-accents-v136.md)

**Habitat-fitted ground cover, v135.** Pasture, woodland, and stream banks grow different low layers according to climate, water, and shelter from existing crowns. Authored lawns, working approaches, and signed road shoulders keep their clearances. [Plant kit, measured sites, and native comparisons](evidence/habitat-cover-v135.md)

**Climate-fitted natural ground, v134.** The regional warmth and moisture field gives pasture, woods, and banks different finishes at the playable camera. Silt follows the signed shoreline and blends through the shared samples at the water's edge. [Native comparison and verification](evidence/terrain-climate-v134.md) · [Research and implementation sequence](terrain-climate-plan.md)

**Partitioned residential suites, v133.** Oversized sleeping regions can fit a full interior partition around their existing bed, wardrobes, windows, and walkable approaches. Signed doors connect the resulting rooms and use ordinary interaction and saves. [Plans and native verification](evidence/residential-subdivision-v133.md)

**Fitted private bedrooms, v132.** The original cot and primary approaches determine where a room can fit a signed wardrobe or paired dressing bay. Bedroom size, finishes and supported decor vary independently. The live stock and the explorer's reach use the same two measured shelves. [Bedroom plans and native evidence](evidence/private-bedrooms-v132.md)

**Working hospital lifts, v131.** Generated campus hospitals can fit a full-height shaft beside the shared public hall. Each served floor keeps its stairs, two public bypass lanes, and working routes into treatment and wards. The cabin and landing doors follow the saved car state. [Measured lift plans and in-game visits](evidence/hospital-lift-v131.md)

**Fitted farm work courts, v130.** County farmsteads can fit a packing or utility court beside the existing shed approach. The court provides a signed working side, real bench stock, and three sizes of paved space. [Farm plans and evidence](evidence/farm-work-courts-v130.md)

**Fitted domestic kitchens, v129.** Private kitchens can fit an opposing galley bank or attached prep peninsula around the established working routes. Compact cupboards, straight and L-shaped runs share measured layouts with the new variants. Extended cabinets carry finite stock. [Kitchen blueprints and evidence](evidence/domestic-kitchens-v129.md)

**Fitted domestic living rooms, v128.** Private rooms identify reading, conversation, media and dining areas around reachable furniture. Three size classes vary independently of the finish tier. Original prints, cabinet groups and parquet use measured wall and furniture supports. [Living-room atlas and evidence](evidence/domestic-living-v128.md)

**Fitted inpatient wards, v127.** Private, shared and open wards fit observation equipment, supplies and bedside working areas around their existing beds. The headwall follows each bed's axis and signed opaque backing. [Measured ward plans and native visits](evidence/ward-observation-v127.md)

**Fitted park seating courts, v126.** Existing neighborhood squares and pocket greens can fit a new paved branch with a single or paired bench arrangement. The material and bench orientation follow the signed approach while the park keeps its gates and planted areas. [District plans and native visits](evidence/park-seating-courts-v126.md)

**Fitted retail reserves, v125.** Grocery, hardware and stationery stockrooms use signed stockroom routes, material zones and three carrier assemblies. Compact and longer rooms keep their individual stock addresses and working sides. [Retail reserve blueprints and native visits](evidence/retail-reserves-v125.md)

**Fitted domestic bathrooms, v124.** Domestic washrooms, showers, and tub bathrooms record their signed entrances, routes, finishes, and supported accessory groups. Repeated room uses admit different sizes and independent finish tiers. [Bathroom blueprints and native visits](evidence/domestic-bath-program-v124.md)

**Fitted industrial storage, v123.** Warehouses fit receiving and bulk racks to their existing stock addresses. Factory shelves use different frames and materials for wood, textiles, and food. [Storage blueprints and native stock visits](evidence/industrial-stock-racks-v123.md)

**Fitted factory workcells, v122.** Factory machine sites take paired side equipment when the existing working routes fit. Tight bays use clear floor markings. Wood, textile and food sector finishes follow the existing floor plan and stock handoffs. [Measured plans and native production visits](evidence/factory-workcells-v122.md)

**Fitted warehouse work zones, v121.** Dual-dock dispatch halls can divide receiving from bulk storage with mesh guards and two wide gates. Compact halls can use an open handling aisle. The existing shutters, rack contacts, staff access and exterior freight lanes support the fit. [Warehouse blueprints and native visits](evidence/warehouse-work-zones-v121.md)

**Fitted clinical privacy, v120.** Exam and consult rooms place washable screens where the hall sightline crosses a free edge and existing operating routes keep their walking distances. The records kit uses the original measured worktop and preserves its stock strip. [Clinical plans and native comparison](evidence/clinical-privacy-v120.md)

**Fitted guest suite variants, v119.** Signed bedroom and bath plans distinguish sleeping, working, storage, seating, media and circulation. Compact, standard and extended layouts can each carry three finish tiers. Decor uses free space on actual furniture and walls. [Suite atlas and native comparisons](evidence/guest-suite-variants-v119.md)

**Fitted porcelain baths, v118.** Mixed-use and dining hotels use original sage and sand glazes on their existing bathroom floors. The CPU recipe bakes repeated color, normal and packed roughness and occlusion maps. [Material pipeline and matched native views](evidence/lodging-porcelain-v118.md)

**Staffed hotel check-in, v117.** The signed reception has a clerk, register, and ordinary guest interaction. A saved room key opens the assigned original suite latch from its registered hall side. [Counter fit and native key replay](evidence/hotel-check-in-v117.md)

**Fitted hotel lighting, v116.** Reception and waiting lights use the supported floor above the actual furniture. Guarded staff lights alternate along the signed partitions. The lights and their fixtures follow the current doors and cutaway walls. [Fixture fit and native comparisons](evidence/hotel-lighting-v116.md)

**Fitted hotel waiting rooms, v115.** Mixed-use and dining hotel lobbies fit upholstered seating, a woven rug and shallow tables around the existing reception desk. The floor fit preserves established two-cell paths to the desk and stairs. [Waiting layout and comparisons](evidence/hotel-public-rooms-v115.md)

**Enclosed hotel service routes, v114.** A two-lane staff passage fits between the existing rear and kitchen doors where the surrounding rooms stay connected. The walls, staff sign and floor finish follow the generated passage. [Partition fit and stock replays](evidence/hotel-service-corridors-v114.md)

**Fitted service landings, v113.** The hospital receiving door and hotel rear service door each gain a signed landing and an inlaid working bay leading to existing finite stock. Paired visits and cold returns verify the antiseptic and beans. [Facility fit and native transfer](evidence/service-landings-v113.md)

**Rounded urban approaches, v112.** The road axis joins the fixed gates with continuous tangents. Its asphalt sweep, vehicle route, shoulders and paint use the same curve. Two connectors pass native drives in both directions and matched walks with their ordinary materials. [Rounded-road fit and captures](evidence/rounded-urban-approaches-v112.md)

**Pocket birches, v111.** The rear beds fit a compact 4.2 m birch and the remaining understory around a clear 1.4 m crown radius. Two native visits preserve both sidewalk gates, walkable paths, saves and audio. [Planting fit and native views](evidence/pocket-birches-v111.md)

**Pocket greens, v110.** A second public garden fits clear first-block meadow with two sidewalk gates, a narrow brick walk, benches and continuous planted beds. Four additional parks fit across 20 surveyed districts. Two paired native RTX 4090 walks verify access and saves. [Fit and in-game comparison](evidence/pocket-greens-v110.md)

**Measured wall groups, v109.** Opposite-facing hardware piers fit three-bay tool displays, and an upstairs nightstand fits a framed print and ledge. The existing working sides support two real wrench transfers and a cold return. Paired RTX 4090 visits verify the same signed routes, saves and decoded audio. [Fit and in-game comparison](evidence/measured-wall-groups-v109.md)

**Fitted urban approaches, v108.** Eligible approaches take a 6 m offset through a cleared corridor between their existing gates. The signed fit controls the road tiles, aggregate shoulders and worn paint. Two paired RTX 4090 walks retain the route, decoded audio and terminal saves. [Road fit and native comparison](evidence/curved-urban-approaches-v108.md)

**Warehouse keepers, v107.** A fitted support resident commits to a real board from receiving, keeps it through a staff meal, and stocks or returns it through ordinary inventory operations. Both warehouse sizes pass the schedule checks. Four native RTX 4090 observations record the signed events and cold saves. [Simulation and native evidence](evidence/warehouse-keeper-v107.md)

**Roadside green belts, v106.** Oak and birch, branching shrubs, flowers and ground cover fit existing public meadow while keeping crossing mouths and park gates clear. Two ordinary street walks match saves and audio on the docked RTX 4090. [Green-belt comparisons](evidence/urban-green-belts-v106.md) · [District, interior, and resident implementation plan](building-implementation-plan.md#district-landscape-streets-interiors-and-residents)

**Dual-bay warehouses, v105.** Qualified dispatch warehouses widen to 25 × 31 m and gain a separately controlled secondary dock. The next load uses the second rack when the first is full. Native Radeon visits verify a two-board receipt, a cold empty return, and separate public and service entrances. [Warehouse fit and freight evidence](evidence/dual-bay-warehouses-v105.md)

**Fitted urban crossings, v104.** Signed pedestrian links connect the two sidewalk networks where both curb ramps have clear approaches. The carriageway keeps its vehicle routes. Four seeds verify the footway graph, and two matched Radeon walks exercise both ramps and the park gate. [District fit and native comparisons](evidence/urban-crossings-v104.md)

**Fitted resident clothing, v103.** Nine garment cuts distinguish home, shop, trade, and clinical assignments. Original knit, twill, scrub weave, denim, and leather share the existing contacts and posed joints. Matched Radeon visits retain the actual bandage delivery and bonsai carry. [Wardrobe and replay evidence](evidence/tailored-residents-v103.md)

**Soil, fitted gardens, and grounded characters, v102.** Exposed soil and maintained bark use separate material layers. Four crop runs fit the signed farm beds. Oak and birch have three distinct crown forms. Residents have age-shaped faces, and the explorer's walk solves boot contact from rendered travel. Seven matched Radeon replays cover terrain, gardens, and NPC and item interactions. [Before and after captures](evidence/grounded-nature-v102.md)

**Neighborhood cinemas, v101.** A two-storey cinema fits existing urban service parcels that have a verified public approach. The hall seats 28, and a working upstairs projector can lose and regain its film across a cold save. Two Radeon visits verify film custody, and a matched twin-cinema replay verifies archived presentation and audio. [Parcel fit and playthroughs](evidence/urban-cinemas-v101.md)

**HighStreet hardware shops, v100.** A standard compound can take a hardware shop when its side approach reaches the rear stock shelf and the apron fits an independent two-metre staging bay. The type controls stock, board deliveries, signed display fittings and the storefront finish. [District fit and native playthroughs](evidence/highstreet-hardware-v100.md)

**Fitted gardens and native canopy, v99.** Ordinary farmhouses use their existing rear plots for two planted loam beds with a clear mulch aisle. Woodland and managed oaks and birches have distinct bark and branching across three detail levels. Working orchards attach apples to the branches and show the actual remaining harvest. Five matched Radeon visits cover three seeds. [Garden and tree evidence](evidence/refined-gardens-v99.md)

**Skinned residents, v98.** Seeded faces, builds and hair combine with garments fitted to the resident's current room use. Original meshes bend on the joints that already drive work, movement and carried goods. Matched Radeon visits cover an occupied home, an upstairs bandage delivery and a shop on a second seed. [Asset and playthrough evidence](evidence/skinned-residents-v98.md)

**Skinned field explorer, v97.** An original skinned character uses the existing movement and grip joints in ordinary regional play. Matched Radeon runs cover the garden walk, two-handed plant transfer and a fresh held-save resume. [Asset and playthrough evidence](evidence/skinned-explorer-v97.md)

**Textured loam and maintained beds, v96.** Exposed land has a separate loam texture, low ridges for worked fields and world-space tone that stays continuous across chunks. Formal gardens and raised beds use original textured bark mulch. Radeon comparisons include three ordinary sites. The local Blender intake measures a botaniq oak, the Sanctus Dirt graph, and a four-weight Human Generator GLB probe. [Ground and capture evidence](evidence/ground-soils-v96.md) · [Private add-on study](blender-pcg-study.md#garden-and-character-intake)

**Fitted industrial passages, v95.** Adjacent works parcels can connect the public footway to the service shoulder through a signed two- to four-metre strip. Concrete joints and threshold markings follow the fit. Q aligns the camera along the passage. Two Radeon walks verify the new routes, and the matched warehouse run keeps the two-board receipt, audio and save. [District fit and playthroughs](evidence/industrial-passages-v95.md)

**Fitted hospital court planting, v94.** The raised beds reserve their curb and hardware before choosing shrubs, flowers and low cover. Bevy draws the measured plants over darker textured mulch using one signed envelope across detail levels. Two Radeon court views and the road-to-door replay verify the visual change and matching saves and decoded audio. [Fit and native comparison](evidence/medical-court-planting-v94.md)

**Staged warehouse skids, v93.** The wall-side row of the receiving hardstand takes two measured empty skids during the last approach of a loaded cart. The adjoining pedestrian row stays clear. A backed-up rack keeps the skids visible alongside the waiting freight. The Base and Detailed GLBs share five stock supports. The native Radeon route shows the loaded approach and verifies the two-board receipt and save round trip. [Integration and measurement](evidence/warehouse-staging-v93.md)

**Fitted HighStreet goods doors, v92 research branch.** The original signed receiving bays take interchangeable metal and wood door assemblies. Frame, sill and hinge stay on measured interfaces across visual tiers. [Door assembly and local source study](evidence/highstreet-entry-v92.md)

**Fitted HighStreet understory, v91 research branch.** Compact and standard sites place grass, broadleaf plants, and flowers behind their signed thresholds. One measured plant can keep its root and clearance across Base and Detailed art. Five ordinary seeds fit 342 sites. [Placement, art, and in-game comparison](evidence/highstreet-understory-v91.md)

**Measured fixture families.** The prep and records stations have compatible base and detailed models. Both use the same measured support and fixed collision from their signed fixture. A GLB scene check measures each replacement before integration. [Asset pool contract and live swap](evidence/fixture-pool.md)

**Compact mixed-use street nodes, v90 research branch.** Regional and metropolitan streets can fit a second, smaller compound with two shops, a separate lobby and two flats. The rear receiving court and parking fit a shorter site. Signed doors and their façade details follow the same visibility rule. [Mixed-use layout and evidence](evidence/compact-highstreet-v90.md) · [Visual direction and next fitting rules](evidence/compact-highstreet-v90.md#visual-direction-and-reusable-fitting)

**Fitted residential drives, v89 research branch.** Compact tract homes reserve a straight vehicle approach and separate front walk together. The public sidewalk stays continuous and the private yard takes a concrete or aggregate finish. The same bay record controls the parked car, pavement and obstruction. [Drive fit, installed reference and verification](evidence/residential-drives-v89.md)

**Fitted residential parcels, v88 research branch.** The ordinary tract builder allocates a shared street frontage to two homes using the measured rooms, stairs, yards and walks. Lot dimensions vary with the existing shell programs and the street frame. Concrete paths and stone shoulders mark the private approach. [Parcel fit, distributable comparison, and verification](evidence/residential-parcels-v88.md)

**Site-fitted park beds, v87 research branch.** Formal gardens, neighborhood squares and village greens fit shared bed, clearance and falloff rules to their final paving and established canopy. Use the source audit and measured parcel and room acceptance checks for the next architectural pass. [Park implementation and checks](evidence/park-planting-v87.md) · [Add-on source audit and next generator work](blender-pcg-study.md#source-backed-generator-work-v87)

**Fitted examination workgroups, v86 research branch.** Full and compact hospital rooms organize washing, preparation, records, and measured wall fittings around their existing cot and doors. The stretcher and handler keep their exact v85 routes. The original counter stock remains reachable and visible on its fitted support. [Room fit, original art, and verification](evidence/exam-workgroups-v86.md)

**Fitted stretcher transfer, v85 research branch.** The hospital can fit an equipment route from an occupied ambulance berth to an actual examination cot. Its swept footprint and the handler's contacts constrain the route, including turning and regripping through original doors. Ordinary control supports forward and reverse moves, interruptions and cold reload. [Controls, art and route verification](evidence/stretcher-transfer-v85.md)

**Emergency arrival courts, v84 research branch.** Where land, a second road mouth, and an existing clinical side door align, hospitals fit a separate vehicle aisle, signed ambulance stalls, covered staging and a protected path to Examination. The original ambulance and canopy follow that fit. Seven of thirteen surveyed sites accept the complete court, with three- and four-bay examples. [Fit, original art and verification](evidence/emergency-courts-v84.md)

**Fitted hospital parking perimeters, v83 research branch.** The public court preserves its four stalls, five-wide drive and connected walk. Raised beds, planted groups, original wayfinding hardware and painted walk bands follow the signed reservation outside those working spaces. The installed map and native saves give measured geometry for the next emergency court. [Court evidence and reference measurements](evidence/hospital-courts-v83.md)

**Civic ground fitting and asset substitution, v82 research branch.** Library beds take spaced shrub pairs and lower flowering groups across the whole signed site. The same near-view scene slot accepts a measured original mesh or a private Blender conversion. Archived paths, canopy and ground occupancy are tested end to end. The source study grounds the next parking court and through-room fits in the actual iCity, Procedural Interiors, Geo-Scatter and botaniq workflows. [Civic evidence](evidence/civic-planting-v82.md) · [Local source checks and implementation sequence](blender-pcg-study.md#source-checks-for-the-next-district-and-room-fits)

**Working warehouse receiving bays, v81.** Three clear leaves, an exterior control and an off-lane staging footprint fit the signed rear wall of the existing warehouse. The normal waybill raises the moving shutter, transfers two real boards into its rack and returns the empty cart. Ten warehouse fits across six seeds match their earlier research layouts. Two native angles check the fit and receiving route. [Warehouse evidence and video](evidence/warehouse-loading-bays-v81.md)

**HighStreet street-facing studies, v80 research branch.** Ninety-two of 209 surveyed compounds repurpose the supported end of an upper hall into a six-, eight-, or ten-square-metre private study. Both existing stairs and the flat entrance still serve the rooms. The new internal door, two street sashes, original walnut desk and working terminal share the signed floor plan. Native routes verify the document, drawer stock, curtains, and cold save. [Fitted room and native evidence](evidence/highstreet-street-studies-v80.md)

**Signed HighStreet façades, v79 research branch.** Public and receiving doors, grade shop panes, upstairs curtain bays and adjacent solid walls come from one elevation fitted to the actual parcel. Original textured window modules mount at the admitted apertures. The four-seed census covers 209 compounds, and matched RTX 4090 walks exercise visible stock, entry, stairs and a working curtain. [Façade fit and native evidence](evidence/highstreet-facades-v79.md)

**Fitted civic grounds, v78 research branch.** Branch libraries fit tree crowns and layered planting to the grounds around their signed public, staff and meeting entrances. Two in-game walks compare the fit against v76 on the RTX 4090. The source study measures an imported plant's full envelope and identifies three separate sources of building apertures to carry into the next façade fit. [Civic grounds evidence](evidence/civic-grounds-v78.md) · [Add-on study and district implementation sequence](blender-pcg-study.md#from-authored-scenes-to-generated-districts)

**Fitted domestic rooms, v76 research branch.** Homes and private flats fit a wash pair, shower or tub to actual room boundaries. Bedrooms retain their signed cot and working sides while adding bedside storage and framed wall pieces. The player can rest on the existing cot and resume from a seated save. [Fitted room evidence](evidence/domestic-rooms-v76.md) · [Blender source and asset study](blender-pcg-study.md)

**Corner receiving, v75 research branch.** Signed block and parcel intervals survive HighStreet redevelopment. Across four surveyed seeds, 77 compounds fit a separate three-metre link between the existing perpendicular sidewalk and receiving apron. The public and rear addresses, reachable stock and upper floor plans are preserved. [Native and archived routes](evidence/highstreet-side-receiving-v75.md) · [Blender source and asset study](blender-pcg-study.md)

**Managed park pilot, v74 research branch.** Three park programs generate measured canopy and understory placement around existing paved routes. Matched recordings on the RTX 4090 cover two worlds, both gates, cold saves and byte-identical decoded route audio against v73. The Blender source study records what the district and room fitters need next. [Park evidence](evidence/managed-parks-v74.md) · [Blender source and asset study](blender-pcg-study.md)

**Fitted kitchen runs, v72.** The full room plan now fits straight worktops, returns and compact cupboards around the actual glazing, doors, stairs and working faces. Four original models share measured stock supports and an exact cabinet seam. A native walk handles movable stock in detached kitchens and on both floors over HighStreet, including a cold save with the item in hand. [Native kitchen visits](evidence/kitchen-runs-v72.md) · [District implementation plan](building-implementation-plan.md)

**Live shop windows, v71.** HighStreet shops fit stock displays behind usable panes according to room area, routes and working clearance. The player can browse the windows with a lower camera, handle the same goods inside and cold-load the private flat upstairs. A separate study traces the purchased Blender tools and measures a real cabinet assembly. [Native shop visits](evidence/highstreet-windows-v71.md) · [Blender source and asset study](blender-pcg-study.md)

**Ordinary HighStreet and stocked sales floors, v70.** A qualifying shop and court now fit a mixed-use property with distinct storefronts, a separate lobby and two flats. Concrete approaches, a covered landing and a separate rear apron connect their actual doors. The sales fitter leaves continuous aisles around a low produce island, a wall-backed stationery pier or a repair bench. The player can take and return an apple, carry a notebook from receiving to the sales counter and reload upstairs. [Native HighStreet walks](evidence/highstreet-compounds-v70.md) · [District implementation plan](building-implementation-plan.md)

**Mixed-use tract parcels, v69.** Two walk-in shops have separately addressed stock, distinct storefronts and different setbacks. Their rear doors reach a shared receiving lane. A separate lobby leads to two flats above the cooperative. The full in-game route transfers a notebook between working fixtures, revisits the produce counter and reloads in the second flat. [Native compound visits](evidence/tract-compounds-v69.md) · [District implementation plan](building-implementation-plan.md)

**Household activities and kitchen cupboards, v68.** Walk from one shopfront to two private flats. The first has a working CRT, a task chair and a filing drawer. The second has a dining group and an upright piano framed by bookcases. Residents use the same furniture and groceries as the player. Room size, ownership, access and wall spans determine which arrangements fit. [Native rooms, controls and reference comparison](evidence/household-activities-v68.md) · [District implementation plan](building-implementation-plan.md)

**Upper windows and private flats, v67.** A row landing has a single window, while over-shop homes fit corner or windowless sitting rooms to their own parcel and floor. Residents have private entrances, working shelves and reachable seating. The player can draw each curtain and restore its state on reload. [Native open and drawn rooms](evidence/upper-frontages-v67.md) · [District implementation plan](building-implementation-plan.md)

**Furnished upstairs rooms and working wall shelves, v66.** In attached rows, a household member can open the bedroom door, walk to a stocked shelf and browse. Over a shop, the dwelling has its own approach, a seated resident and a fitted group of furniture and decoration. The six-seed census and native controls quantify the remaining differences in floor area, frontage and furniture density. [Upstairs rooms and reference comparison](evidence/upper-rooms-v66.md) · [District implementation plan](building-implementation-plan.md)

**Occupied homes and movable plants, v65.** Eleven species grow on fitted floors, rugs and tabletops. Residents keep their route from the entrance to the sofa and kitchen. The player can carry the pot across a street or between storeys and set it down on another usable support. A sampled Rosewood block and a March Ridge housing row establish the next property-level comparison. [Native rooms, save and sound comparisons](evidence/household-plants-v65.md) · [Implementation plan](building-implementation-plan.md)

**Furnished displays and workrooms, v64.** The production shop now has 48 sales squares, with a continuous shelf wall, two entrance tables and open customer aisles. Individual books and vessels leave their actual supports as the player reaches for them. Workrooms use paintings, a trained maple, a period computer and distinct writing and display surfaces. [Native views, source comparisons and cold replay](evidence/retail-displays-v64.md) · [Building implementation plan](building-implementation-plan.md)

**Working pottery streets, v63.** Six measured regions fit fifteen pottery premises within nine new street extensions. A potter can form, rack, fire and display a mug. A player can take greenware from an upstairs studio to a neighbor's kiln, or bring a resident-made mug into a separate household kitchen. Counter-end plants, a glaze board, freestanding pottery, handbooks and real sale goods have distinct supports. [Native visits, source measurements and reproduction](evidence/pottery-workshops-v63.md) · [Remaining implementation plan](building-implementation-plan.md)

**Furnished bank branches and commercial frontages, v62.** The staff office has two work bays, cubicle screens, a bonsai in a glazed pot and usable records shelves. The public terminal branch has a separate computer counter, a writing island, a sofa and four short queue dividers. Visitors can take a form from one counter and collect a finite coin roll at another. The street connects the bank, park and stocked merchants. [Room measurements, original art and in-game walks](evidence/bank-branches-v62.md) · [Next commercial block and pottery workshop](building-implementation-plan.md)

**Hospital workrooms and waiting areas, v61.** Upper inpatient floors can fit a nursing counter, its own shelved reserve and two working doors. A supply aide brings finite medicine to the counter. A principal public lounge can carry a landscape over a sofa, a low table on a woven rug and a bookcase visitors can empty and refill. Secondary floors use simpler furniture or an open passage. [Generated rooms, ordinary play and installed controls](evidence/clinical-interiors-v61.md)

**Furnished collector courts, v60.** Compact town and isolated writing courts fit two four-room wings to real collector parcels, with 66 or 118 supported gallery tiles. The compact program can fit joined cabinets across from the beds. The player can empty the mugs and tea, save there, return both items and walk back to the street. Registered houses and offices also gained new prints and working-desk details. [Layouts, footage and original art](evidence/furnished-courts-v60.md)

**Paired guest rooms, v59.** In three seeded regions, 166 of 595 compact gallery bedrooms fit two narrow beds around shared drawers and a light. Ten larger writing rooms fit a lit table between the beds. Each guest, used cover and linen parcel belongs to a specific mattress. Players can sit on either free bed and reload there. Three street visits and a comparison with the installed game show both furniture placement and property siting. [Playable checkpoints, films, source measurements and next district fit](evidence/twin-guest-rooms-v59.md)

**Exterior-gallery motels, v58.** Upper guest rooms open onto a shared walk with two stair lanes. The public counter has a customer side, clerk space and stock. Selected properties add a separate computer desk. Guest shelves, wall prints, pottery, miniature trees and water sets depend on the property's furniture program and available supports. [In-game views, property measurements and reproduction](evidence/gallery-motels-v58.md)

**Furnished guest rooms, v57.** Across 18 registered hotels and motor courts, 687 suites fit the bed, bathroom and linen route. Each property chooses its screen support, wall art, lighting and smaller decorations. Real guests dirty the beds and attendants carry finite linen through the hotel's own doors. [Native visits and distribution checks](evidence/lodging-rooms-v57.md) · [Next outdoor gallery and district implementation plan](building-implementation-plan.md)

**Television rooms, v56.** The generator places screens and separate low tables from the sofa sightline. An occupied house and an upstairs flat now differ in their furniture, working clearances and audible station. [Native films, measurements and reproduction](evidence/television-rooms-v56.md)

**Occupied living rooms, v55.** Residents can rest on either cushion of a generated sofa. A house and an upstairs flat show how upholstery, a focal print, stocked furniture and optional rugs fit the room. A 304-room audit identifies where the fitter still puts end cabinets and paintings together too often. [Room comparisons, playable visits and next fit](evidence/occupied-seating-v55.md)

**Dressed rooms, v54.** Houses, upper-floor homes, showrooms and works offices fit pictures to solid walls and group plants, pottery, books and office equipment on real furniture. In the small test office a player can empty the fourteen-volume bookcase and return every book after a cold save. [Room study and native comparisons](evidence/room-dressing-v54.md)

**Fitted works offices, v53.** Reception, clerical desks and shared equipment are visible on the small and partitioned office floors. Seven and eighteen paired workstations, real stock surfaces and a staffed waiting area occupy two existing addresses. [Office field study and reproduction](evidence/occupied-offices-v53.md)

**Industrial work blocks, v52.** In the same nine-region survey, only one of 18 gallery mills now stands alone. Six mixed blocks and eleven deeper estates fit their employers, grade floors and delivery lanes to the land. Two playable shifts follow a named porter, conserved boards and an empty cart all the way back to the mill. The closest generated block still needs wider spacing, a larger warehouse and the fuel and dining programs seen in the reference. [Industrial field study and reproduction](evidence/industrial-work-blocks-v52.md) · [Building implementation plan](building-implementation-plan.md)

**Working mill galleries, v51.** Selected timber factories fit a 66-square steel deck and a 12-square concrete stair-head floor. Furniture leaves 60 deck positions free, including four passable plastic chairs measured in the installed game. The head saw, planer, finite stock, employees and shipments continue to run when viewed from either upper floor. Two road-to-road visits trace finished boards to a customer. The next industrial siting target is the mixed arterial block and the deeper estate. [Installed warehouse and Bevy mill film](../local/evidence/mill51/verification/release/comparison-mill51.mp4) · [Working mill and district comparison](evidence/working-mill-galleries-v51.md) · [Building implementation plan](building-implementation-plan.md)

**Two-screen neighborhood cinemas, v50.** Nine of eleven sampled regions fit the measured small twin on a connected service block. Each hall has 165 floor squares and 70 paired chair fixtures. Each upstairs booth has its own window, operator and film can. Walking along a row exercises the directional collision rules measured in the installed Java game. [Native side-by-side cinema film](../local/evidence/cinema50/verification/comparison-cinema50.mp4) · [Installed and generated cinema study](evidence/twin-cinemas-v50.md) · [Building implementation plan](building-implementation-plan.md)

**Departmental hospital districts, v49.** Eleven seeded regions reserve 4,254–4,354 named squares at grade, against 4,190 and 6,542 at the two installed hospitals. Four marked parking bays share a five-wide drive. A player can walk from a classified road into receiving and carry medical stock to an occupied ward upstairs. Five walks visited 43 individual patients. The compiled Java and Rust rectangle queries agreed on 2,382 recorded values. [Installed and Bevy eight-bed ward film](../local/evidence/campus49/final-film/installed-and-generated-eight-bed.mp4) · [Storeys, native comparisons and replay](evidence/hospital-campuses-v49.md) · [Next facilities and acceptance criteria](building-implementation-plan.md)

**Occupied open wards, generator 48.** Opposing bed rows, curtains, patient poses and medical racks now follow the generated floor and its stock. In four seeded regions the player reached all 32 sampled patients at their own beds. A second player walk followed two units of cloth from a working mill to a clinic shelf. The installed-game and Bevy films use their actual renderers and audio tracks. [Measurements, original code and reproduction](evidence/open-wards-v48.md) · [Side-by-side native ward film](../local/evidence/ward48/polished/installed-and-polished-ward.mp4) · [Mill-to-clinic film](../local/evidence/ward48/freight/mill-to-clinic.mp4)

**Commercial blocks and occupied wards, v47.** Receiving depots and service offices change who shares a street with a shop. Shop windows identify their goods. A player can see the bookshop's own stocked furniture through the sidewalk windows. Inpatient wards now claim two tiles per bed, fit single and shared rooms, and keep each patient's assignment on reload. The native comparisons pair the source room and street distributions with ordinary Bevy walks. [Commercial blocks](COMMERCIAL_BLOCKS_V47.md) · [Neighborhood shopfronts](evidence/neighborhood-shopfronts.md) · [Clinical buildings](evidence/clinical-programs-v47.md) · [Bedside implementation and next steps](evidence/clinical-equipment-v47.md) · [Reference and Bevy storefronts](../local/evidence/clinical47/retail-sight/native-source-and-window-details.jpg) · [Native depot and office walks](../local/evidence/clinical47/commercial-block/README.md)

**Next facility comparisons.** Fit the larger hospital class with a secondary-road approach, an emergency forecourt and independently occupied buildings nearby. The v49 campus establishes the smaller four- and five-storey baselines. A separate factory comparison calls for a supported observation gallery over the working machinery. [Site bounds and storey masks](../local/reports/ward48/campus/campus.md) · [Paved approaches from 33 hospital thresholds](../local/reports/ward48/campus/campus-roads.md) · [Implementation sequence](building-implementation-plan.md) For cinemas, fifteen seated auditoriums across three installed public venues measured 165–416 squares with 70–182 specialist seats. All three venues had upstairs projectors. Across six generated regions, nine cinemas have one screen at grade and seven to 21 chairs each. Fit two auditoriums sharing a foyer and concession, then route a patron to each seat block and the projectionist upstairs. Begin with the measured 70-seat class. [Cinema census](../local/reports/cinema-comparison/summary.json) · [Installed cinema walk](../local/reference/runs/public44-theatre-9672ffb0/walk.mp4) · [Current cinema floor-plan generator](../crates/worldgen/src/regional/venue.rs)

**Distributable calibration, v45–46.** Regional streets gain measured shop and industrial spacing, service yards, parked vehicles, residential driveways and compact homes on perpendicular streets. Wall materials, window assemblies and indoor daylight now have matched player-camera comparisons. The evidence records which results agree with the installed map and which still diverge. [Source comparisons and implementation sequence](evidence/distributable-calibration.md) · [Neighborhood census](FRONTAGE_ZONING_V45.md) · [Street-facing houses and shop depth](FRONTAGE_DEPTH_V46.md) · [Interior study](evidence/room-lighting.md)

**Working neighborhoods, v43–44.** A deterministic fit adds neighborhood shops, household closets and furniture, bank offices and cinemas to connected parcels. Three industries draw finite materials from nearby farms and send finished goods to specific customers. Public and private rosters support staffed departments, seated patrons, hunger, rest and remembered encounters. The next implementation stages cover regional trips, multi-input production, larger civic programs and individual save, frame and audio parity targets. [Implementation roadmap and evidence](evidence/working-neighborhoods.md) · [Native walkthrough](../local/evidence/region-walkthrough/final/a-walk-through-the-region.mp4)

**Inhabited regions.** Generator v42 fits hospitals and industrial sectors to regional service plots and workplaces. The shared simulation gives furniture finite stock, residents jobs and outdoor animals habitat. Seeded architectural schools shape street entrances, interiors and product displays. Follow an ordinary player from a park to a meal or from the hospital entrance to a private ward. [Play, view and reproduce the regional survey](evidence/inhabited-worlds.md)

**Inhabited shops and homes.** The existing v39 buildings now generate finite contents for twelve kinds of items. Workers replenish displays, households use their own pantries, and players can take, return, eat or share individual items. A five-seed sample found 5,491 stocked fixtures in 185 buildings. The recorded visits and an interactive upstairs save exercise the full path from generation through a meal, a transfer and restore. [Playable market, native film and compiled-game studies](evidence/neighborhood-market.md)

**Generator v39.** In five surveyed worlds, 51 of 102 outdoor-gallery homes now open into living rooms. Every one has a usable chair. All 582 fixture working sides are reachable, although the kitchens have 22 fewer clear squares beside counters. Follow a resident across the open deck and into a furnished flat on a held-out street. [Floor plans, native walk and compiled-game studies](evidence/gallery-living-entry.md)

**Generator v38.** Three households can now share an upstairs deck or enter through a windowed hall. In 68 new three-flat shops, the same ground floor and stair support 68 distinct upper partitions. The installed map supplied the entry-room rules. In-game walks tested doors, visibility and the route up from the street. [Illustrated floor plans and generator](evidence/three-shop-homes.md) · [Native short film](../local/evidence/v38-gallery-film/above-the-shop.mp4) · [Implementation plan](building-implementation-plan.md)

**Generator v37.** The shop compiler can put two independently secured flats above one shop. In five worlds, 231 shared-gallery properties produced 229 physical upper layouts on 153 grade footprints. Six buildings on the same 19 × 16 grade footprint each have a different upstairs partition. Two new town streets and two metro streets in the regional pilot added 24 homes across two seeds. Start with the plans and the walkthrough to follow a building from the shipped measurements through generation, doors, save, and native capture. [Illustrated implementation study](evidence/shared-shop-galleries.md) · [Building implementation plan](building-implementation-plan.md) · [RTX 4090 asset experiments](evidence/comfy-asset-pipeline.md)

**Generator v34.** Deep rear shop entrances now change both floors on existing streets. Across five worlds the median stair depth rose from 1 to 12.5 m. On the original game, two cold-reloaded buildings yielded seven complete Rust-reproduced door records at their exact offsets in native chunk files. The next building fit runs a stair along the rear wall. A separate regional pass measures the developed envelope across a 144,000 km² world. [Building implementation plan](building-implementation-plan.md) · [Measured geometry, native evidence and statewide results](evidence/rear-shop-courts.md)

**Generator v33.** Street access, indoor partitions and upper-storey access now vary independently for flats above shops. Two newly realized programs give the resident an exterior stair and gallery or a path through the business. Of 5,154 apartments in 240 matched neighborhood windows, all have a path to a bed and 4,809 retain one when all grade sales cells are removed. Across three in-game walks, Rust agreed with 1,006 native wall-distance results and 503 enclosure measurements on identical inputs. The comparison identifies the next geometric shortfall at the parcel edge. [Building plan](building-implementation-plan.md) · [Survey, demonstration and next parcel algorithm](evidence/shop-stair-sections.md)

The [current building implementation plan](building-implementation-plan.md) ties each generation stage to installed-map measurements and a playable acceptance test. Generator v32 fits two three-storey hotel programs to occupied regional neighborhoods, with private guest suites at grade, two stair lanes per transition, a separate bathroom behind each guest door and an optional dining and kitchen program. The whole-map survey of 3,346 adjacent storey pairs supplies a separate calibration target for stacking bathrooms and kitchens by building use. [Floor plans, source experiments and implementation](evidence/lowrise-hotels.md)

Two additional measurements guide the next interior and mixed-use fits. The compiled Java attempts weighted table settings against the room, an adjoining table and the nearby wall. Repeating the native placement predicate in fresh JVMs gives 216 controlled observations per process. In the mapped mixed-use cohort, 433 upstairs bedrooms remain street-accessible after closing 601 commercial thresholds, versus 444 beforehand. [Furnishing rules and measured stair alternatives](building-implementation-plan.md#furnishing-a-room-that-already-works) · [Three routes into a flat above a shop](evidence/shop-after-hours-v32.png)

**Active direction.** Build a playable original world engine with procedural geography, settlements, travel, and durable changes. Judge the sandbox by connected generation, predictable play, and reliable saves. A stable seed and generator version support testing and restoration. The reference compatibility program below tracks simulation results, save bytes, pixels and audio against the installed build.

The [building-generation guide](building-generation.md) is the shortest path from the compiled Java and map measurements to the original Rust implementation. It connects parcel selection, room segmentation, storey masks, stairs, replaceable furnishings and in-game verification to their source files.

**Version 30 implements the mixed-use hotel.** Across eight Illinois-sized worlds, 133 hotels contain 14,787 furnished suites. Other shipped buildings put 32 suites on three storeys or place the first guest rooms at level 23. The next floor fitter needs separate budgets for enclosed rooms, common terraces and private balconies. The [implementation sequence](evidence/mixed-use-hotels.md#implementation-sequence-from-here) sets acceptance checks for room use, hotel height, road frontage, density and native replay. [Generated plans](evidence/hotel-sections-v30.png) · [Compiled Java and native measurements](evidence/mixed-use-hotels.md#what-matches-the-running-java)

**Version 29 anchors building generation in complete street-to-room routes.** Outdoor motel walks, upper outdoor galleries and inside halls occur in the installed map. The Bevy generator now builds the first family, with 668 roadside and town sites and 8,736 fully checked rooms across eight Illinois-sized worlds. The next implementation fits a commercial lobby and changing guest plates above it, using a traced hotel with 97 verified guest–bath pairs to test stair continuity and public doors. [Step-by-step plan, source evidence and runnable examples](evidence/roadside-motels.md) · [Motor-court plan and two interiors](evidence/motel-plan-v29.png)

The [v28 implementation plan and source study](evidence/branching-halls.md) identifies three ways to reach a private front door, including an outdoor motel frontage. The playable studio family now has broad apartments on branching halls, an enclosed stair, and street-level housing budgets that conserve dwellings. Across four held-out seeds, 7.986% of homes are in buildings of at least fifty units, against the Illinois benchmark of 7.853%. The next apartment program requires kitchen entrances, independently divided lower floors and a two-core setback. [Two plans and a funded street site](evidence/branching-halls-v28.png) · [Specific implementation gates](evidence/branching-halls.md#next-building-family-and-implementation-gates)

The [v27 studio study and implementation sequence](evidence/studio-apartments.md) follows two shipped apartment buildings that share their ordinary floor after a quarter-turn. The playable generator fits 52 or 66 studios on actual regional streets. Its [floor plans](evidence/studio-floors-v27.png) show how the same structure supports varied private rooms and furnishings. The next regional change has named whole-building donors and accessible sites in three measured districts. Statewide 50+ housing is still underrepresented.

The [v26 floor and apartment study](evidence/compact-rows.md) implements compact rows with independent ownership on each storey, tests furnished routes in 1,675 generated homes and follows two apartments through six storeys in the installed game. The archived apartment sections give quantitative targets for repeated floors, upper setbacks, shared stairs and private suites. The [implementation sequence](evidence/compact-rows.md#from-measured-buildings-to-the-next-playable-block) connects those targets to parcels and regional dwelling budgets.

The [v25 attached-home study](evidence/attached-homes.md) follows the wall between two homes from packed map records through a walk in the original game to playable Bevy floor plans. It covers the ground-floor kitchen that crosses a nominal frontage, private stairs, saved ownership, a compiled directional roof-join rule and neighborhood housing budgets.

The [v22 block and metro study](evidence/urban-blocks.md) fits two occupied blocks to a real public road, compares the resulting housing and pavement budgets, and tests how much land three metros can reach while keeping their suburban housing stock fixed.

The [v23 apartment frontage study](evidence/apartment-frontages.md) raises building coverage on selected medium blocks, accounts for each relocated flat, and compares room dimensions against 85,604 shipped room records. Its worked example shows how a layout can pass a street-density check and still produce incorrectly proportioned interiors.

The [v24 housing mix study](evidence/housing-mix.md) traces private stairs in the shipped game and walks a two-storey duplex and a seven-storey apartment in Bevy. A [complete square-kilometre census and street map](evidence/belt-district-v24.png) connects individual entrances to neighborhood design. The [next implementation steps](evidence/housing-mix.md#next-implementation-steps) specify independent row-house stairs, parcel widths for larger apartment programs and a housing budget calibrated by neighborhood density.

The [v21 neighborhood study](evidence/neighborhood-streets.md) follows neighboring houses from their display-map outlines to their compiled indoor records. It implements original block-level housing families, measures repeated shells and independent interior and upper-floor variants, and counts each dwelling moved onto a newly connected street.

The [v20 employment-site study](evidence/employment-estates.md) joins industrial outlines to their interiors, checks first-upper room labels against packed floors and native movement, and fits detached workplaces with mezzanines around connected yards.

For building generation, start with the [compiled Java and packed-map findings](#how-the-shipped-map-gets-building-variety) and the [building compiler design](#design-for-many-buildings-and-storeys). The [compact-house implementation](#version-18-compact-homes-and-kitchen-yard-doors) includes measurements of working doors from the shipped tile payloads and native walks through three distinct homes. It builds on the [505 matched residential outlines](#joining-residential-outlines-to-indoor-rooms-and-storeys), [roadside housing](#what-the-generated-housing-changes), [apartment circulation](#version-15-suburban-walk-up-circulation), and [public libraries](#version-16-settlement-edge-libraries). The [reference fidelity milestones](#prior-compatibility-checkpoint) track exact comparisons with the game.

The [v19 shop and upstairs dwelling study](evidence/mixed-use-shops.md) follows a bookstore in the original game and fits independently entered flats above original Bevy shops. It connects the compiled tile loader to the measured sales-room sizes, shelf density and stair approaches that now drive the generator.

**Illinois industry and facility study.** The five-seed gateway census and 2025 state employment data identify missing production families. Public plans show how the Illinois examples fit production halls, utility routes, wholesale bays, retail stockrooms, and public access. Compound groceries now fit receiving, reserve and sales contacts to real orchard deliveries. [Supply chains and calibration](illinois-industrial-supply-chains.md) · [Facility plans and fit rules](illinois-facility-layouts.md)

## Illinois-area regional scenario

The regional generator uses an original 240 × 600 km envelope with one-metre tiles. Its area is 144,000 km², compared with 143,778 km² of Illinois land in the 2020 Census. It uses different geography and settlement locations. Illinois’s 2024 public road inventory is about 235,019 centerline km, or 1.63 km/km² of land. The USDA reports about 74% of the state’s land in farms. The USGS estimates around 63% cultivated crop cover and 13% deciduous forest. Land in farms, cultivated crop cover, and settlement catchments measure different things. [Census area](https://www.census.gov/quickfacts/fact/table/IL/LND110220), [FHWA road lengths](https://highways.dot.gov/media/197971), [2022 Census of Agriculture](https://www.nass.usda.gov/Publications/AgCensus/2022/Online_Resources/County_Profiles/Illinois/cp99017.pdf), [USGS Illinois streamflow study](https://pubs.usgs.gov/sir/2023/5064/b/sir20235064b.pdf)

At this resolution the envelope has 144 billion tile positions, or 250 million equivalent 24 × 24 chunks. Even a one-byte dense tile array would take 144 GB. The prototype retains a sparse atlas and up to 25 detailed chunks on foot, containing 14,400 ground tiles. Directional prefetch raises the vehicle limit to 31 chunks. Signed integer world coordinates persist in saves. The Bevy client rebases local transforms when the explorer leaves the neighborhood of its render origin.

### Regional rules from the installed build

The verified Build 42.22.2 JAR shows three mechanisms that guided the prototype.

| Installed mechanism | Original generator decision |
| --- | --- |
| `RoadGenerator` samples seeded, jittered candidates per 256 × 256 metagrid cell and profile, triangulates them, rejects edges above class-specific length bounds, and indexes the resulting edges by chunk. | Generate regional roads around tiered settlements with a connected backbone and selected loops. Index vector segments for local queries and derive county service roads independently. |
| `WorldGenSimplexGenerator` evaluates separately seeded continuous landscape, plant, shrub, temperature, moisture, and ore fields. `WorldGenChunk` uses different passes for existing and empty ground, with raster-guided biome replacement and local overrides. | Keep relief, moisture, land use and dense detail distinct. Hydrology, road corridors, parcel frontage, and recorded landmarks constrain local sampling and asset placement. |
| The meta loader multiplies authored intensity bytes by seeded Voronoi cutoff fields, then truncates and clamps. The road, room, and encounter layers use separate inputs. | Store population demand, disturbance, and activity as separate budgets. Use them to drive detail farther down the pipeline without making them part of structural generation. |

The Muldraugh atlas contained 4,914 biome raster cells occupying about 2.29 MB. Its 4,065 baked payload cells used about 4.00 GB in `.lotpack` files. Across the baked cell headers, 3,300 cells contain zero building records, while the densest 5% contain 79.54% of all records. Under the one-metre tile assumption, the densest 4 × 4-cell window averages about 1,376 building records/km². These are compiled definition counts at an assumed physical scale. They illustrate how strongly density concentrates in the built portion of a region.

Reproduce the bytecode audit with `javap -classpath projectzomboid.jar -p -c` on `zombie.iso.worldgen.roads.RoadGenerator`, `zombie.iso.worldgen.WorldGenSimplexGenerator`, `zombie.iso.worldgen.WorldGenChunk`, and `zombie.iso.IsoMetaGrid$MetaGridLoaderThread` from the install directory. Enumerate `.lotheader`, `.lotpack`, and biome raster files under `media/maps/Muldraugh, KY/`. The header counting procedure is in the building study below.

### Implementation and evidence

1. **Plan the region.** The atlas uses seeded relief and connected river segments with shared downstream endpoints. It chooses a metro, 16 regional centers, 108 towns, and 295 villages. Regional roads connect all their anchors. The county grid warps shared intersections on an approximately 1.5 km pitch and prices feeders by grade and flood exposure.
2. **Resolve local fabric.** Near settlements, a signed grid drafts variable blocks and parcels. Frontage and distance from the center influence setback, occupancy, and building type. Atlas roads hand off to local streets around the center. Dense parcels use houses, shops, workshops, or apartments. Ground floors have a physical partition and circulation opening. Art kits select the visual components independently of geometry and save state.
3. **Stream and render.** The atlas projects water, fields, roads, and settlement context into bounded tile chunks. The Bevy view adds crop rows, bridge decks, curbs, streetlights, shopfronts, varied roof shapes, and floor-height facade bands. Detailed roofs and floor cutaways use stable building ownership across chunk seams. Saves retain generator version 1 for the original expedition, version 2 for the earlier region, version 3 for the stitched backbone, and version 4 for the county-road joins. Version 5 adds an eastern lake, county-frontage farmsteads, and workshop room programs. Version 6 fits residential and mixed-use programs to the existing district parcels and adds interactive doors on upper floors.

```powershell
py tools/region_survey.py --seed 731
.\tools\dev.ps1 -Action SandboxDemo -Region -Seed 731 -Kit survey
.\tools\dev.ps1 -Action Sandbox -Region -Seed 731 -Kit survey
```

The initial survey reports its sample grid and class shares. It distinguishes regional backbone mileage from the independent county grid’s centerline inventory, which is computed before shared alignments and settlement overlays. The initial seed-731 atlas had 11,972 km of backbone and 166,385 km of county-road vectors. Across seeds 42, 731, and 20261117, 576,000 equal-area samples per seed put cropland at 59.0–61.9% and woodland at 10.6–16.4%. The [v15 survey](#version-15-regional-calibration) measures developed cover and connected water and checks mileage after road layers are combined.

Native demos restored the door, cache, and relay state after streaming 161 steps through six chunks on seed 731 and 189 steps through eight chunks on seed 42. Both shifted the render origin and stayed within 25 resident chunks. CPU streaming and mesh-build work took 1.91 ms and 2.30 ms at p95 over the 83 and 102 frames that performed a rebuild, respectively. These timings cover the build system on the local workstation. GPU work and end-to-end frame latency require separate measurements. See `local/evidence/region-731-survey/` and `local/evidence/region-42-coastal/` for the playthrough reports and captures. The pre-region seed-731 expedition still produces the same save bytes. Formatting, Clippy with warnings denied, and all 41 workspace tests pass.

### Stitched roads and native road surveys

Version 3 aligns each backbone approach with an existing town street junction. The cityward leg follows the local grid and the outward leg merges onto the regional corridor. The sparse query index projects those same legs to road and bridge tiles. The release audit checked all 436 links on each of seeds 42, 731, and 20261117, for 44,935,059 tile visits across the complete centerline routes. Every visit resolved to road or bridge. A separate test round-trips the archived version-2 seed-731 mission save with its original objective locations and edits.

```powershell
.\tools\dev.ps1 -Action RoadTour -Seed 20261117 -Kit coastal
cargo test --release --locked -p worldgen --test stitched_routes every_atlas_link_tile_is_drivable -- --ignored --nocapture
```

The scripted road survey follows the exact route one tile at a time through the standard simulation and native offscreen Bevy renderer. It drives at up to 27 m/s, prefills up to six extra chunks ahead of the normal 25-chunk view, and stops admitting extra build work after a 5 ms CPU cutoff. The cutoff allows in-progress work to finish. Both runs verified the final save and produced five 1440 × 900 captures each.

| Native survey | Distance | Unique traveled chunks | Frame interval p95 | Stream and mesh CPU p95 | Coverage checks / gaps |
| --- | ---: | ---: | ---: | ---: | ---: |
| Seed 731, town to river crossing | 2,629 m | 111 | 18.08 ms | 1.35 ms | 8,793 / 0 |
| Seed 20261117, village to river crossing | 1,334 m | 56 | 18.11 ms | 1.49 ms | 4,287 / 0 |

Frame intervals include headless runner pacing. They exceeded the 16.67 ms p95 target on these runs. CPU samples cover stream and mesh build work and omit GPU timing. Coverage checks the expected ground view against resident rendered chunks. Reports and captures are in `local/evidence/road-tour-731/` and `local/evidence/road-tour-20261117-coastal/`.

The earlier survey covered the regional backbone through district streets. Its bridge screenshots exposed visible tile steps along diagonal railings. Regional facades support an explorer silhouette cue when opaque geometry obscures the actor. The earlier checkpoint passed 51 default tests and the explicit full-route audit.

### County road joins and walkable upper floors

Version 4 connects county roads to existing town street junctions. A crossing can use a direct or shifted approach. The planner keeps a bounded route inside usable verges and streets, preserves the previous building footprints, and leaves difficult crossings unserved where they need engineering or authoring. The release audit checked 2,498,875 approach tile visits against the chunk mesh inputs and the earlier projection. The backbone audit still passes in version 4.

| Seed | County boundary crossings served | Exact original entry tile drivable before and after |
| --- | ---: | --- |
| 42 | 2,090 / 2,092 | 187 → 1,950 |
| 731 | 2,064 / 2,069 | 167 → 1,916 |
| 20261117 | 1,987 / 1,992 | 159 → 1,835 |

Upstairs movement uses the generated storey plan. Press Page Up or Page Down on the relevant stair landing during normal play. An open stairwell and furnishings block upstairs movement, and ground-floor interactions are available on the ground floor. Saves persist and validate the signed level and tile. Ground saves omit the level field and prior generator versions retain their layouts.

The native stair demo opened the street entrance, climbed, walked through an upstairs room, saved and reloaded, and returned to the ground floor. Both buildings in the table span two chunks. The native evidence covers the first upper floor in each building. The simulation test also climbs a second flight and rejects invalid saved coordinates and levels.

| Seed | Planned floors | Steps walked upstairs before the save | Reloaded level |
| --- | ---: | ---: | ---: |
| 731 | 4 | 18 | 1 |
| 42 | 3 | 16 | 1 |

```powershell
.\tools\dev.ps1 -Action StoreyDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action StoreyDemo -Seed 42 -Kit coastal
cargo test --release --locked -p worldgen --test county_connections -- --nocapture
```

See `local/evidence/storeys-731-survey/` and `local/evidence/storeys-42-coastal/` for the screenshots, upstairs saves, and reports.

### Vector bridges, frame cadence, and district density

Backbone bridges now derive their decks, rails, ramps, and painted markings from the same road centerline spans used by the survey. The renderer clips each span against half-tile chunk boundaries. The seam tests compare deck and rail vertices on both sides of a diagonal crossing. Bridge collision and save data use the same drivable tiles. Riverbanks and unmatched county or legacy bridges still use raster terrain and tile geometry.

For the current road surveys, the offscreen runner was paced at 120 Hz to leave room to measure the 16.67 ms frame interval target. The AMD Ryzen AI Max+ 395 workstation rendered through Vulkan on its Radeon 8060S. These are observed headless frame intervals, including runner pacing, on two routes at speeds up to 27 m/s.

| Native survey | Frame interval p95 | Stream and mesh CPU p95 | Coverage checks / gaps |
| --- | ---: | ---: | ---: |
| Seed 731, 2,629 m | 9.43 ms | 1.51 ms | 17,450 / 0 |
| Seed 20261117, 1,334 m | 9.41 ms | 1.60 ms | 8,488 / 0 |

Both drives peaked at 31 resident chunks, completed the route, and restored the arrival save. The individual frame intervals reached 35.8 ms and 35.6 ms respectively. Reports and five captures per run are in `local/evidence/road-v4-731-survey/` and `local/evidence/road-v4-20261117-coastal/`. The workspace passed 58 default tests, and the separate release audit checked 44,935,059 backbone route tile visits.

The district inventory samples 144 nonoverlapping 400 × 400 m windows across three seeds and six tiers. It covers 23.04 km² of selected centers, suburban rings, and settlement-free countryside. There are 17,085 unique entrances and 35,968 navigable floor plans in those windows.

| Tier | Building entrances/km² | Footprint share |
| --- | ---: | ---: |
| Metro core | 1,403 | 25.2% |
| Metro suburb | 1,214 | 19.5% |
| Regional center | 954 | 23.0% |
| Town center | 596 | 21.2% |
| Village center | 282 | 13.6% |
| Countryside | 0 | 0% |

Entrances, navigable floors, and dwelling units measure different things. Dwelling counts need unit-level room programs. The selected countryside windows are evidence of the missing farmstead program, and statewide density needs area-weighted coverage across the territory. Reproduce the inventory with `cargo run --quiet --release --locked -p worldgen --example district_inventory`. The local table is `local/evidence/district-inventory-v4.csv`.

### Version 5 regional geography and workshop routes

The eastern lake spans about 84 km of latitude. On seed 731 it covers 1,863.44 km² of the 144,000 km² envelope. The whole-atlas survey samples 576,000 one-metre tile positions on a 500 m grid and measures 1.46% water cover. The lake sits outside the dry settlement catchments and trunk-road set-back. River and lake rendering now grades soil, shallow water, and grass across the bank and stops crop rows at the verge. The release backbone audit verified 45,077,223 road and bridge tile visits across seeds 42, 731, and 20261117. The county audit found 6,118 usable approaches out of 6,130 and verified all 499,024 tile visits along their centerlines after the lake and farm overlays.

The farmstead planner assigns the 3 seeds 38,262, 37,088, and 39,418 sites respectively. Each site has a working driveway, yard, farmhouse, and shed. The uniform countryside windows still observed zero entrances across their combined 3.84 km². The farm count comes from the exact site inventory, and the windows show how easily sparse road frontage escapes a coarse sampling grid. Seed 731's separate native farm route walks 47 steps from the county road into the sleeping room, then reloads the same tile and the open door. The separate shore route walks 26 steps to the bank and verifies that its water tiles match the atlas.

The workshop survey found both portal graphs in a 15 × 15 chunk window at each of the three metro starts. Fourteen workshops fit the program in these windows. The earlier version still restores the saved upstairs position of the original seed-731 stair survey. Version 5 ground doors at chunk boundaries agree across the full floor plan, point queries, and streamed chunks.

| Native workshop | Storage access | Ground chunks walked | Walkable loft and ground tiles | Internal doors retained after reload |
| --- | --- | ---: | ---: | ---: |
| Seed 731 | Service passage | 3 | 74 / 108 | 3 |
| Seed 42 | Work bay | 2 | 45 / 90 | 2 |

Both workshop routes enter storage, climb to the partial mezzanine, save and reload upstairs, then descend. Seed 731 uses identical save bytes in the Survey and Coastal kits. The native records cover two workshop layouts and ground-level farm and shore exploration. Dwelling units, apartment floor variation, and continuous travel between these scenes remain open.

The version 5 Coastal road survey drove 1,334 m from Village 756 through farmland and over a bridge. It sampled 8,486 frames with complete view coverage and restored the arrival save. P95 frame interval was 9.45 ms at a 120 Hz headless runner cadence, with P95 stream and mesh CPU time of 2.05 ms and a maximum frame interval of 36.8 ms. The run peaked at 31 resident chunks. Formatting, strict Clippy, and all 68 default tests passed. The full backbone audit ran separately in release mode.

```powershell
.\tools\dev.ps1 -Action WorkshopDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action WorkshopDemo -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action WorkshopDemo -Seed 42 -Kit survey
.\tools\dev.ps1 -Action FarmDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action ShoreDemo -Seed 731 -Kit coastal
.\target\debug\sandbox.exe --tour --seed 20261117 --kit coastal --capture local/evidence/road-v5-20261117-coastal
py -3 tools/region_survey.py --seed 731 --output local/evidence/region-survey-v5-731
```

See `local/evidence/workshop-731-survey/`, `local/evidence/workshop-731-coastal/`, `local/evidence/workshop-42-survey/`, `local/evidence/farm-731-survey/`, `local/evidence/shore-731-coastal/`, and `local/evidence/road-v5-20261117-coastal/` for native screenshots and route reports, and `local/evidence/district-inventory-v5.csv` for the sampled district windows.

### Version 6 dwellings, commerce, and urban circulation

A dwelling record names a private entrance by horizontal coordinate and signed level and lists its private room cells on that floor. Apartments align a shared lobby, stairwell, and bypass while a separate seed key chooses one or two flats per floor where the lot has enough depth. Fitted single-storey houses use living, kitchen, sleeping, and bath spaces while retaining detached setbacks. A fitted shop gives its sales room a stockroom and its upstairs flat an independent door to the street. The legacy plans cover parcels whose original wings, height, or clearance fall outside these programs. The mission lot retains its earlier room plan and cache route.

The 144 district windows have the same entrance and footprint counts as the version 5 survey. The new program inventory counts the complete building's dwellings by its main street entrance. The table reports explicit dwelling records per square kilometre of sampled windows. Legacy floor plans and rural farm houses are still outside the unit counts.

| Sampled tier | Building entrances/km² | Explicit dwellings/km² | Buildings with dwellings in the sample |
| --- | ---: | ---: | ---: |
| Metro core | 1,403 | 4,104 | 3,822 |
| Metro suburb | 1,214 | 374 | 1,436 |
| Regional center | 954 | 2,208 | 2,680 |
| Town center | 610 | 271 | 1,040 |
| Village center | 285 | 134 | 514 |

The sampled programs contain 27,230 explicit dwellings across 9,492 buildings. The sample includes 3,109 shops with independent upstairs dwellings and 1,778 apartment buildings whose upper floors vary in dwelling count. Use the full `local/evidence/district-inventory-v6.csv` for parcel, height, counted housing, and area coverage. These selected windows cover 23.04 km² across the three seeds.

The seed-731 Bevy apartment run enters a four-floor, seven-dwelling building through the shared lobby. On the first upper floor, it tests the closed door, opens one dwelling, saves and reloads inside, and verifies that the neighbor remains closed. The Survey and Coastal runs produce identical apartment save bytes. The mixed-use run walks into the retail stockroom, returns to the street, uses the independent stair entrance, and saves and reloads inside the upstairs dwelling. Both buildings span two chunks. Both routes descend and return outside. Runtime tests also open a door on one level while a second door at the same `(x, y)` stays closed, reject invalid or duplicate edits, and reproduce the stored version 5 workshop save byte for byte. All 75 default tests, formatting, and strict Clippy pass.

The metro route stays in one settlement and follows the stitched arterial across the urban-to-suburban boundary. The road audit checks every metre of the selected routes on seeds 42, 731, and 20261117. Native surveys drove 1,686 m on seed 731 and 1,129 m on seed 42. They restored both arrival saves, recorded zero coverage gaps across a combined 20,537 sampled frames, and peaked at 31 resident chunks. The headless runner used a 120 Hz cadence. P95 frame interval was 9.48–9.51 ms, P95 stream and mesh CPU time was 1.79–1.86 ms, and the longest observed frame was 35.71 ms. The current release backbone audit passes all 45,077,223 sampled road and bridge tile visits. The captures show apartment blocks giving way to shorter buildings. Diagonal asphalt edges and sparse frontage detail still limit the streetscape.

```powershell
.\tools\dev.ps1 -Action ApartmentDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action ApartmentDemo -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action ShopDemo -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action MetroTour -Seed 731 -Kit survey
.\tools\dev.ps1 -Action MetroTour -Seed 42 -Kit coastal
cargo run --quiet --release --locked -p worldgen --example district_inventory
```

Native captures and reports are in `local/evidence/housing-apartment-731-survey/`, `local/evidence/housing-apartment-731-coastal/`, `local/evidence/housing-shop-731-coastal/`, `local/evidence/metro-731-survey/`, and `local/evidence/metro-42-coastal/`.

### Regional housing and finished surfaces

Each detached house and farmhouse now declares one dwelling, including homes that retain the earlier floor plans. The record uses the street door and the private rooms on the entrance level. Apartment and mixed-use layouts use their existing explicit unit records. A shed remains a farm working building. These inventory changes preserve v6 geometry and saved state.

The regional audit partitions the settlement catchments into 250 × 250 m cells. Each building counts once by its main street entrance. The survey draws 48 cells from each of seven strata, including cells near catchment boundaries, and weighs the results by the size of each stratum. It adds both buildings and the one farmhouse dwelling from every validated farmstead. The 336 sampled settlement cells cover 21 km² per seed. Sampling errors are one standard error from the spatial sample, with a finite-population correction applied within each stratum. Each sample contained explicit records for all observed apartment buildings.

| Seed | Estimated buildings | Estimated dwellings | Dwelling standard error | Exact farmsteads |
| --- | ---: | ---: | ---: | ---: |
| 42 | 3,044,251 | 3,454,893 | 79,638 | 38,262 |
| 731 | 3,062,778 | 3,459,435 | 41,962 | 37,088 |
| 20261117 | 2,973,376 | 3,339,697 | 43,905 | 39,418 |

The generated range is 62–64% of the 5,426,429 housing units recorded for Illinois in the 2020 Census. That gives an order-of-magnitude reference for the original region. On seed 731, the metro suburban ring and the belts of regional centers already account for about 1.95 million dwellings, so more multifamily frontage in those areas can be measured separately from the farming settlements. To close the 1.97 million seed-731 gap, a program yielding five to seven additional units per changed lot would require about 280,000–394,000 changed lots. The next parcel pass should use actual lots that can fit the larger program and confirm the resulting density with the same survey. [2020 Census Illinois profile](https://www2.census.gov/geo/maps/DC2020/Profiles20/2020_State_Profile_Illinois.pdf)

The projected surface survey queries one seeded one-metre tile in each 500 × 500 m grid cell after roads, plots, farmsteads, and water are materialized. Across 576,000 queries per seed, fields cover 57.42–60.51%, forest 10.34–16.22%, water 1.46–1.53%, road and bridge surfaces 1.04–1.07%, and building footprints 0.43–0.46%. Tile coverage measures horizontal area. The centerline mileage still needs a deduplicated inventory of the overlapping street, county, and stitched networks.

```powershell
cargo run --quiet --release --locked -p worldgen --example regional_density
py -3 tools/region_survey.py --projected --seed 731 --output local/evidence/region-surfaces-731
```

See `local/evidence/regional-density-v6.csv`, `local/evidence/district-inventory-v6-all-houses.csv`, and `local/evidence/region-surfaces-731/survey.json` for the aggregate, district, and physical cover records.

### Arterial and street frontage presentation

The Bevy client draws diagonal shoulders and lane dashes from the same stitched road axes used for movement. It clips each piece to its owning tile, phases dashes along the complete axis, and leaves room for intersecting roads and bridge decks. Surface padding covers stair-stepped raster corners while the atlas collision retains its one-metre tiles. Crop rows and loose ground cover stop wherever an analytic shoulder occupies the land tile.

Street entrances now draw short approaches through clear ground to the existing sidewalk. A mixed-use building can present separate approaches for the shop and the dwelling. Apartments use hedges and planters, detached houses use small gardens or trees, and shopfronts use facade boxes where the sidewalk touches the building. Each entrance's chunk owns the complete visual approach. The shop walkthrough still visits the stockroom and separate stair, and its upstairs save matches the earlier v6 run byte for byte.

The updated Bevy routes cover 1,686 m from metro core to suburb and 1,334 m from village to farmland across a river. Both restore their arrival saves with zero missing streamed views across a combined 20,721 frames. The native metro run uses the same route and saves the same arrival bytes as the previous v6 run. On the Radeon 8060S host at a 120 Hz headless cadence, the new runs recorded 9.50–9.52 ms P95 frame intervals and 1.82–1.95 ms P95 stream and mesh CPU time. The longest frame interval was 33.54 ms. Both runs recorded zero mesh backlog and peaked at 31 resident chunks.

```powershell
cargo build --locked -p bevy_client --bin sandbox
.\target\debug\sandbox.exe --metro-tour --seed 731 --kit survey --capture local/evidence/metro-frontage-731-survey
.\target\debug\sandbox.exe --tour --seed 20261117 --kit coastal --capture local/evidence/road-frontage-20261117-coastal
.\target\debug\sandbox.exe --housing-demo shop --seed 731 --kit coastal --capture local/evidence/shop-frontage-731-coastal
```

### Version 7 suburban infill and road inventory

The infill pass evaluates detached lots outside the metro and regional centers' innermost third. Lots within 240 m of a stitched road axis and lots on selected grid streets receive different uptake probabilities. A candidate keeps the v6 street door and encloses the earlier footprint. It also needs room for its larger footprint, a shared stair, and private bath and kitchen areas. Sites that would intrude on water, roads, or reserved crossings retain the detached plan. Four-storey buildings fit six or seven dwellings. Five-storey buildings fit eight or nine. The loader can still regenerate v6 worlds to restore legacy saves.

The area-weighted survey used 144 cells in each of seven strata, covering 63 km² per seed, plus the exact catalogue of farmsteads. The revised uptake probabilities are 55% near stitched axes and 48% along eligible grid streets. Both held-out seeds use those same probabilities. The reference count is 5,426,429 housing units in the 2020 Illinois Census. [2020 Census Illinois profile](https://www2.census.gov/geo/maps/DC2020/Profiles20/2020_State_Profile_Illinois.pdf)

| Seed | Estimated buildings | Estimated dwellings | Dwelling standard error |
| --- | ---: | ---: | ---: |
| 42 | 3,033,816 | 5,589,205 | 107,313 |
| 731 | 3,025,275 | 5,357,931 | 109,779 |
| 20261117 | 2,989,072 | 5,210,301 | 102,150 |
| 573114, held out | 2,581,420 | 4,317,949 | 86,228 |
| 20250823, held out | 3,118,614 | 5,860,644 | 127,449 |

The held-out spread exceeds the within-seed sampling errors. The metro core and suburb cover about 1,019 km² in seed 573114 and 1,360 km² in seed 731. This changes the area available for dense housing. The seed-731 surface survey increased building footprint hits from 2,625 to 2,714 out of 576,000. The sample's water, road, and field counts agreed across v6 and v7.

Each of the 144 matched district windows retains its v6 entrance count. The 24 metro suburban windows now contain 530 apartment buildings, 3,233 detached houses, and 7,843 dwellings. The same windows contained 3,763 detached houses and 4,212 dwellings in v6. This selected-window survey provides a paired streetscape baseline for later interior changes.

The road inventory merges collinear spans, then samples the composited terrain and its road ownership on two phases along each weighted Euclidean interval. It includes stitched, county, county approach, and municipal centerlines and counts shared alignments once. It estimates 250,548–251,932 km across the three pilot seeds. Seed 731 totals 250,922 km, of which 222 km are bridges. Reducing the maximum interval from 64 m to 32 m changed its estimate by 9.4 km. The scope excludes farm drives, sidewalks, and the expedition relay road. [FHWA road lengths](https://highways.dot.gov/media/197971)

Native Bevy runs entered four-storey and five-storey infill buildings spanning two chunks. At the selected sites, 120 × 120 m windows contained 65 and 58 dwellings. The runs opened one upper dwelling, restored it from a save while the neighboring flat stayed closed, and descended to the street. A runtime test walks all four flights of a five-storey plan, saves by the top-floor private door, reloads, and descends. The seed-731 metro survey drove 1,686 m, restored the arrival save, and saw zero coverage gaps over 12,252 frames. On the Radeon 8060S at 120 Hz, native p95 frame interval was 9.49 ms and p95 streaming and mesh CPU time was 2.13 ms. The walkthrough shows some occlusion of the selected interior by a neighboring roof. Formatting, Clippy with warnings denied, all 87 default tests, and the release audit of 45,077,223 road and bridge tile visits passed.

```powershell
.\tools\dev.ps1 -Action InfillDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action InfillDemo -Seed 573114 -Kit coastal
cargo run --quiet --release --locked -p worldgen --example regional_density -- --cells 144 42 731 20261117 573114 20250823
cargo run --quiet --release --locked -p worldgen --example district_inventory
cargo run --quiet --release --locked -p worldgen --example road_inventory
cargo run --quiet --release --locked -p worldgen --example road_inventory -- --step 32 731
```

See `regional-density-v7.csv`, `district-inventory-v7.csv`, `road-inventory-v7.csv`, `road-inventory-v7-731-32m.csv`, `housing-infill-731-survey/`, `housing-infill-573114-coastal/`, and `metro-v7-731-survey/` under `local/evidence/`.

### Version 8 detached houses and roof setbacks

The detached-house compiler fits the two-storey houses that remain after v7 infill. Existing entrances, ground footprints, the mission lot, and one dwelling per house carry through to the new version. Each signed block has a seeded family preference, which 55% of its lots try first. Other lots start from a parcel-specific family. A fit checks the body, any rear wing, stair clearance, and the service cell. The partition and furnishing passes have their own seed keys. Fixtures leave door approaches and circulation clear. Ground and upper furnishings block movement in fitted houses.

The renderer uses each floor's actual coverage. It draws gables above the upper envelope and lower shed roofs over exposed ground-floor wings and setbacks. The upper envelope covers the stair openings. Upper cutaways retain the lower roofs and show the stairs with railings. A mesh test joins both roof elevations across a signed chunk seam and checks their shared positions across detail levels. The same whole-building plan produces point queries, chunk tiles, and storey traversal. The loader restores an archived version 7 upstairs apartment save byte for byte.

The paired audit uses 96 identical 400 × 400 m windows from metro suburbs, regional centers, towns, and villages on seeds 42, 731, and 20261117. It compares the same 3,070 street entrances with two-storey detached houses. Its graph counts use room roles, open connections, doors, street access, and stairs. Its geometric counts normalize the complete floor stack under translation, rotation, and reflection. Furnishings and art are outside both fingerprints.

| Measure in the paired sample | V7 | V8 |
| --- | ---: | ---: |
| Distinct room-and-door graphs | 3 | 7 |
| Houses in the largest identical graph group | 2,654 | 801 |
| Distinct occupied floor stacks | 697 | 1,378 |
| Distinct typed room partitions | 1,060 | 1,905 |
| Houses with upper omissions beyond the stair treads | 0 | 2,481 |

All 3,070 candidates fit in the paired windows. The audit found 589 center-hall, 1,482 side-hall wing, and 999 rear-stair plans. All have a reachable upstairs floor. Across the full sample, the median ground area left uncovered by the upper storey is 20 m² and the 90th percentile is 96 m². Sites that do not fit a family can use the earlier house program. The geometry counts include variation in dimensions, partitions, and aligned floor coverage within a single graph. All 50 rows of the seed-731 regional density survey agree with the v7 run after accounting for the generator version field, including the estimate of 5.36 million dwellings.

Native seed-731 walkthroughs entered all three families from the sidewalk, visited the living room and kitchen, opened an upstairs bedroom, saved and reloaded, and returned to the sidewalk. The plans span two to four chunks and resolve identically from all verified chunks. The selected center-hall, side-hall, and rear-stair houses cover 0, 7, and 47 m² of ground footprint with lower roofs. Both art kits produced identical rear-stair save bytes. A neighboring apartment obscures part of the seed-731 center-hall facade and cutaway from the current camera angle. A second center-hall visit in a seed-42 town shows the full-width upper layout more clearly.

The v8 metro drive used the same 1,686 m route as v7 and restored the arrival save. At 120 Hz on the Radeon 8060S, the run had zero coverage gaps across 12,239 frames, a 9.51 ms p95 frame interval, and a 2.16 ms p95 stream and mesh CPU time. It peaked at 31 resident chunks and recorded no mesh backlog.

```powershell
cargo run --quiet --release --locked -p worldgen --example house_diversity
cargo run --quiet --release --locked -p worldgen --example regional_density -- --cells 144 731
.\tools\dev.ps1 -Action HouseDemo -HouseFamily center-hall -Seed 731 -Kit survey
.\tools\dev.ps1 -Action HouseDemo -HouseFamily center-hall -Seed 42 -Kit survey
.\tools\dev.ps1 -Action HouseDemo -HouseFamily side-hall-wing -Seed 731 -Kit survey
.\tools\dev.ps1 -Action HouseDemo -HouseFamily rear-stair -Seed 731 -Kit survey
.\tools\dev.ps1 -Action HouseDemo -HouseFamily rear-stair -Seed 731 -Kit coastal
cargo build --locked -p bevy_client --bin sandbox
.\target\debug\sandbox.exe --metro-tour --seed 731 --kit survey --capture local/evidence/metro-v8-731-survey
```

See `house-diversity-v8-v7.csv`, `regional-density-v8-731.csv`, and the `house-*-731-*`, `house-center-hall-42-survey/`, and `metro-v8-731-survey/` capture directories under `local/evidence/`. Formatting, strict Clippy, 94 workspace tests, and four focused tests for the audit example pass.

#### View-dependent cutaways

The compiled `zombie.iso.fboRenderChunk.FBORenderCutaways` tracks the active room in `checkPlayerRoom` and derives foreground building and roof ownership separately in `CalculateBuildingsToCollapse`. `IsoGridOcclusionData.GetBuildingFloorsProjectedOnSquare` maps projected grid samples to affected floors. `checkHiddenBuildingLevels` applies a per-view height limit to the affected building. `checkOccludedRooms` also tests wall groups by storey. Inspect these calls with `javap -classpath projectzomboid.jar -p -c` from the install root.

The Bevy client samples up to six on-screen points on the explorer's connected room floor, within ten tiles of the explorer. It tests an orthographic ray fan against nearby bounds and then the actual exterior mesh triangles. Each affected building gets a minimum hidden storey. That building ID and storey apply across chunks. Ground facades continue to render, and the actor cue remains available where a ground wall still blocks the explorer. The solver can reuse a result while its camera, probes, candidate assets, and local transforms agree. Leaving the interior restores the full exteriors.

The native seed-731 kitchen comparison holds the camera, player, projection, and save state fixed. It hides eight upper and roof pieces starting at storey index 4 of the neighboring apartment at `(46821, -203408)`. That apartment's lower pieces and the other in-frame building at `(46837, -203405)` keep their earlier visibility. The room, explorer, and staircase are visible in the enabled capture. The apartment's exterior returns on the street, and the upstairs save matches the earlier v8 walkthrough byte for byte. The active solver took 59.8 µs at p95 over its last 256 active frames and 213 µs at maximum during this walkthrough. These timings exclude room probe selection, applying visibility, and rendering.

The native drives sampled the layered meshes outdoors with the same 120 Hz runner and Radeon 8060S Vulkan adapter. Neither drive issued room rays. Each peaked at 31 resident chunks with zero mesh backlog and restored its arrival save. The metro's arrival bytes match the earlier v8 run. The rural route crosses 36 traversable bridge tiles.

| Drive | Distance | Frames with missing streamed coverage | Frame interval p95 | Stream and mesh p95 | Exterior layers at peak | Peak sampled exterior mesh payload |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Seed 731 metro to suburb | 1,686 m | 0 of 12,250 | 9.54 ms | 2.30 ms | 337 | 4.84 MiB |
| Seed 20261117 village to fields and bridge | 1,334 m | 0 of 8,483 | 9.49 ms | 1.99 ms | 40 | 1.07 MiB |

The payload inventory sums resident exterior vertex and index bytes every 120 sampled frames. It covers exterior mesh data and excludes allocator capacity, materials, terrain, and total GPU memory. Formatting, strict Clippy, and all 99 workspace tests pass.

```powershell
cargo build --locked -p bevy_client --bin sandbox
.\target\debug\sandbox.exe --housing-demo center-hall --seed 731 --kit survey --capture local/evidence/house-foreground-731-survey
.\target\debug\sandbox.exe --metro-tour --seed 731 --kit survey --capture local/evidence/metro-foreground-731-survey
.\target\debug\sandbox.exe --tour --seed 20261117 --kit coastal --capture local/evidence/rural-foreground-20261117-coastal
```

See `local/evidence/house-foreground-731-survey/` for `foreground-ground-disabled.png`, `foreground-ground-enabled.png`, and the native verification report. The driving reports are in `metro-foreground-731-survey/` and `rural-foreground-20261117-coastal/` under `local/evidence/`.

### Version 9 cellars under existing buildings

The cellar generator adapts the fitted-module approach observed in the shipped Java. Version 9 tries a cellar on 35% of fitted workshop parcels and 14% of fitted two-storey detached-house parcels. The seed draws the candidates by parcel. The entire foundation must be outside the river channel, floodplain, lake, and wet bank. The mission lot remains reserved. The host keeps its exterior footprint, street door, above-grade storeys and stairs, and dwelling count.

The two original modules are a 10 × 5 m utility room and store, and a 7 × 7 m utility room with two separately closable stores. The fitter chooses a local origin and cardinal direction, tests both lateral orientations against the host footprint, and reserves the same three stair tread coordinates in both levels. The grade tread cells become actual openings. The fitter rejects openings that interfere with furniture, an existing door approach, the upstairs flight, or connectivity on the grade floor. The lower floor has its own walls, storage doors, and furnishings. In the focused geometry sample, 302 of 304 fitted detached parcels and all 97 workshops accepted a module.

The simulation looks up floor plans by signed level. On the street floor the cellar opening blocks a normal step. Descending from the grade landing uses the generated flight to level −1. Doors below grade share the save's signed door list with upstairs doors and are keyed by position and level. The loader validates regenerated support and doors against the recorded generator version. Regression tests reject a save suspended over a stair opening, an unavailable level, and duplicate signed door edits. The archived native v8 house save restores byte for byte.

The camera tilts to a steeper orthographic angle below grade. The renderer projects cellar coverage toward that camera up to the surface. The horizontal offset is the camera's horizontal vector multiplied by the ratio of cellar depth to camera height. It rounds the swept bounds outward to tiles and intersects them with the foundation. The resulting section reveals the soil, retaining walls, stair, and furnished rooms at their signed elevation while the surrounding ground remains visible.

The paired district inventory samples 144 windows on seeds 42, 731, and 20261117. It found 509 detached-house cellars and 285 workshop cellars. Of those 794 plans, 387 cross a chunk seam. The windows contain 15,713 m² of clipped below-ground room coverage. Entrance, ground footprint, and dwelling counts agree with the existing paired windows. All 50 rows of the seed-731 v8 and v9 regional density surveys agree after removing the generator version field. The regional estimate remains about 5.36 million dwellings.

The native seed-731 town workshop and seed-573114 center-hall house use the 49 m² split-store module. The seed-42 metro workshop uses the 50 m² utility-store module. Each walk uses a grade stair opening, opens a door below grade, crosses a chunk seam in the cellar in each direction, and saves and reloads at level −1 before returning to the same sidewalk tile. The Survey and Coastal runs for seed 731 produce identical save bytes.

The v9 workshop loft walkthrough and the center-hall foreground comparison also pass through their normal entry points. The foreground comparison again hides eight blocking roof and upper-wall pieces with a matched camera and save state. Formatting, strict Clippy, all 106 workspace tests, and the district inventory's point-to-chunk check pass.

The v9 metro drive took the same 1,686 m route and restored its arrival save. It recorded zero coverage gaps over 12,243 frames and zero mesh backlog, with 31 resident chunks at peak. On the 120 Hz Radeon 8060S run, the p95 frame interval was 9.50 ms and p95 streaming and mesh time was 2.24 ms.

```powershell
cargo run --quiet --release --locked -p worldgen --example district_inventory
cargo run --quiet --release --locked -p worldgen --example regional_density -- --cells 144 731
.\tools\dev.ps1 -Action CellarDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action CellarDemo -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action CellarDemo -Seed 42 -Kit survey
.\tools\dev.ps1 -Action CellarDemo -Seed 573114 -Kit coastal
cargo build --locked -p bevy_client --bin sandbox
.\target\debug\sandbox.exe --metro-tour --seed 731 --kit survey --capture local/evidence/metro-v9-731-survey
```

See `district-inventory-v9.csv`, `regional-density-v9-731.csv`, the `cellar-v9-*` native capture directories, and `metro-v9-731-survey/` under `local/evidence/`.

### Version 10 shops beneath apartment stacks

Version 10 applies a mixed-use room program to fitted apartment parcels within one third of the settlement radius in metro and regional centers. Both sides of every third east–west grid street share the same collector selection. Near a stitched arterial, more parcels can qualify. The seed tests 82% of eligible collector parcels and 90% of eligible arterial parcels. A candidate needs room for a separate sales floor, closed stockroom, rear dwelling, and two clear steps from the retail entrance to sidewalk pavement.

The fitter keeps the original building ID, housing entrance, shared stair, massing, footprint, and dwelling count. A new stepped party wall separates the shop from the private circulation. In buildings that previously had two grade dwellings, the plan retains one rear grade dwelling and fits an additional unit by splitting one previously single upper floor. This demonstrates a different program and partition inside an existing stack. A façade can express the commercial use with a glazed frontage, plinth, and canopy while leaving the connected floor plans independent of the art kit.

| Paired sample | Windows | Stacked shops | Shopfront width | Sales room area | Stacked shops with a same-row neighbor within 32 m |
| --- | ---: | ---: | ---: | ---: | ---: |
| Metro core | 24 | 452 | 2,117 m | 12,885 m² | 281 |
| Regional center | 24 | 678 | 4,665 m | 31,732 m² | 301 |

All 144 paired windows retain their v9 primary entrances, footprint areas, and dwelling counts. New frontage totals assign each building to the window containing its original residential entrance. The neighbor check considers only other sampled shopfronts on the same building frontage row. All 50 paired seed-731 regional density rows agree after omitting the generator version.

The native seed-731 building spans two chunks and has five floors, nine dwellings, a 32 m² sales room, and a 16 m² stockroom. A 70-step route opens the stockroom, enters the separate residential lobby, climbs, and saves and reloads inside a private dwelling. Both street doors can be open without connecting the shop to the lobby inside the building. The Survey and Coastal captures produce byte-identical saves. The archived v9 native cellar save also restores byte for byte. Formatting, strict Clippy, all 114 workspace tests, and the district inventory check pass. The separate full road-surface audit remains opt-in.

The seed-731 metro drive follows the same 1,686 m route as v9 and restores the arrival save. It recorded zero visible coverage gaps and zero mesh backlog over 12,236 sampled frames, with 31 resident chunks at peak. On the 120 Hz Radeon 8060S run, p95 frame interval was 9.54 ms and p95 streaming and mesh CPU time was 2.31 ms.

```powershell
.\tools\dev.ps1 -Action RetailStackDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action RetailStackDemo -Seed 731 -Kit coastal
```

See `district-inventory-v10.csv`, `regional-density-v10-731.csv`, `metro-v10-731-survey/`, and `retail-stack-v10-731-*/` under `local/evidence/`.

### Version 11 recessed apartment storeys

The compiler fits a recessed top floor to an existing apartment stack. It tries a rear strip, a side strip away from the stair, or both. A single edge can move 1–3 m. A paired inset moves each edge by 1–2 m. The fit reserves the stair and both landings, then adjusts the top walls, room dimensions, and fixtures. It retains the lower floors, height in storeys, dwelling count, footprint, and any grade shop and stockroom. The initial seeded draw tries 72% of fitted core parcels and 48% elsewhere in metro and regional settlements. A failed candidate keeps its earlier layout.

Bevy derives each upper wall from that storey's occupied mask. Each column gets a roof at the elevation above its last occupied floor. A lower roof stays visible beneath an active cutaway while the modified top floor remains accessible through the same stair. Internal stair openings remain within the envelope.

| Paired district sample | Fitted apartments | Recessed tops | New exposed roof | Distinct massing v10 → v11 | Distinct typed partitions v10 → v11 | Distinct portal graphs v10 → v11 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Metro core | 2,867 | 2,066 | 75,263 m² | 133 → 853 | 1,725 → 2,323 | 84 → 154 |
| Metro suburb | 530 | 233 | 6,763 m² | 69 → 183 | 271 → 357 | 4 → 4 |
| Regional center | 1,385 | 975 | 41,287 m² | 144 → 717 | 1,072 → 1,307 | 71 → 71 |

The audit matches 144 windows on seeds 42, 731 and 20261117. All retain the same primary entrances, ground footprints, dwelling counts, traversable floor counts, and stacked shopfront counts. No sampled apartment gains unsupported top coverage. The structural portal graph uses connected same-role room cells, doors, both street entrances where present, and signed stair links. The footprint fingerprint keeps internal stair openings within the massing and normalizes translation, rotation, and reflection. Among 2,326 consecutive metro-core apartment pairs on the same frontage row and within 32 m, exact massing repeats fell from 36 to 3. The 50 seed-731 regional density rows agree with v10 after omitting the generator version.

The native seed-731 walkthrough climbs three flights to a four-storey building's recessed 144 m² top floor. The 176 m² floor below supports the exposed 32 m² roof strip. It opens a private dwelling, verifies that a normal step through the new exterior wall cannot reach the roof, saves and reloads upstairs, then returns to the same sidewalk. The whole plan agrees across both intersecting chunks. Survey and Coastal produce byte-identical saves. The archived native v10 storefront save also restores byte for byte, including edits to both grade and upper doors. Formatting, strict Clippy, 122 workspace tests, and both focused audit examples pass.

The seed-731 metro drive follows the same 1,686 m route as v10 and restores the arrival save. It records zero coverage gaps and zero mesh backlog over 12,236 sampled frames, with 31 resident chunks at peak. On the 120 Hz Radeon 8060S run, the p95 frame interval is 9.54 ms and p95 streaming and mesh CPU time is 2.34 ms.

```powershell
cargo run --quiet --release --locked -p worldgen --example district_inventory -- --version 10
cargo run --quiet --release --locked -p worldgen --example district_inventory -- --version 11
.\tools\dev.ps1 -Action SetbackDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action SetbackDemo -Seed 731 -Kit coastal
```

See `district-variety-v10.csv`, `district-variety-v11.csv`, `regional-density-v11-731.csv`, `metro-v11-731-survey/`, and `apartment-setback-v11-731-facing-*/` in `local/evidence/`.

### Version 12 downtown podiums and towers

The metro's tall-building district extends 1,050 m from its center. Parcel draw probability and the ordinary height ceiling decline with radius, with a 160 m inner plateau. Three-by-three block precincts share a small height preference and each parcel has its own draw. Fit-ready apartments can add occupied storeys up to a total of 7–12. Within 440 m of the center, qualifying blocks can join two neighboring apartment frontages facing the same street into one broader 13–16-storey landmark. The planner checks the complete replacement footprint against water, roads, settlement bounds, and existing mission placement before reserving it. Point and chunk queries use the same reserved landmark lots.

The original height model uses `c = floor(100 × (1,050 − max(distance, 160)) / 890)` inside the tall district. An ordinary parcel's draw threshold is `12 + floor(36 × c / 100)` percent, plus nine percentage points near a stitched arterial. The height ceiling is `7 + floor(5 × c / 100)`. The block and parcel rolls can reduce that ceiling by up to two storeys, with seven as the minimum for a successful tower fit. Inner blocks try consolidation at 62% near an arterial and 34% elsewhere. The ground frontage and complete fitted plan must pass before two parcels are replaced.

The existing lower programme can carry retail under separate residential access. A shared stair extends through every inhabited floor. The occupied tower plate keeps the stair core, can step back from one or two plinth edges, and fits one or two furnished dwellings per added level. A further cap can reduce the top floor. Bevy builds street-level podium bays, vertical shaft glazing, and crowns from the real stack coverage. Lower terraces remain visible in upper-floor cutaways.

The downtown audit covers 75 matched 400 × 400 m windows on seeds 42, 731 and 20261117. The inner 3 × 3 windows and the surrounding ring are counted separately for each seed. Each window counts buildings and dwellings by the primary entrance.

| Sample | 7–9 storeys | 10–12 storeys | 13–16 storeys | Dwellings v11 → v12 |
| --- | ---: | ---: | ---: | ---: |
| Downtown center, 27 windows | 799 | 368 | 97 | 18,136 → 25,960 |
| Downtown ring, 48 windows | 964 | 0 | 0 | 32,442 → 36,100 |

The 97 joined podiums reduce the primary entrance count by 97 and add 8,391 m² of built footprint in the center sample. The ring retains its entrance count and footprint. Across both samples, 2,200 towers have a reduced upper plate, 829 have independent grade storefronts, and no sampled apartment top gains unsupported coverage. The 144 existing district windows retain entrance, ground footprint, dwelling, and traversable floor counts. Their metro probes sample farther from the center than the new downtown grid. The seed-731 regional survey estimates 5.363 million declared dwellings with a standard error of about 110,000 dwellings.

The native seed-731 walkthrough enters a 10-storey, 15-dwelling tower two chunks wide. Floors 1–4 have 252 m² footprints, floors 5–9 have 216 m², and the top floor has 198 m². The 160-step route climbs nine flights, tests the wall at an exposed roof edge, reloads inside a private top-floor dwelling, and returns to its original sidewalk. The Survey and Coastal walkthrough saves agree byte for byte. The native v11 recessed-apartment save also restores byte for byte. Formatting, strict Clippy, 131 workspace tests, and nine focused audit tests pass.

The seed-42 walkthrough verifies an 11-storey tower with 11 dwellings. The footprint steps from 216 to 192 to 160 m². The 178-step route traverses all ten flights in both directions and restores the upper dwelling.

The 1,597 m native downtown drive starts near six towers, with a nearby maximum of 13 storeys. The arterial, district edge, and mid-rise arrival probes reach nine, seven, and five storeys, respectively. The drive restores the arrival save and records zero missing frames in the stream coverage check and zero mesh backlog over 13,277 sampled frames. On the 120 Hz Radeon 8060S run, it peaks at 31 resident chunks and 517 exterior layers. The p95 frame interval is 9.52 ms and p95 streaming and mesh CPU time is 2.87 ms.

```powershell
cargo run --quiet --release --locked -p worldgen --example district_inventory -- --version 11 --downtown
cargo run --quiet --release --locked -p worldgen --example district_inventory -- --version 12 --downtown
.\tools\dev.ps1 -Action TowerDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action TowerDemo -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action TowerDemo -Seed 42 -Kit survey
.\tools\dev.ps1 -Action DowntownTour -Seed 731 -Kit survey
```

See `downtown-inventory-v11.csv`, `downtown-inventory-v12.csv`, `district-variety-v12.csv`, `regional-density-v12-731.csv`, `tower-v12-731-*/`, and `downtown-v12-731-survey/` under `local/evidence/`.

### Version 13 connected public courtyards

The distributable records outdoor uses separately from buildings. The main map's `objects.lua` contains 5,801 `Nav`, 2,692 `TownZone`, and 9,142 `Vegitation` records. Among the 5,116 `Nav` and 2,607 `TownZone` records with explicit rectangular dimensions, the median short and long sides are 6 × 36 tiles and 20 × 33 tiles, respectively. To reproduce the count, group the leading `name` and `type` field pairs by type, then take the short- and long-side medians of each type's explicit `width` and `height` field pairs. Those labels include uses beyond public pedestrian space. In compiled Java, `zombie.randomizedWorld.randomizedZoneStory.RandomizedZoneStoryBase` checks zone type and minimum dimensions and probes free squares for dressing. The outdoor-use layer and the site checks informed the courtyard compiler.

A seed proposes public spaces in 32% of eligible blocks within 1,850 m of the metro center, 460 m of a regional center, or 185 m of a town center. Three-by-three block groups share a family preference. Gardens have a beveled lawn and cross aisles. Markets widen into paved commons with small stalls. Both keep a three-metre east–west path between sidewalks. Benches, planters, and stalls occupy solid cells outside the clear path.

The compiler admits the complete active mask against existing parcels, water, roads, and the settlement assignment. It checks the sidewalk at both entrances and on each side of each entrance. Failed candidates leave the earlier yard in place. Each accepted plan has a stable ID and a chunk index. Its terrain and fixture collision agree between direct coordinates, streamed chunks, and the Bevy view.

| Tier, total across three seeds | Gardens | Markets | Sidewalk-to-sidewalk length |
| --- | ---: | ---: | ---: |
| Metro | 915 | 520 | 97.061 km |
| Regional centers | 694 | 456 | 96.424 km |
| Towns | 777 | 467 | 129.065 km |

The complete catalogues on seeds 42, 731, and 20261117 contain 3,829 accepted courts. All span one or more chunk seams. Through length is the sum of the straight distances between each court's two entrances. The normalized building results agree in all 144 ordinary district windows, all 75 downtown windows, and all 50 seed-731 regional housing survey rows.

The native seed-731 garden and market runs each walk 75 steps from the west sidewalk to the east. The garden crosses two chunk boundaries, tests a solid planter, and reloads next to it. The market crosses four boundaries and tests a solid stall. Nearby shops and a 14-storey mixed-use tower remain part of the market's block. The garden's Survey and Coastal runs produce byte-identical saves. The archived v12 top-floor tower save also reloads byte for byte. Formatting, strict Clippy, and 138 workspace tests pass.

The repeat downtown drive covers 1,597 m, restores the arrival save, and records zero missing view frames and zero mesh backlog over 13,276 sampled frames. On the 120 Hz Radeon 8060S host, p95 frame interval is 9.60 ms, p95 streaming and mesh CPU time is 2.81 ms, and peak residency is 31 chunks.

```powershell
cargo run --quiet --release --locked -p worldgen --example public_court_inventory
.\tools\dev.ps1 -Action CourtDemo -CourtKind garden -Seed 731 -Kit survey
.\tools\dev.ps1 -Action CourtDemo -CourtKind garden -Seed 731 -Kit coastal
.\tools\dev.ps1 -Action CourtDemo -CourtKind market -Seed 731 -Kit survey
```

See `public-court-inventory-v13.csv`, `district-variety-v13.csv`, `downtown-inventory-v13.csv`, `regional-density-v13-731.csv`, `court-v13-*-731-*/`, and `downtown-v13-731-survey/` under `local/evidence/`.

### Version 14 industrial gateways

The reference map separates building use and geometry in `media/maps/Muldraugh, KY/worldmap.xml`. It has 1,227 features tagged `building=Industrial` across 389 map cells. Of 1,223 features with a single polygon and coordinate ring, the median area is 32 square tiles and the 95th percentile is 708. A larger subset of 80 footprints covers at least 450 square tiles. Seventy-two of these are in cells that also carry a primary, secondary, trunk, or motorway feature. This measures co-occurrence within map cells. Reproduce the areas with the polygon shoelace formula and join each feature to the highway tags of its enclosing cell. The compiled `zombie.worldMap.WorldMapXML` exposes separate cell, feature-property, and geometry-coordinate readers.

The original generator follows collector and highway routes from the metro, regional centers, and a seeded share of towns. It probes both shoulders after crossing the settlement radius plus 64 m. Probes are 128 m apart for up to 1,152 route metres. Starting at the last paved tile, the fitter tries an axial driveway with a 10, 16, 22, or 26 m lead. The 27–31 m-wide hall and yard need dry ground clear of settlement parcels, occupied farms, and existing roads. The driveway joins the original pavement at its mouth. The full site must stay within a five-metre elevation range. Where a site adjoins open fields, a two-metre grass verge separates crop rows from the new surface.

Both blueprints have a freight yard, a loading entrance, a separate personnel door, and an independently closed stockroom. Warehouses use a single floor with shelving aisles. Fabrication halls have a partial mezzanine overlooking a tall bay. The same site descriptor supplies tile queries, chunk ownership, real door and fixture collisions, and Bevy roof, yard, and cutaway geometry. The arterial access tile is part of the existing network.

| Seed | Warehouses | Fabrication halls | Hall footprint | Upper room coverage |
| --- | ---: | ---: | ---: | ---: |
| 42 | 54 | 55 | 67,500 m² | 7,864 m² |
| 731 | 58 | 61 | 74,566 m² | 9,042 m² |
| 20261117 | 62 | 59 | 75,729 m² | 8,415 m² |

The 349-site catalogue contains 3,712 m of driveway centerline between arterial access and delivery aprons. Every hall spans at least one chunk boundary. The regional density survey counts the full industrial catalogue once, outside the sampled settlement estimate. Seed 731 adds exactly 119 buildings to the regional total and retains the preceding dwelling estimate of 5.363 million. All 219 earlier district and downtown windows agree with v13.

On seed 731, both native walkthroughs drive 10 m from the arterial to the apron. The warehouse uses 83 walking steps and the fabrication hall uses 105. Each verifies that vehicles stop at the pedestrian yard, tests a blocked pallet and closed stockroom door, saves and reloads with the loading and stockroom doors open, and exits separately through the personnel door. Both site plans agree across four streamed chunks. The fabrication route ascends and descends the partial mezzanine and verifies the open hall and three stair-opening tiles at the upper level. The Survey and Coastal fabrication saves match byte for byte. The archived v13 garden save retains its position and planter collision. Formatting, strict Clippy, 146 workspace tests, and two focused density-example tests pass.

```powershell
cargo run --quiet --release --locked -p worldgen --example industry_inventory
cargo run --quiet --release --locked -p worldgen --example regional_density -- --cells 144 731
.\tools\dev.ps1 -Action IndustryDemo -IndustryKind warehouse -Seed 731 -Kit survey
.\tools\dev.ps1 -Action IndustryDemo -IndustryKind fabrication -Seed 731 -Kit survey
.\tools\dev.ps1 -Action IndustryDemo -IndustryKind fabrication -Seed 731 -Kit coastal
```

See `industry-inventory-v14.csv`, `regional-density-v14-731.csv`, `district-variety-v14.csv`, `downtown-inventory-v14.csv`, and `industry-v14-*-731-*/` under `local/evidence/`.

### Continuous regional journey

The native driving budget for the recorded Radeon 8060S host is a p95 frame interval of at most 16.67 ms and a p95 streaming and mesh CPU interval of at most 5 ms. A route must retain its view coverage without a mesh backlog and stay at or below 31 resident chunks. The journey also tracks successful Rust allocator requests and frees per process across the measured drive. The memory counters describe allocation traffic during that time window.

The release audit verified a complete town-to-town route on seeds 42, 731, and 20261117. Removing each apron's out-and-back detour recovers the exact oriented atlas link. The three routes cover 15,609 m, 12,512 m, and 13,770 m. The separate v14 road-surface audit resolved all 45,077,223 tile visits on all 1,308 inter-settlement links to road or bridge.

The seed-731 native journey drove 12,512 m at 1× playback in 599 seconds, including the 30 m industrial detour, 46 bridge tiles, and 93 origin shifts. It restored the arrival save byte for byte. On the Radeon 8060S using Vulkan and a 120 Hz headless runner, the p95 native frame interval was 9.59 ms and p95 streaming and mesh CPU time was 1.84 ms. All 69,804 sampled frames retained coverage. The run peaked at 31 resident chunks and zero mesh backlog. It recorded 240.3 million successful Rust allocation requests totaling 97.5 GB of cumulative requested bytes, plus 9.86 GB requested by reallocations. The allocation window includes intermediate waypoint captures and excludes warmup, final capture, and save/report writes.

The same v14 generator completed the 1,686 m metro-to-suburb drive and the 2,629 m town-to-countryside drive. Both restored their arrival saves and had zero uncovered frames, zero mesh backlog, and at most 31 resident chunks. Formatting, Clippy with warnings denied, and all 151 default tests pass. The reports and in-game captures are under `local/evidence/journey-v14-731-survey-1x/`, `local/evidence/metro-v14-731-survey/`, and `local/evidence/town-v14-731-survey/`.

```powershell
.\tools\dev.ps1 -Action Journey -Seed 731 -Kit survey
```

### Version 15 suburban walk-up circulation

The parcel compiler can fit two independently gated vestibules to a paired upper floor in an existing walk-up. The original hall and stair still serve both entrances. Each former private door now enters a two-tile vestibule and a second door leads into that dwelling. The compiler moves the bedroom opening and nearby furniture to keep the private route clear. Its seed selects half of the eligible infill parcels in expectation. It admits a floor only if both units have at least 30 private room tiles after the change. The grade program, stair core, supported footprint, and number of dwellings match the plan on which the alternative was fitted.

The shared `BuildingStoreys::room_topology` query groups connected same-role rooms by level and location, gives doors distinct nodes, and records open, door, and stair connections. `reachable_cells` traverses actual cells with the caller's door state and solid fixtures. Audit fingerprints and Bevy cutaway probes reuse the room component logic. A comparison across 1,576 existing buildings in versions 7, 8, 11, and 14 reproduced their earlier mass, partition, and portal fingerprints.

The three-seed paired audit compares all 530 fitted apartments in the same 24 suburban windows. Of 250 seed-selected buildings, 159 accepted vestibules on 505 upper floors. The 91 remaining selected buildings retained their original halls after the fit check. The resulting 1,010 modified flats were checked individually. Closing either the shared or private door isolates the flat with every other door open, and opening just its two doors permits access to all private unoccupied room cells. Across the 144 district windows, entrances, ground footprint, storey counts, and dwelling counts agree with v14.

| Metro suburban measure over the same 24 windows | v14 | v15 |
| --- | ---: | ---: |
| Distinct whole-building masses | 183 | 183 |
| Distinct physical and room-role partitions | 357 | 389 |
| Distinct whole-building circulation graphs | 4 | 22 |
| Identical graph among 60 adjacent apartment pairs | 19 | 12 |
| Dwellings across all building uses | 7,843 | 7,843 |

The native hall and vestibule tours visit the same four-storey, six-dwelling building on seed 731. The hall route takes 60 steps and the vestibule route takes 58. Both cross an upstairs chunk boundary, try the closed private door, open the unit, reload inside, and descend to the street. The v15 tour also tries the closed shared door and enters the vestibule with both private doors still closed. The second unit remains unreachable after reload. Survey and Coastal generate identical v15 upstairs save bytes.

The wide upstairs view shows both units and the stair. Both art kits choose finishes by room use, giving the shared passage, wet rooms, living rooms, and bedrooms distinct surfaces. Gameplay and Bevy borrow the same active building plan. Older plans expand their storeys on first use, and the sandbox retains at most one active interior. Each native tour saves five in-game captures and a machine-readable route. See `local/evidence/walkup-v15-finish-731-hall-survey/`, `walkup-v15-finish-731-vestibule-survey/`, `walkup-v15-finish-731-vestibule-coastal/`, `walkup-access-v15.csv`, and `district-variety-v15.csv`.

```powershell
cargo run --release --locked -p worldgen --example district_inventory -- --walkup-pairs
.\tools\dev.ps1 -Action WalkupDemo -WalkupKind hall -Seed 731 -Kit survey
.\tools\dev.ps1 -Action WalkupDemo -WalkupKind vestibule -Seed 731 -Kit survey
```

### Version 15 regional calibration

The land-cover survey draws 1,024 distinct 30 × 30 m pixels in each of nine regional strata per seed. It classifies all 900 projected one-metre tiles in each draw, then weights the strata by their area. Hard surfaces include building floors, pavement, roads, and bridges. A pixel with at least 20% hard surface enters a developed intensity class. Below 20%, the open-space proxy requires at least half grass and either 9 m² of building footprint or 45 m² of managed courtyard lawn in the same pixel. This intentionally conservative rule misses some lawns and parks. The sampling error does not capture that difference in definitions. [NLCD legend](https://www.mrlc.gov/data/legends/annual-nlcd-land-cover-legend)

| Projected region | Seed 42 | Seed 731 | Seed 20261117 |
| --- | ---: | ---: | ---: |
| Hard surface | 1.70% | 1.61% | 1.80% |
| Developed-open proxy | 0.31% | 0.33% | 0.29% |
| All developed classes, estimate ± one sampling SE | 4.61 ± 0.40% | 4.78 ± 0.43% | 5.11 ± 0.46% |
| Cultivated field tiles | 59.97% | 55.53% | 63.60% |
| Forest tiles | 13.26% | 16.98% | 9.99% |
| Exposed water tiles | 1.43% | 1.51% | 1.58% |
| Estimated dwellings, millions ± one sampling SE | 5.59 ± 0.11 | 5.36 ± 0.11 | 5.22 ± 0.10 |
| Road network after overlays, centerline km | 251,932 | 250,922 | 250,548 |

USGS puts Illinois developed cover around 11%. The housing estimates bracket the state's 2020 total of 5.43 million units, while the generated road mileage exceeds the state's 2024 public-road inventory by roughly 7%. The next geographic pilot should distinguish managed parcel grounds from unmown grass, then try existing-road frontage at the settlement edge. Give a small civic building a public room, independently secured staff and service rooms, and maintained grounds. Survey its grade, land use, and player route before changing rates across the region. [USGS Illinois land cover](https://pubs.usgs.gov/sir/2023/5064/b/sir20235064b.pdf), [Census Illinois housing profile](https://www2.census.gov/geo/maps/DC2020/Profiles20/2020_State_Profile_Illinois.pdf), [FHWA road lengths](https://highways.dot.gov/media/197971)

The archived lake's fixed 177 m elevation produced 18 m and 16 m upward steps at channel entries on seeds 731 and 20261117. In v15 the lake and connected reaches share a grade between their first and last contacts. The profile returns to the previous drainage gradient over 48 km on each approach, and the dry bank grades back to the existing terrain within 512 m. The three-seed audit visited 14,938,889 channel centerline rows, checked 244,460 projected points and 251,995 shoreline rows, and found zero missing water points or downstream rises. All seven sampled centerline lake entries and exits meet at equal elevation. This checks tile continuity and grade. Discharge, water depth, and flood routing would require other measurements.

Run `cargo run --release --locked -p worldgen --example land_cover -- --samples 1024`. The supporting outputs under `local/evidence/` are `land-cover-v15.csv`, `region-surface-v15-*.tsv`, `road-inventory-v15.csv`, `regional-density-v15-multiseed.csv`, `full-road-surface-v15.log`, and `shore-v15-731-survey/`.

The integrated v15 passed formatting, strict Clippy, 160 default Rust tests, four additional land-cover survey tests, and the release audit of 45,077,223 road and bridge tile visits. At 6× driving-clock playback, seed 731 completed the 12,512 m native journey across 521 chunks in 101 s. All 11,772 measured frames had view coverage, with zero mesh backlog and at most 31 resident chunks. The p95 frame interval was 10.38 ms and p95 streaming and mesh time was 2.06 ms on the Radeon 8060S. The arrival save matched its own reload byte for byte and matched the v14 arrival after accounting for the generator-version field. See `local/evidence/journey-v15-731-survey-6x/` and `verify-v15-final.log`.

### Version 16 settlement-edge libraries

The installed map has 38 named `library` rooms in 29 building records. Their 10th, 50th, and 90th percentile room areas are 15, 96, and 220 tiles. All 29 records include a `bathroom`, 21 include an `office`, and 20 include a `janitor` room. All 29 have at least two consecutive indoor levels from grade and distinct whole-building room partitions. The exact label includes rooms inside larger establishments such as schools. These counts describe a recurring room program and its companions. They cannot identify 29 freestanding public branches. In the room-specific path of `ItemPickerJava.fillContainerInternal`, the bytecode resolves the room name and then looks up the container type. The shipped Lua provides different library entries for counters, desks, and shelves. The original prototype uses the room label and fixture role to fit a book stack, reading table, or washbasin. No item tables or building layouts are needed by the generator.

Reproduce the reference measurement with `py -3 -B tools/building_inventory.py '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY' --with-room library`. It keeps the recorded XY geometry and signed levels inside the private analysis and reports aggregate counts. Additional `--with-room` arguments select buildings containing any one of those exact labels.

The original civic program fits existing road frontage within a band 120 m inside to 210 m outside the settlement radius. The planner tries up to three approach roads per eligible municipality. At each candidate it checks dry ground and grade across the whole site, existing plots, water, farms, public courts, and industrial grounds. The building faces the road. The path connects to its last road tile, and the rear staff path joins the same pedestrian network. The public reading room has shelves, tables and chairs. The staff and service rooms each have their own interior door. A seeded alternative gives the meeting room its own street entrance and a closable connection to the main library.

The FY2024 federal Public Libraries Survey supplies a size check. Illinois has 150 branch-outlet records and 623 central-outlet records with positive weeks open and positive floor area. The 10th, 50th, and 90th percentile branch areas are approximately 95, 1,012, and 1,947 m². These are inclusive interpolated percentiles of `SQ_FEET` multiplied by 0.09290304, filtered to `STABR=IL`, `C_OUT_TY=BR`, `WKS_OPEN>0`, and `SQ_FEET>0`. The prototype represents small single-storey edge branches. Downtown central libraries and larger branches call for different programs. [IMLS FY2024 public-use data](https://www.imls.gov/sites/default/files/2026-06/pls_fy2024_csv.zip)

The two layouts answer a question that a footprint cannot answer on its own. Can a group use the meeting room and its washroom after the main library closes? A branch with a deep enough public floor can fit a separate side entrance, an interior door to the collection, and a 6 m² washroom reached from the meeting room. On the integrated plan, patrons reach the washroom from the reading side. Both layouts provide access to staff and service rooms through their own doors.

| Region seed | Integrated / after-hours branches | Distinct footprints / physical partitions | Most common partition, sites | Reading room p10 / p50 / p90, m² | Meeting room p50, m² |
| --- | ---: | ---: | ---: | ---: | ---: |
| 42 | 38 / 34 | 12 / 58 | 4 | 61 / 79 / 117 | 45 |
| 731 | 41 / 21 | 12 / 49 | 3 | 54 / 81 / 101 | 45 |
| 20261117 | 50 / 31 | 12 / 64 | 3 | 61 / 81 / 101 | 48 |

Across the three seeds, **215 libraries occupy 12 distinct footprints and contain 120 distinct physical room partitions**. The 129 integrated branches produce 65 partitions, and the 86 after-hours branches produce 55. The most common footprint appears 33 times and the most common partition seven times. The inventory pools exact plans across the seeds, counting a shared plan once. It compares walls, door openings, and floor cells after translating each plan to the origin and trying every rotation and reflection. Room labels give the same counts in this family. Paint, landscaping, and furniture are excluded. Each site occupies 289–441 m² of building footprint with 182–322 m² of named indoor floor and circulation. The per-seed percentiles use ordered index `floor((n-1)*p/100)`.

The packed-map fingerprint measures room boundaries from labeled tile unions. The civic fingerprint can also distinguish two otherwise identical plans with different door locations. Use the reference counts to choose what to vary. A direct numerical parity score would require the same measurement on both maps.

The first native cutaway exposed a furnishing problem. Every reading room had three shelves and every meeting room had one table with two chairs. The fitter now reserves the door approaches and cross aisles first, then fits a wall run, free-standing shelf bays, and reading desks to the remaining room dimensions. Deep meeting rooms can fit two table groups. Across all 215 sites, reading rooms have 6–23 shelf fixtures (median 15) and meeting rooms have 3–8 chairs (median 4). The reachability tests apply fixture collision and the actual door states. Chair orientation points toward the associated table.

#### Native routes and saves

The seed-731 daytime walkthrough follows 242 one-metre steps from the road, through the public entrance to the reading and meeting rooms, into the public washroom while the staff areas are locked, and back to the road through the staff exit. It crosses a chunk boundary four times. Saving and reloading inside the staff area preserves three open doors while the rear exterior and service doors remain closed. The evening walk takes 92 steps and crosses a chunk boundary twice. The player enters through the wing, opens the washroom, tests both solid fixtures, and saves inside. On load the wing and washroom doors are open, the other five gates are closed, and the reading, staff, and service rooms remain inaccessible. Both routes return to the road at the starting tile.

The ten-storey downtown example exercises a different part of the compiler on the same seed. Its grade footprint occupies 252 tiles and its plans contain 15 dwellings. The camera follows a climb through the stack to a private dwelling on level 9. Reload restores the position and the opened entrance while the neighboring dwelling stays closed. The player then takes the stairs back to the sidewalk. A separate regional drive covered 12.512 km across 521 chunks and 46 bridge tiles, with a maximum of 31 resident chunks. All 11,786 sampled frames had coverage. The p95 frame interval was 10.11 ms on the local Radeon 8060S with Vulkan at 6× travel speed. The v15 and v16 end-of-drive saves differ only in their generator version.

Videos use the native offscreen Bevy camera, including the HUD and room cutaway. FFmpeg encodes actual GPU frames to a 1440 × 900, 15 fps H.264 video track. A delayed frame can hold for up to three seconds across a synchronous reload. Use the native reports and save data for timing or equality checks. The three Survey movies live under `local/evidence/civic-library-731-survey/`, `local/evidence/civic-evening-731-survey/`, and `local/evidence/tower-v16-731-survey/` as `walkthrough.mp4`. They decode through 593, 274, and 590 frames respectively. Each civic directory also contains its screenshots, save, and `civic-report.json`.

The Coastal and Survey kits produced byte-identical saves for each civic route. Every movement, door check, and fixture check also agreed. Recorded camera scales differed by less than 0.000001 between runs. A retained v15 apartment snapshot round-trips its original bytes and keeps the neighboring dwelling closed. Formatting, strict workspace Clippy, 168 workspace tests, seven survey-example tests, and the full release-mode regional road traversal passed.

#### Regional effect and next geographic milestone

| Seed | 30 m pixels touched | Developed proxy in those pixels, v15 → v16, km² | Estimated whole-region developed cover | Estimated homes | Rendered road km |
| --- | ---: | ---: | ---: | ---: | ---: |
| 42 | 267 | 0.1530 → 0.2304 | 4.61% | 5,593,477 | 251,932 |
| 731 | 225 | 0.1350 → 0.1962 | 4.78% | 5,362,830 | 250,922 |
| 20261117 | 310 | 0.1818 → 0.2691 | 5.11% | 5,217,683 | 250,548 |

The paired census visits every 30 m pixel intersecting a civic site, including existing streets and land around each site. It queries the same 900 one-metre cells in each version. All three regions gained less than 0.0001 percentage points of regional developed cover from this program. The separate statewide estimator sampled 9,216 pixels per seed with area weighting. Its standard errors are 0.40–0.46 percentage points. The housing inventory counts each civic facility once as a building with zero homes. All 144 district windows missed the edge sites and retained their v15 measurements. The release check also traversed 45,077,223 road and bridge tiles on 1,308 regional links.

The six settlement strata occupy just 3,580–3,746 km² of the 144,000 km² world. About 82% of their area already qualifies as developed under the current proxy. Even converting all their remaining area would add only 0.44–0.47 percentage points to the regional estimate. The USGS figure for Illinois is about 11%. The next geographic experiment should extend occupied frontage beyond compact settlement boundaries along existing roads. Sample large-lot housing, employment sites, and maintained grounds across that transition. Reallocate some housing from the dense core to these parcels, retaining a regional housing count and road-length comparison on each seed. Measure all developed intensity classes and the corresponding crop and forest losses. [USGS Illinois land cover, figure 5](https://pubs.usgs.gov/publication/sir20235064B/full)

For the next multi-storey civic program, use a larger library with a ground-floor meeting room, toilets and return desk, a public stair to upper reading rooms, and a staff route to storage. Fit the core and its two landings before cutting the upper footprint or placing shelves. Compare a repeated floor mask with a supported setback. Accept each variant only after the native route reaches both storeys, the after-hours doors isolate the collection, and changing visual kits preserves the save.

```powershell
cargo run --release --locked -p worldgen --example civic_inventory
cargo run --release --locked -p worldgen --example land_cover -- --civic-pairs
cargo run --release --locked -p worldgen --example land_cover -- --samples 1024
cargo run --release --locked -p worldgen --example regional_density -- --cells 144
.\tools\dev.ps1 -Action CivicDemo -CivicKind library -Seed 731 -Kit survey -RecordVideo local/evidence/library-demo.mp4
.\tools\dev.ps1 -Action CivicDemo -CivicKind evening -Seed 731 -Kit survey -RecordVideo local/evidence/evening-demo.mp4
.\tools\dev.ps1 -Action TowerDemo -Seed 731 -Kit survey -RecordVideo local/evidence/tower-demo.mp4
```

### Version 17 roadside housing and open country

#### What the compiled map says about residential spacing

In the installed build, `WorldMapDataAssetManager` chooses the binary map task when the companion binary exists. `WorldMapBinary` reads a versioned grid, interned property strings, and local signed coordinate pairs. The main map binary declares 256-tile cells. Some complete residential polygons extend past a cell boundary and occur in another cell. Translating to world coordinates and matching their shapes removed 481 duplicates from 6,450 residential records. All 5,969 remaining outlines independently matched the residential XML geometry when translated using its 300-tile cell grid.

The audit measures the shortest distance from each residential outline to a mapped primary, secondary, or tertiary **road surface**, plus the distance between that house's centroid and the nearest other residential centroid. It groups houses by how many other residential centroids fall within 100 tiles. Percentiles use inclusive linear interpolation. The calculation excludes trails, road lines without polygon width, and one collapsed road polygon. Nine invalid road polygons retained area after repair. These measurements describe the compiled display map. Entrances, legal parcels, lanes, and ownership require different data.

| Other residential centroids within 100 tiles | Houses | Outline to road surface p10 / p50 / p90, tiles | Nearest house centroid p10 / p50 / p90, tiles |
| --- | ---: | ---: | ---: |
| 0–2 | 510 | 6.40 / 26.14 / 149.07 | 14.28 / 48.21 / 211.18 |
| 3–11 | 882 | 6.00 / 14.07 / 44.92 | 11.82 / 24.80 / 45.83 |
| 12 or more | 4,577 | 4.00 / 8.00 / 15.00 | 8.00 / 13.65 / 23.62 |

Use the tendency toward deeper setbacks and wider spacing at low densities to fit an original road frontage. The long upper tail includes houses distant from the selected road classes. Generating hundreds of metres of paved driveway for each such observation would assume a road connection the data do not show. The local audit can be repeated with Python and Shapely 2.1 or later.

```powershell
$map = '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY/worldmap.xml'
py -3 -B tools/frontage_inventory.py "$map.bin" --compare-xml $map
py -3 -B tools/fringe_building_inventory.py (Split-Path $map)
```

#### Joining residential outlines to indoor rooms and storeys

The compiled metadata loader translates room rectangles by their header cell coordinates times 256. With that origin, the room unions from all 4,065 matched header/payload cells yield 9,102 building definitions with indoor rooms at grade. For a match, their ground-room union and a display outline had to overlap by at least 90% of the room union and 65% of the display outline. The qualifying pair had to be unique in both directions across the full map. Of the 510 sparse residential outlines, 505 matched, four had no positive overlap and one fell below the cutoffs. Tightening them to 95% and 70% retained 500 matches, including 335 one-storey and 131 two-storey records. Applying the XML's legacy 300-tile origin to the headers yielded zero matches.

| Occupied indoor levels at or above grade | Buildings | Display outline area p10 / p50 / p90, tiles² | Ground indoor union p50, tiles² | Rooms per building p10 / p50 / p90 | Nonrectangular outlines |
| --- | ---: | ---: | ---: | ---: | ---: |
| One | 336 | 12 / 56 / 113 | 53 | 1 / 4 / 6 | 166 |
| Two | 134 | 76.6 / 131 / 210 | 110.5 | 7 / 12 / 17.7 | 114 |
| Three or more | 35 | 99.2 / 186 / 428 | 170 | 12 / 15 / 56 | 30 |

The matched buildings contain 4,300 labeled indoor rooms. In 372 buildings at least one room is an irregular union of rectangles. After folding out rotation, reflection, and translation, the 505 ground floors have 250 distinct unlabeled room partitions. The most common occurs 34 times. The 169 first upper floors have 103 partitions and the most common occurs eight times. Identifying doorways and private dwelling counts takes additional evidence. Recorded levels describe the base map. The compiled basement-placement pass can add a compatible module later. [Aggregate room and storey audit](../local/reports/reference-fringe-indoor-v17.json)

#### Siting a household and its two-storey house

The generator selects occupied, fitted two-storey detached houses inside the same municipality. A source must contain exactly one declared dwelling and have no selected cellar. It retains the original room partitions, upper footprint, stair landings and treads, entrances, and furnishing orientation under a single cardinal rotation and translation. The original footprint becomes a vacant grass plot. A stable donor-to-recipient record makes the exchange countable and allows v16 saves to restore the original address.

Along existing roads out of metro, regional and town catchments, the planner tries groups of two to four parcels interspersed with open land. Each receiver sits outside every settlement catchment. Admission checks every claimed tile for grade, water, obstructions, and existing uses. Dry grass and cropland can become private grounds. Every driveway meets the public road across three metre-wide columns. Each column ends at the actual rasterized shoulder, including diagonal approaches. An address post sits beside the driveway two tiles back from the road, and a widening strip of mown grass joins the main yard. The renderer uses the same parcel mask for its driveway, plantings, porch, and building cutaway.

#### What the generated housing changes

The inventory reconstructs each original address under v16 and each receiving address under v17. It verifies the number of declared dwellings and the exact private dwelling cells under a rigid transform. For each receiving house it also measures minimum distance from the ground outline to any public road or bridge tile and distance to the nearest other receiving house's centroid.

| World seed | Dwellings transferred | Clusters | Ground area vacated and replaced | Sparse group size | Sparse median road setback | Sparse median nearest home |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 42 | 1,547 | 520 | 436,131 m² | 1,502 | 27.51 m | 63.18 m |
| 731 | 1,539 | 512 | 429,738 m² | 1,487 | 27.73 m | 62.42 m |
| 20261117 | 1,674 | 552 | 472,089 m² | 1,604 | 28.12 m | 60.47 m |

The sparse reference medians are 26.14 and 48.21 tiles. At the working scale of one metre per tile, the generated roadside houses approach the measured setback and still space neighbors more widely. The comparison uses the compiled map's three mapped road classes and all residential centroids there. On the generated side it uses public road/bridge surfaces and other relocated homes. Including nearby unrelocated housing could lower the generated nearest-neighbor distances.

Three architectural programs provide the homes in this road experiment. A central hall, a side hall with a wing, or a rear stair determines the circulation scheme. Fitting the program to the lot changes dimensions, partitions, openings and upper-floor geometry. The census removes translations and quarter turns before counting equivalent results.

| World seed | Central hall / side hall with wing / rear stair | Ground shapes | Exact whole-house structural layouts | Vertical arrangements | Largest exact structural repeat |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 42 | 492 / 525 / 530 | 414 | 1,353 | 126 | 4 houses |
| 731 | 480 / 553 / 506 | 410 | 1,356 | 138 | 4 houses |
| 20261117 | 552 / 580 / 542 | 413 | 1,440 | 127 | 5 houses |

These are exact grid layouts. Changing a room dimension can produce a new class while preserving the same basic experience of moving through the house. Every furnished layout is distinct under exact fixture coordinates, roles and facing. Conversely, the single most common vertical arrangement occurs in 492, 480 and 552 houses respectively. For more perceptible variety, prioritize the storey mix and the room-to-room routes that recur within each family.

The pilot also draws larger interiors than the matched two-storey reference group. Its median typed ground-floor area is 171 m² on all three seeds, while the matched reference ground-room union has a median of 110.5 tiles². Generated p10 is 106 m² on all seeds and p90 ranges from 258.2 to 264 m². The corresponding reference percentiles are 71.2 and 180.4 tiles². The generated area includes circulation and cells under fixtures. Walls, thresholds, and open shafts are excluded. A four-neighbor flood-fill of same-function cells yields a median of eight connected room components over both storeys. The reference median is twelve individually labeled rooms. A labeled room and a same-function component can have different boundaries.

An exhaustive before/after survey visited all 13,125, 13,023 and 14,149 affected 30 m pixels respectively, covering both old and new sites. Road mileage and building counts alone miss the change to cultivated fields and managed ground.

| World seed | Cultivated area change | Managed lawn change | Hard surface change | Total developed-cover proxy change |
| ---: | ---: | ---: | ---: | ---: |
| 42 | −2.514 km² | +2.645 km² | +0.150 km² | +2.705 km² |
| 731 | −2.288 km² | +2.615 km² | +0.150 km² | +2.841 km² |
| 20261117 | −2.553 km² | +2.879 km² | +0.164 km² | +3.152 km² |

Across those pixels, building footprint, exposed water and forest each had zero net area change. Each world retained its exact number of declared homes through the relocation. Independent regional samples still estimate developed cover at 4.61–5.11% of the 144,000 km² envelope. A release check of all 436 stitched links per seed resolved all 45,077,223 centerline tile visits to public road or bridge.

On the six-times driving clock, a seed-731 native Bevy journey covered 12.512 km, 521 distinct chunks and 46 bridge tiles. All 11,651 sampled frames had coverage. Peak residency was 31 chunks and mesh backlog remained zero. On the local Radeon 8060S Vulkan adapter the frame interval was 10.533 ms at p95 and 67.862 ms at maximum. Streaming and mesh work took 1.968 ms at p95 on frames that performed it.

The dedicated house walkthrough starts at the road, enters the front door, moves past a ground-floor fixture and uses the stairs. Upstairs it opens a bedroom, tests the cot and stair shaft for collision, and reloads inside that bedroom with the doors still open. It returns down the same flight and follows the road past the neighbor to an unchanged cultivated field. Seed 731 recorded 231 ground steps and 14 upstairs steps. Both visual kits wrote the same 441-byte mid-walk save. Seed 42 followed a different house for 234 ground steps and 22 upstairs steps. Both original in-game recordings are silent, 1440 × 900 at 15 fps.

- [Seed 731 walkthrough, 38.9 s](../local/evidence/fringe-v17-731-survey/walkthrough.mp4) and [upstairs cutaway](../local/evidence/fringe-v17-731-survey/04-fringe-restored-upper-room.png)
- [Seed 42 walkthrough, 41.6 s](../local/evidence/fringe-v17-42-survey/walkthrough.mp4) and [ground-floor partitions](../local/evidence/fringe-v17-42-survey/03-fringe-ground-interior.png)
- [Paired housing census](../local/evidence/fringe-inventory-v17.csv) and [before/after land cover](../local/evidence/land-cover-fringe-pairs-v17.csv)

The workspace suite passed 171 tests. Its one ignored test is the complete road-surface audit, which passed separately in release mode. Fifteen additional survey-example tests cover footprint comparisons, stair and furnishing signatures, room components, road distance, paired land-cover sampling and regional counting.

#### How much transition land exists

A separate area survey of the v16 baseline measured the nearest settlement boundary and the distance to indexed county-road centerlines. Each 250 m grid phase represents the full 144,000 km². The projected point on a candidate road axis had to resolve to road. Six measurements (two grid offsets on each of three seeds) gave the following cumulative ranges. Water, wooded areas, cropland, and floodplain or bank terrain are excluded from the dry-pasture column.

| Distance outside settlement catchments | Dry pasture within 200 m of a confirmed county road axis |
| --- | ---: |
| Up to 1 km | 312–360 km² |
| Up to 3 km | 1,567–1,780 km² |
| Up to 6 km | 4,519–5,102 km² |
| Up to 12 km | 9,486–10,856 km² |

At a 100 m road buffer, even the 12 km belt contains only 5,120–5,876 km² of dry pasture across the three seeds. The screen measures proximity. It omits stitched and municipal road axes and alternatives when the closest county foot is clipped. Parcel fit, servicing and demand would further restrict development. Converting the entire 0–3 km pasture pool could cover only about one fifth of the current developed-area gap. These figures favor testing a mix of employment land, different housing intensities and managed open land on existing approaches as well as testing how the proxy classifies settled land. [USGS Illinois land cover](https://pubs.usgs.gov/publication/sir20235064B/full)

```powershell
cargo run --release --locked -p worldgen --example fringe_capacity
cargo run --release --locked -p worldgen --example fringe_inventory
cargo run --release --locked -p worldgen --example land_cover -- --fringe-pairs --samples 100000
.\tools\dev.ps1 -Action FringeDemo -Seed 731 -Kit survey -RecordVideo local/evidence/fringe-walkthrough.mp4
```

#### Next implementation plan for compact houses

This v17 proposal used all matched residential display records. The v18 investigation below refines its room and area targets using records that have sleeping, cooking and bathing rooms, and measures actual exterior and interior swing doors.

1. **Choose the program before drawing the envelope.** Keep a stable parcel and household identity. For sparse residential roads, start with the observed one- and two-storey strata. Select the dwelling program, room count and indoor area jointly within each stratum. The 35 higher records warrant a separate multifamily/use audit. The display tag gives a building use and the record can contain several homes. Preserve v17 as a reloadable version.
2. **Author compact circulation variants.** Fit two original one-storey alternatives to the same frontage. One opens onto a short entrance hall with independently reached rooms. The other opens into a living room leading to a private side passage. Use a four-room median and a median indoor area of 53 tiles² as the first one-storey comparison. Model the small one-room tail explicitly when the available site and use support it. For two storeys, start around six ground rooms, twelve in total, and a ground indoor union of 110.5 tiles². Keep the upper landing and headroom reserved before partitioning the upper storey.
3. **Split and join rooms on the circulation graph.** Allocate a minimum usable width to each mandatory room. Pick compatible shared walls for doorways, then expand selected rooms into a second rectangle for a wing or alcove. A flood-fill over walls, portals, fixture clearances and stairs must reach the intended rooms from the street. Reject a fit that blocks bathroom access or routes public circulation through the bedroom. Track accepted fits and failures by chosen area and room count so small buildings cannot silently disappear.
4. **Measure three kinds of reuse.** Count exact shell and partition masks under a common rotation/reflection convention, typed room-and-door graphs independent of dimensions, and furnishing variations within each graph. Use the same shape definition on reference and generated data when comparing. Publish area and room-count percentiles by storey count, and the frequency of the dominant circulation graph. Keep typical repeats visible. Assign original meshes, materials and audio after the plan passes.
5. **Close one native neighborhood.** Put both one-storey alternatives and a smaller two-storey house on a continuous road. Visit a representative of each, reach the service and private rooms, use the stairs where applicable, and reload in a changed room. Replay with a replacement visual kit and compare the saves byte for byte. Record from the native game camera. Audit the retired and receiving plots for dwelling balance, residual land cover and road access before expanding the program to the whole region.

### Version 18 compact homes and kitchen yard doors

#### Which residential records describe a home

The Muldraugh map already stores room geometry, storeys and building membership. Approximately 35.5% of its room records combine multiple rectangles. The runtime resolves physical openings from packed tiles and can apply a story to an existing building. These layers give us three places to introduce variation in an original generator: the arrangement of rooms, the routes through and between floors, and what occupies those rooms. The reference data describes the resulting buildings. It cannot tell us which editor decisions or generative rules produced an individual house. [Map and compiled Java evidence](#how-the-shipped-map-gets-building-variety)

The display classification covers small ancillary buildings. Of 106 matched records with a single indoor room, 52 contain only garage storage, 21 only a bathroom and 12 only a shed. None has a room labeled bedroom or kitchen. Treating that tail as a distribution of occupied studio dwellings led the earlier proposal to undersize typical homes.

The new sample requires an exact `bedroom` or `kidsbedroom` label together with `kitchen` and `bathroom` anywhere in the same matched building record. It contains 163 one-storey, 131 two-storey, and 33 higher buildings. Keeping just the sleeping-room condition yields 184, 131 and 33 respectively. A qualifying record establishes a domestic program. It can contain multiple dwellings and gives no occupancy count. The measurements describe the game's sparse residential map in Kentucky. Illinois supplies the area of the original sandbox.

| Reference subgroup | Ground indoor area p10 / median / p90, tiles² | Labeled rooms p10 / median / p90 | Median bathroom / bedroom / kitchen / living room, tiles² |
| --- | ---: | ---: | ---: |
| One storey, 163 buildings | 52 / 84 / 120.8 | 4 / 6 / 7 | 6 / 12 / 15.5 / 33.5 |
| Two storeys, 131 buildings | 74 / 118 / 181 | 8 / 12 / 18 | 7 / 19 / 24 / 33 |

The room-specific medians weight rooms equally within each height band. The bedroom column uses the exact adult-bedroom label. The ground-union and room-count distributions weight buildings equally. [Conditioned room and area census](../local/reports/reference-compact-programs-v18.json)

#### Which room is on the other side of a door

`IsoLot.load` resolves indexed chunks into tile stacks, and `CellLoader.DoTileObjectCreation` uses the sprite's north- or west-edge door type to construct a swing door. For a north edge at `(x, y, z)`, compare the room at that square with the room at `(x, y-1, z)`. For a west edge, the other room is at `(x-1, y, z)`. The stored edge remains the same when the visible leaf swings open. We paired the edge with the world-translated room masks on both sides. A grade exterior edge requires exactly one identified room and an outside endpoint beyond every known ground room union.

Across the 294 qualifying one- and two-storey records, the audit visited 1,551 chunks in 222 cells and requested 52,258 tile stacks. All encountered sprite references resolved. Of 2,164 unambiguous ordinary swing-door edges, 2,149 also carried a frame on the same axis. Windows, open arches, garage doors, double doors and runtime changes are outside this measurement. In 76 one-storey records with exactly one classified grade exterior edge, that edge leads to a living room in 52, a kitchen in 19, a hall in four and a maintenance room in one. These are exterior openings. Which was intended as a street entrance requires further evidence.

| Reference subgroup | Buildings with multiple exterior swing-door edges including a kitchen edge | Bedroom labels connected by a swing door to a hall | Bathroom labels connected by a swing door to a hall |
| --- | ---: | ---: | ---: |
| One storey | 63 / 163 | 67 / 263 at grade | 39 / 168 at grade |
| Two storeys | 65 / 131 | 265 / 322 upstairs | 107 / 172 upstairs |

One-storey bathrooms and bedrooms frequently reach a room with a different label. In two-storey buildings a hall connection is common upstairs. These figures support different circulation rules by level. [Door audit and partner-room counts](../local/reports/reference-compact-doors-v18.json)

#### How the Bevy plans fit the same road

Version 18 retains every v17 receiving parcel, street door coordinate, retired address, driveway shoulder and one-dwelling allocation. On accepted parcels it replaces the house with a compact program. A short hall or an entrance into the living room gives a one-storey home different first steps. Two-storey plans use an open hall, a standard stack, or a larger family arrangement with additional private rooms. The compiler chooses spans, a rear notch, overlying floor bounds, partitions and fixtures from the seed. It reserves the flight, its upper opening and both landings before furnishing. When a planned secondary kitchen door fits, its inside approach is a clear kitchen floor cell and its outside approach is existing walkable lawn. The same door can be closed or opened from either side. The renderer derives the roof, glazing, domestic fixtures and cutaway from the resulting room and floor geometry.

The regional height choice uses the one- and two-storey domestic cohort. Conditional on a height, each fitted program has one declared dwelling. Actual controls in this experiment are the occupied site, the connected street, the household count and the old save version. Program frequencies and furnishings are original design decisions informed by the observations. The game asset files stay outside the Bevy runtime.

| Seed | One / two storeys | Median typed ground area, one / two | Median room components, one / two | Kitchen-to-yard doors, one / two |
| ---: | ---: | ---: | ---: | ---: |
| 42 | 847 / 700 | 80 / 116 m² | 6 / 12 | 329 / 352 |
| 731 | 852 / 687 | 83 / 116 m² | 6 / 12 | 329 / 328 |
| 20261117 | 938 / 736 | 80 / 116 m² | 6 / 12 | 374 / 353 |

The three realizations contain 4,760 homes. Every seed has eight one-storey and six two-storey room-and-door graphs after abstracting away wall lengths, orientation, mirroring, fixtures and materials. The two-storey room-count percentiles are 8 / 12 / 16 in all three worlds. One-storey plans concentrate at five or six rooms. Their generated area p90 is 143–147 m² and the two-storey p90 is 193–199 m². The corresponding reference p90 values are 120.8 and 181 tiles². The generated median approaches the reference at the working one-metre scale, with a broader upper area tail. Generated rooms are connected components of a single function on one floor. Original room counts use authored labels.

On seed 731 the same 1,539 occupied parcels changed from 913 to 166 distinct full-stack shell masks and from 1,223 to 740 distinct typed partitions under the same symmetry rules. The count of distinct room-and-door graphs rose from seven to fourteen. The most frequent graph fell from 286 to 196 homes. Slimmer buildings with similar dimensions can still differ in how the front door, private rooms, upper floor and yard connect.

The optional exterior kitchen door occurs in 1,032 of 2,637 single-storey and 1,033 of 2,123 two-storey homes. Flood-filling the occupied plan with door and fixture rules verified clear thresholds and private-bedroom and bath access. The catalogue checked direct ground projection at every occupied cell and preserved every v17 address, donor, parcel and single dwelling. The archived v17 upstairs save also restores its original cot, doors, flight and exact bytes. [Full paired building census](../local/evidence/compact-inventory-v18.csv)

The complete affected-pixel land survey found that smaller houses remove 0.132–0.151 km² of building footprint per world and return almost that area to managed lawn. Crop, exposed water and forest totals stay equal within the affected pixels. The classified developed-area proxy gains 0.109–0.122 km² as some pixels cross its managed-open-space threshold. The independent regional sample estimates 4.61–5.11% developed cover. The statewide land-calibration gap remains. New subdivisions, employment land and open space on existing road approaches need a separate evaluation across the entire envelope. [Paired land-cover census](../local/evidence/land-cover-compact-pairs-v18.csv)

#### Native walks and regional travel

The Bevy explorer walks between three occupied homes on the same road. The first door leads into a hall, the second into a living room, and the third house has a usable upper floor. In that house the explorer opens the kitchen door, steps onto the lawn, closes the door, confirms it blocks movement and reopens it from outside. An upstairs reload restores the bedroom position and the open doors. Both routes descend the same stair and finish back on the public road. Each movie contains ten composed views interleaved with continuous walking, captured directly from the game at 1440 × 900 and 15 fps. The movies have no audio track. [Seed 731 walkthrough, 62.7 s](../local/evidence/v18-compact-731-survey/walkthrough.mp4), [seed 42 walkthrough, 62.6 s](../local/evidence/v18-compact-42-survey/walkthrough.mp4), [yard side](../local/evidence/v18-compact-731-survey/07-compact-kitchen-yard.png), [kitchen side](../local/evidence/v18-compact-731-survey/08-compact-kitchen-threshold.png), [upstairs after reload](../local/evidence/v18-compact-731-survey/09-compact-restored-bedroom.png)

| Native run | Walking steps | Chunk-boundary steps | Door checks that blocked then opened | Restored save |
| --- | ---: | ---: | ---: | ---: |
| Seed 731, Survey and Coastal kits | 415 in each | 24 | 8 | 691 bytes |
| Seed 42, Survey kit | 414 | 15 | 8 | 699 bytes |

The two seed-731 runs took the same steps and wrote byte-identical saves. The seed-42 save also round-tripped byte for byte. This exercises the original Rust sandbox save format. [Seed 731 movement and save report](../local/evidence/v18-compact-731-survey/compact-report.json), [replacement-kit run](../local/evidence/v18-compact-731-coastal/compact-report.json), [seed 42 run](../local/evidence/v18-compact-42-survey/compact-report.json)

The seed-731 vehicle run covered 12.512 km, 521 distinct chunks and 46 bridge tiles at 6× driving-clock speed. Its 11,793 sampled frames had zero uncovered views and a peak mesh backlog of zero, with at most 31 resident chunks. On the recorded Radeon 8060S Vulkan adapter, the p95 native frame interval was 10.163 ms and the p95 streaming build time was 1.876 ms. The journey save round-tripped. An exhaustive road regression visited 45,077,223 road and bridge positions across three seeds and 436 links per seed. Workspace verification passed formatting, Clippy with warnings denied, and 178 tests. The normally ignored exhaustive road test passed in a separate release run. [Journey report](../local/evidence/journey-v18-731-survey-6x/journey-survey.json), [workspace verification](../local/evidence/verify-v18.log), [exhaustive road regression](../local/evidence/full-road-surface-v18.log)

#### Implementation anchors and the next building family

| Work | Entry point | Check |
| --- | --- | --- |
| Identify a domestic program and recover its door partners | [Room census](../tools/fringe_building_inventory.py), [packed-door census](../tools/fringe_door_inventory.py) | Count rooms by floor and group by building use. Keep ambiguous edges and unclassified opening types explicit. |
| Fit a plan inside its parcel | [Compact plan](../crates/worldgen/src/regional/fringe/compact.rs) | Select an entry arrangement, reserve the stair and upper opening, partition the supported floor masks, then fit fixture clearances and a secondary exit. |
| Measure structural diversity | [Room and portal topology](../crates/worldgen/src/storeys/topology.rs), [paired census](../crates/worldgen/examples/compact_inventory.rs) | Compare the same addresses under two generator versions. Count shells, typed partitions and room-access graphs separately. |
| Render an inhabited interior and walk it | [Compact fixtures and materials](../crates/bevy_client/src/assembly_view/compact.rs), [native walkthrough](../crates/bevy_client/src/compact_demo.rs) | Enter from the street, try a closed door, go outside through the kitchen, climb, reload upstairs and return to the road. |

The next family proposed at v18 was a short-frontage block with ground-floor shops and dwellings above. The [v19 study](evidence/mixed-use-shops.md) records the resulting distribution analysis, side and front stair programs, independently verified original-game walk and native Bevy captures.

#### Reproduce the source and native comparisons

```powershell
$media = '../Project.Zomboid.v42.22.2/media'
$map = Join-Path $media 'maps/Muldraugh, KY'
py -3 -B tools/fringe_building_inventory.py $map
py -3 -B tools/fringe_door_inventory.py $map (Join-Path $media 'tile_definitions')
cargo run --release --locked -p worldgen --example compact_inventory
cargo run --release --locked -p worldgen --example land_cover -- --compact-pairs --samples 100000
.\tools\dev.ps1 -Action CompactDemo -Seed 731 -Kit survey -RecordVideo local/evidence/compact-neighborhood.mp4
```

### Regional completion criteria

- **Regional geography and movement.** Sample multiple seeds across the entire envelope. Calibrate developed cover, cropland, woodland, and water against clearly defined statistics. Verify downhill drainage, large water bodies and floodplains, a connected hierarchy of regional, county, and settlement roads after stitching, and a route that hands off from vector roads to exact street and bridge tiles. Report post-overlay mileage and land-use distributions.
- **Plausible built density.** Measure dwellings and buildings separately across metro core, suburb, town, village, and rural sites. Use independent parcel and room programs for different districts. Quantify footprint and adjacency variation and expand the verified stairs and save behavior to the sampled building programs and storeys.
- **Continuous native presentation.** Capture metro-to-suburb, town-to-field, and rural bridge traversals through the same generator. Cover travel at walking and vehicle speed with local origin rebasing, route handoff, shadow and silhouette stability, and visible geometry across chunk edges. Keep the explorer readable behind foreground buildings with per-view occlusion. Measure CPU generation and mesh time, total frame latency, allocations, and work backlog on a declared host. Establish a time budget and directional prefetch before driving-scale signoff.

## Existing outpost scenario

| Work | Acceptance |
| --- | --- |
| World generation | Seeded terrain, a connected road network, and two usable outpost layouts. Chunk order and signed coordinate boundaries preserve terrain and road continuity. |
| World state | The stream loads a bounded number of chunks near the explorer and evicts distant ones. Opening doors, collecting a cache, and powering the relay survive regeneration and save/load. |
| Playable Bevy client | Explore by keyboard or route with the mouse, see terrain and objects, complete the expedition, save and restore, and take in-game screenshots. |
| Verification | Run the Rust checks and captured gameplay on multiple seeds through the real Bevy entry point. Verify world changes after restoring the saved expedition. |

Run `tools/dev.ps1 -Action Sandbox -Seed 573114` to explore, `-Action SandboxDemo -Seed 731 -Kit survey` to capture a scripted expedition, and `-Action Verify` for the standalone Rust checks.

### Building assembly and visual kit contract

1. **Generate geometry and circulation.** Derive each outpost plan from the existing seeded building footprint. Use the entrance coordinate as the building ID. Mark a central aisle and supply cross-aisle, then place furniture in rest, work, and storage zones. A generator test reserves every prop slot and checks that the remaining walkable interior stays connected to the entrance.
2. **Query and assemble by chunk.** Get the same full plan in each intersecting chunk and emit each tile or slot from its owning chunk. Use that shared building ID to toggle every roof and wall segment with one cutaway decision. The chunk streamer loads and redraws at most three chunks per update within the 5×5 resident window.
3. **Resolve a kit by semantic role.** The generator gives each slot a role and a cardinal orientation. Kit manifests choose palette, dimensions, and detail variants for the structure, landscape, and furnishings. Selected roles can use a glTF scene with a procedural fallback. The [kit guide](../assets/kits/README.md) records the file paths and coordinate conventions.
4. **Project with Bevy.** An angled orthographic camera preserves the 2.5D reading of the tile grid and uses a ground-plane ray to route right clicks. Lighting and shadows give the furniture and walls depth. Distance and zoom select near, mid, and far chunk detail with hysteresis. Tile edges and the building footprint use fixed coordinates across detail levels. The projection clamps the viewport to the resident neighborhood.
5. **Verify at a common seed.** Play both kits through the same expedition, compare the saves byte for byte, and capture the roofed exterior and furnished cutaway. Capture a wider view from the same interior tile and record which detail levels and imported props are active. Check that the open door, depleted cache, and restored relay survive reload.

The current plan uses one ground level and two outpost archetypes. Rooms are functional floor zones. Furnishings are visual fixtures and use the save's existing terrain and feature collision rules.

### What the distributable shows

The local Build 42.22.2 package contains a compiled town map with room and building definitions already in place. The Java chunk loader first reads the baked tile payload, then conditionally runs a world-generation pass and calls a basement hook. The studio describes town-specific architecture, shared landscaping conventions, and both variant and bespoke basements. This supports a hybrid model for variety across districts, using authored structure, reusable modules, and selected runtime variation. Determining the authoring history of individual layouts would require separate evidence. [The Indie Stone’s Build 42.20 map retrospective](https://projectzomboid.com/blog/news/2026/07/42-20-the-big-glow-up/)

Read-only inspection paired all 4,065 `.lotheader` files under `media/maps/Muldraugh, KY/` with their `.lotpack` files. The headers contain 9,545 building records and 90,867 room records, including 5,263 `emptyoutside` records. About 35.5% of room records use a union of rectangles. Excluding `emptyoutside`, 113 building records include a below-ground room. The counts below measure distinct indoor room levels per building record.

| Distinct indoor room levels | Building records |
| --- | ---: |
| 0 | 297 |
| 1 | 6,605 |
| 2 | 2,279 |
| 3 | 232 |
| 4 or more | 132 |

The `RoomDef` signatures associate a signed level and a rectangle list with a `BuildingDef`. `IsoMetaGrid` exposes coordinate and level lookups, while runtime chunks track realized squares and invalidate render data by level. `HLLevelTransition` and `HLStaircase` expose lower and upper coordinates. `FBORenderCutaways` has per-player occlusion queries and chunk-level wall data. The package’s `basements.lua` and the studio’s mapping guide connect these structures to an authoring workflow where room definitions, stairs, and roof openings carry explicit meaning. [TileZed mapping guide](https://theindiestone.com/forums/topic/21951-the-one-stop-tilezed-mapping-shop/#comment-251715), [Upstairs Downstairs](https://projectzomboid.com/blog/news/2022/09/upstairs-downstairs/)

To reproduce the structural audit, run `javap -classpath projectzomboid.jar -p` from the install root on `zombie.iso.RoomDef`, `zombie.iso.BuildingDef`, `zombie.iso.IsoMetaGrid`, and `zombie.iso.IsoChunk`. Use `-c -p` on `zombie.iso.IsoMetaGrid$MetaGridLoaderThread` and `zombie.iso.IsoChunk` for the header read and load sequence. Match file stems after removing `world_` from `.lotpack` names. The measured `LOTH` headers use little-endian version 1, a tile-name dictionary, chunk width and height, minimum and maximum level, named room records, then building records with room indices. Count each room’s rectangles and level, skip rectangle and object payloads, and group levels by building’s room indices. Every room index was valid and referenced once. All headers left 1,024 trailing bytes. The local `local/reports/world-assembly-audit.json` contains aggregate counts.

### How the shipped map gets building variety

The compiled build exposes three distinct sources of variety. `IsoMetaGrid$MetaGridLoaderThread` reads named room records, signed levels, rectangle unions, and building membership from the headers. `CellLoader.LoadCellBinaryChunk` uses `IsoLot` to load the corresponding tile payload. `IsoChunk` then invokes the conditional world-generation pass and the basement hook. The room and building structures are already in the map at load time. The distributable does not establish whether a particular layout was placed by hand, stamped from a reusable building, or produced by an offline tool.

`IsoWorld.init` calls `Basements.beforeLoadMetaGrid` after the initial header metadata is built and before the saved metadata state is restored. It reads the previously resolved module choices from `map_basements.bin` or uses the world seed to choose compatible templates, saves the result, and registers the building and room records. A site can provide a specific list or allow the general pool. `canPlaceAt` checks stair orientation, fits the translated module within allowed bounds where specified, and tests overlap. `Basements.onNewChunkLoaded` sends intersecting placements to `NewMapBinaryFile.SpawnBasementInChunk`, where the tile payload is realized, room bindings updated, and stair openings applied. The local install has 147 `.pzby` files in `media/basement_access/`. For an original module with a local stair anchor, compute its origin as the world stair anchor minus the oriented local anchor, then validate its translated volume, opening, and both landings. Resolve the module once for the building and let each chunk project its part.

`RandomizedBuildingBase.ChunkLoaded` checks an existing `BuildingDef` and waits for it to stream in before dispatching a story. `RBBasic.randomizeBuilding` and the base class work with existing squares, rooms, doors, windows, containers, and props. These routines give a layout distinct occupation or events. Structural generation and room-aware dressing can therefore be separate passes with independent seed keys. `HLLevelTransition` also exposes `(x, y, z)` endpoints independently of the room coverage, so stair connectivity belongs in the circulation plan.

Two other passes work at finer granularity. `LoadGridsquarePerformanceWorkaround$ItemPicker` fills eligible unexplored containers through `ItemPickerJava`, which selects from distribution rules using the current room and container type. `IsoCell.ProcessSpottedRooms` marks a room's first discovery and calls `VirtualZombieManager.roomSpotted`. Chunk loading can fill the remaining eligible part of a discovered room, using recorded room IDs to avoid applying it twice. The save paths preserve per-room discovery, per-container exploration, and per-chunk spawn records. An original generator can use the same separation of scope for building stories, room occupation, and fixture contents. Give each pass its own deterministic key and persist its outcome if visiting or streaming can change it. The inspected reference loot, occupancy, and story paths also call shared random functions. Their behavior alone does not establish order-independent outcomes.

The studio's BuildingEd lets map makers place and align objects, define rooms, and reuse building templates. WorldEd lets them place buildings across the map. The JAR also includes a separate `BuildingRoomsEditor` that can import an existing building, validate labeled rectangles on a level, and apply room metadata to live squares. `PlayerRoomsFile` persists those edits in the current save. The installed radial-menu entry is disabled by a literal `false` guard. This editor is evidence of a data model and an editing workflow. The package gives no count of how often that workflow was used to build the shipped map. [The Indie Stone’s BuildingEd and WorldEd overview](https://projectzomboid.com/blog/news/2013/02/hello-hello-we-are-the-modding-tools/)

There is a second runtime path for deriving room metadata from player construction. `IsoRegions` schedules topology updates after square changes. `DataChunk.floodFill`, `linkRegionsOnSide`, and `recalcRoofs` identify enclosed connected areas across chunks. `WorldRegionToMetaGrid` filters for enclosure and roof coverage, creates user-defined room records, and groups storeys. This gives the Bevy compiler a validation model. After placing a plan's walls, openings, and props, flood-fill the projected geometry and compare its components with the planned access graph. The observed runtime path starts with constructed geometry. [The Indie Stone’s region and shelter overview](https://projectzomboid.com/blog/news/2018/06/zedlights/)

`IsoCell.PlaceLot` resolves tile references from the `.lotpack` payload through the header dictionary. `CellLoader.DoTileObjectCreation` interprets tiles as objects such as doors, windows, and appliances. This separates room metadata from the tile and fixture layer before runtime dressing. The installed world-generation prefabs are two road stamps. The file list does not establish a building-plan generator in that prefab pipeline.

The geometry audit examined all 4,065 matched headers in the main map. It excludes `emptyoutside` when measuring indoors. Within each building it compares exact tile unions and room boundaries after removing translation, rotation, and mirroring. Fingerprints preserve tile dimensions, absolute signed levels, and vertical alignment while ignoring room names, rectangle decomposition, art, and props. The audit reads the metadata and checks that the payload files are present.

| Measure | Result |
| --- | ---: |
| Building records with indoor geometry | 9,248 of 9,545 |
| Distinct whole-building indoor coverage patterns | 2,088 |
| Distinct whole-building room segmentations | 2,614 |
| Records sharing a room segmentation with at least one other record | 7,139 of 9,248 |
| Indoor rooms with a nonrectangular tile union | 30,597 of 85,604 |
| Buildings with different indoor coverage on at least two levels | 1,645 of 2,643 multilevel records |
| Indoor room count per indoor building, median and 90th percentile | 5 and 16 |

These measurements distinguish repeated interiors from changes in their coverage and partitions. Repetition occurs alongside a long tail of layouts. About 36% of the indoor rooms use an irregular shape and about 62% of multilevel records change indoor coverage across floors. Eight room levels fall outside their header’s declared range. The audit retains their recorded levels and reports the discrepancy. Indoor room coverage can omit parts of a structure, and room boundaries alone cannot establish a door, a traversable connection, a dwelling count, or the number of basements added at runtime.

#### Reuse across buildings and differences across storeys

The 85,604 indoor room records contain 144,402 rectangle pieces. A piece can describe an alcove or a wing that belongs to the same room. Of the 9,248 records with indoor geometry, 8,241 span more than one 8 × 8 runtime chunk and 684 span more than one 256 × 256 metadata cell. `BuildingDef.CalculateBounds` records the intersecting chunks. `isFullyStreamedIn` consults that set before whole-building operations. For the original generator, the stable building ID should own the complete plan, with chunk-local data derived from it.

The following comparisons keep the two floors in a common coordinate frame and use consecutive recorded levels. A change in indoor coverage may be a setback, wing, void, offset, or some other difference in room coverage. The data do not identify the roofline or the cause of each change.

| Adjacent indoor levels | Different indoor coverage | Same coverage, different partitions | Same coverage and partitions |
| --- | ---: | ---: | ---: |
| Ground to first upper, 2,637 pairs | 1,551 (58.8%) | 961 (36.4%) | 125 (4.7%) |
| Upper to upper, 709 pairs | 452 (63.8%) | 108 (15.2%) | 149 (21.0%) |

The changed-coverage pairs can be divided by exact tile overlap, keeping the same XY coordinates across levels.

| Changed coverage | Upper is a strict subset | Upper is a strict superset | Both add and remove tiles | No overlap |
| --- | ---: | ---: | ---: | ---: |
| Ground to first upper | 1,225 (79.0%) | 154 | 167 | 5 |
| Upper to upper | 387 (85.6%) | 37 | 26 | 2 |

This makes two rules worth implementing separately. First, re-partition the same outline for a different program, such as retail at grade and housing above. Second, choose a subset of the occupied lower floor and retain the common core, as for a shorter bedroom level over a rear wing. Treat overhangs, offsets, and voids as explicit building features with their own support and circulation checks. The table measures indoor room coverage, so a removed tile alone does not identify a setback, mezzanine, or roof.

An exact inset is a strict subset equal to the lower room mask clipped to the higher mask's bounding rectangle. No tile is added. The changed bounds indicate which edges moved.

| Pairs with nested coverage | Single-edge inset | Multi-edge inset | Interior or mixed change |
| --- | ---: | ---: | ---: |
| Ground to first upper, 1,225 pairs | 480 | 363 | 382 |
| Upper to upper, 387 pairs | 31 | 212 | 144 |

Clipping is sufficient to reproduce the mask relationship in 843 of the ground-to-upper pairs and 243 of the upper-to-upper pairs. It establishes a simple operation for an original generator. The observed median area loss over all nested pairs is 16.3% from ground to first upper and 74.6% in the upper-to-upper sample, where small indoor tower, landing, or roof-level rooms can produce large changes in coverage. Room records alone do not identify the exterior wall or structural roof outline.

Counting only consecutive labeled indoor levels from grade, the distributable has 317 records at three to five levels, 44 at six or more, and 11 at eight or more. P50 ground indoor coverage is 427, 1,044 and 1,357 tiles, respectively. The 44 six-plus records occur in 23 metadata headers, with as many as six in one header. This gives two criteria to preserve in the original downtown model. Taller forms should cluster and should have more ground coverage than ordinary building types. The records measure indoor labels and give no count of usable stairs or residential units.

When each floor is normalized independently, 271 ground-floor coverage shapes admit multiple observed room segmentations and account for 5,962 of 9,102 ground-floor records. Among 3,381 upper-floor records, 810 use segmentations also observed in a different normalized building stack. This is evidence for reuse at the level of floors and for multiple room plans inside one envelope. Inferring the exact template library or a layout's authorship requires authoring sources or provenance beyond the packed map.

#### Condition variety on building size and floor position

The full header audit groups the 9,102 building records with indoor space at grade by their exact ground-level room coverage. Repetition here means at least one other grade record has the same normalized room partitions after translation, rotation, and reflection. Window placement, wall construction, doors, and furnishings are outside this comparison.

| Ground indoor area in tiles | Records | Ground room count, p50 / p90 | With indoor level 1 | Repeated ground partition |
| --- | ---: | ---: | ---: | ---: |
| 1–30 | 2,247 | 1 / 1 | 1.6% | 98.5% |
| 31–80 | 3,177 | 4 / 5 | 23.3% | 88.6% |
| 81–160 | 1,979 | 6 / 7 | 35.5% | 66.4% |
| 161–400 | 1,185 | 9 / 18 | 60.3% | 62.9% |
| Over 400 | 514 | 16 / 39 | 86.8% | 16.0% |

The upper-floor comparison excludes grade-to-first-upper pairs. A terminal transition reaches the highest recorded indoor level in that building, which can include a small roof-access room. The area ratio is upper indoor coverage divided by lower indoor coverage within each pair. The terminal and intermediate groups belong in separate height rules.

| Consecutive pairs starting above grade | Pairs | Strictly smaller nested upper coverage | Median upper/lower area | Same aligned coverage and partition |
| --- | ---: | ---: | ---: | ---: |
| Intermediate | 348 | 115 (33.0%) | 100.0% | 107 (30.7%) |
| Terminal | 361 | 272 (75.3%) | 27.7% | 42 (11.6%) |

The separate `worldmap.xml` file provides a check on exterior shape. Among 9,558 building features with a single polygon ring, all contours have orthogonal edges after removing duplicate and collinear vertices. The 5,969 residential-tagged contours have a median of six corners and a 95th percentile of 16. Of those, 5,306 share their contour with another residential feature under translation, rotation, and reflection. The retail and commercial category has 287 repeated contours among 672 features. These are map-display outlines. Group by the feature's `building` tag and apply the shoelace area formula and cyclic vertex normalization within each tag to reproduce the comparison.

A room program in this audit is the multiset of case-folded indoor room labels on each signed floor, preserving counts while dropping positions. Of the 2,033 observed programs, 251 occur with more than one geometric partition, including 6,642 building records. Conversely, 187 geometric partitions occur with more than one arrangement of labels. These labels include map-specific tags and can group functions differently from the original Bevy engine. They establish that room requirements, partition geometry, and the assignment of room functions are useful independent design inputs.

#### Which rooms stack above one another

The audit keeps the actual XY positions of adjacent floors and asks whether bathrooms or kitchens overlap vertically. Each row includes only floor pairs where both floors contain that service. Exact case-folded labels are `bathroom` or `wc` for the first group and `kitchen` for the second. The upper-floor footprint includes every labeled indoor room except `emptyoutside`. The baseline scatters the same number of upper service tiles uniformly within that footprint. Expected overlap for one pair is the upper service area multiplied by the fraction of the upper footprint directly above lower service tiles.

| Lower to upper | Service | Floor pairs with any overlap | Total shared tiles | Expected shared tiles |
| --- | --- | ---: | ---: | ---: |
| Grade to first upper | Bathroom | 623 / 1,952 | 8,580 | 2,422 |
| Grade to first upper | Kitchen | 30 / 41 | 2,978 | 674 |
| Upper to upper | Bathroom | 187 / 275 | 8,013 | 697 |
| Upper to upper | Kitchen | 94 / 96 | 11,525 | 1,972 |

For the bathroom pairs, 32% overlap at grade to first upper and 68% higher in the stack. The upstairs bathroom tiles overlap 11.5 times as often in aggregate as the footprint baseline predicts. When floor pairs with identical coverage and partitions are excluded, this ratio is still 8.7. The baseline controls floor outline and service area. Room shape, exterior walls, repeated buildings and shared authorship can also contribute. The observation measures labeled rooms and gives no locations for pipes or fixtures.

In the Bevy fitter, give adjacent residential floors a preference for bathroom overlap after reserving stairs and admissible room areas. Grade with public or retail use can accept a different service arrangement. A setback can also break the stack to preserve a legal landing or a private doorway. Record the eligible pairs, overlap, dwellings, and rejected fits by floor transition before making this rule a default. The local full-map result is in `local/reports/building-service-audit.json` under `vertical_service_alignment`.

Use size and use to decide how much geometry to reuse. Small housing and outbuildings can share a compact library of bars and wings. Larger retail, civic, and industrial lots benefit from more service and circulation options. A tall building can repeat a run of typical floors, then use a separate terminal program with a supported setback, plant room, or roof access. These are original design decisions informed by the measured distributions.

Run the aggregate audit from the repository root. The report contains counts and distributions.

```powershell
py -3 -B tools/building_inventory.py '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY'
```

The current run is saved locally as `local/reports/building-program-audit.json`. Reproduce the Java observations from the install root with `javap -classpath projectzomboid.jar -p -c` on `zombie.buildingRooms.BuildingRoomsEditor`, `zombie.buildingRooms.PlayerRoomsFile`, `zombie.iso.BuildingDef`, `zombie.iso.IsoCell`, and `zombie.iso.CellLoader`. For the topology update path, follow the class calls from `IsoRegions.squareChanged` to `WorldRegionToMetaGrid`.

### Design for many buildings and storeys

| Layer | Inputs and algorithm | Output |
| --- | --- | --- |
| District and parcel | Sample district-level rules for frontage, parcel width, setbacks, yards, density, and common uses. Fit a building family to each site and rotate the entrance toward an accessible frontage. | A stable parcel ID, legal envelope, entrance and services, and a weighted building program. |
| Program and massing | Author a small set of original programs such as a workshop with a loft, a row dwelling, and a corner shop over a cellar. Each specifies required and optional rooms, area ranges, adjacency and daylight needs, and allowed level counts. Sample footprint families such as bar, wing, and courtyard within the envelope. | A room graph and per-storey footprints. Program variants change access, room arrangement, or shell shape. |
| Shared circulation | Place entrances, corridors, and stair cores before splitting the floor. Reserve both stair landings and the opening in the upper floor. Align supports and limit unsupported floor spans. | Walkable corridor cells, paired stair endpoints, and void and support masks. |
| Room segmentation | Split the remaining space with deterministic axis-aligned cuts. Allow a room to unite adjacent rectangles for alcoves or wings. Use minimum widths and graph adjacency to prune candidates. Search a bounded number of alternatives in stable order, then use a validated original template if the site cannot satisfy the program. | Non-overlapping typed rooms on each level and candidate shared edges. |
| Walls, openings, and cover | Derive walls from room boundaries and assign each shared edge a canonical key. Insert required door portals on compatible edges and windows on suitable exterior edges. Derive exposed roof patches from upper-floor coverage and keep roof and occlusion ownership by building and storey. | Wall, door, and window records, roof patches, and a navigation graph with horizontal portals and vertical links. |
| Furnishing and appearance | Place semantic fixtures along eligible room edges and sampled anchor points. Reject footprints that block door swings, stairs, fixture approaches, or the path from the entrance. Apply kits after topology and circulation pass. | Furnished plans that can use different materials, meshes, and LODs with the same traversal. |

Use independent seed keys for parcel, program, partition, and furnishing decisions. Bake each complete `BuildingPlan` in a well-defined order before slicing its tiles, edges, and fixtures into `(ChunkCoord, Storey)` buckets. Stable building and room IDs let a wall boundary, roof, or stair refer to the same plan across chunks. A storey is a signed integer associated with a horizontal `Point`. The gameplay projection owns floor support, walkability, doors, and stair transitions. Bevy chooses visible rooms and storeys per viewer and keeps LOD independent of collision. Signed coordinates and seed identity survive chunk eviction.

The graph-to-plan approach follows published examples that generate a room program before optimizing geometry. Constrain one or two small programs first and measure layout rejection and fallback rate before scaling generation. [Merrell et al., *Computer-Generated Residential Building Layouts*](https://paulmerrell.org/wp-content/uploads/2021/06/floorplan-final.pdf), [Raistrick et al., *Infinigen Indoors*](https://openaccess.thecvf.com/content/CVPR2024/papers/Raistrick_Infinigen_Indoors_Photorealistic_Indoor_Scenes_using_Procedural_Generation_CVPR_2024_paper.pdf)

The early regional generator varied use, frontage, setbacks, footprint, height, and furnishings. Its generic path in `district.rs` uses a midpoint partition, and the legacy upper layout in `storeys.rs` repeats one geometry and prop list. The version 5 workshop introduced an explicit room program and a separate loft mask. The native stair runs established movement, streaming, and save behavior for both models.

1. **Workshop with a partial mezzanine.** Reuse an original workshop parcel and full-height shell. Draft an enclosed entry, work bay, storage room, and a service passage. Give it two seeded arrangements with different portal graphs, such as storage through the work bay or through the passage. Reserve the first stair and its landing before placing partitions. Cut the mezzanine mask so part of the bay is open above. Fit doors on shared edges, then place props on the remaining legal slots. Keep the street door as the building ID and use the existing saved ground-door state for the first set of interior doors. Compile the complete plan once for the lot before projecting each intersecting chunk. Introduce this behind a new generator version so saved coordinates and doors retain their previous meaning.
2. **Exercise the complete route.** Check that walls, doors, and ownership agree in point lookups, streamed tiles, and the complete plan. Check horizontal reachability with fixtures in place, safe paired stair landings, floor support, and chunk order independence. Across three seeds, measure the two distinct portal graphs, candidate fallback rate, and mezzanine-to-ground walkable area. Capture a native run through a seam-spanning example that opens an interior door, climbs, saves and reloads on the loft, then descends. Run the same route under two art kits and compare checkpoint save bytes.
3. **Extend the program library.** Add a row dwelling program with explicit unit boundaries and a corner shop with a stockroom and separately accessed upstairs use. Use room requirements, adjacency, access, daylight, wet-wall alignment, and minimum spans to filter a bounded set of original layouts. After above-ground navigation passes, add an optional below-ground module using the same stair contract. Key floor-specific door state by signed level and location when introducing interactive doors there. Tall stacks can repeat a residential floor where appropriate, with distinct lobby, service, and roof levels.
4. **Prove district density and streaming.** Select building programs by parcel frontage, block pattern, district use, and development intensity. Keep a family coherent on its block and vary its interior topology within that family. Count residential units separately from entrances, and report normalized shell and portal graph repeats, floor-coverage changes, rejected candidates, and fallbacks by district. Assemble neighboring parcels, compare streamed projections with a bulk build, and capture a native route that enters several building types at multiple zoom levels. Record resident tiles, visible geometry, chunk rebuilds, and generation time. The render kit continues to supply meshes and materials for the compiled plan.

#### Version 8 detached-house implementation plan

Two-storey detached houses were the first regional residential pilot. Version 7 varied frontage, dimensions, and some rear wings. Its generic path partitioned grade near the midpoint and reused one geometry and furnishing list upstairs. The fitted apartments, mixed-use shop, and workshop established the room plans, portals, and partial upper footprint used for the three version 8 house families.

| Original house family | Ground and stair circulation | Upper support and segmentation |
| --- | --- | --- |
| Center hall | Street door leads to a hall that serves living and kitchen rooms separately. The first stair runs beside the hall. | A broad upper mask serves bedrooms off a common landing. Align the bathroom service edge with the ground-floor kitchen or bath. |
| Side hall and rear wing | Side passage connects the street door and stair to a rear kitchen. The street-facing living room and the kitchen have separate passage doors. | An upper bar covers the main body. The rear wing stays low, giving it its own roof and changing the first floor's daylight edges. |
| Rear stair and partial upper floor | The front room leads to a cross passage with service access and a rear stair. Reserve a turning area at the stair before partitioning the ground level. | A compact bedroom floor sits over the deeper part of the shell. Set the upper edge back over the front room and explicitly reserve the staircase opening. |

1. **Choose a family from the block and lot.** Give each block a seed-stable mix keyed by frontage, width, depth, and neighboring use. Sample a small ordered list of families and dimensional variants using the parcel seed. Run that list against the same legal parcel and collision checks as v7. Keep failed-fit reasons in the sampler. This lets the district look coherent while keeping the choice independent of chunk load order.
2. **Compile from requirements to geometry.** Give each family a required room and shared-access graph with minimum room dimensions and exterior wall requirements. Place hall and stairs first. Split the remaining mask along legal edges, with an additional rectangle where a room wraps around a core. Fit the upper occupied mask against supported ground and reserve upper and lower approaches. For each floor, derive roof patches from the portions of its occupied mask exposed above, with explicit stair openings carried separately. Use the same canonical boundary keys for walls and door portals across all intersecting chunks.
3. **Validate the result seen by a player.** Flood-fill the realized walkable tiles with furnished prop footprints and door states applied. Compare horizontal movement and vertical links to the planned room graph. Check that bedroom and service access, stair clearances, and affected chunk seams work through normal movement. Keep layout, dressing, and art seeded independently. Store the original layout under a new generator version and replay v7 saves under their recorded version.
4. **Measure variety at a fixed density.** Run the same 144 district windows on v7 and the candidate. Count distinct portal graphs per house family by room roles and links, ignoring coordinates. Separately compare normalized occupied masks, physical room partitions, upper-to-ground coverage, and exact-repeat group sizes. Report these by tier alongside fit rejections and legacy fallbacks, with room size and per-plan generation time. Keep local memory bounded to the building plans requested by the streamed neighborhood. Keep regional dwelling and street inventories as regression comparisons so a planned interior change has a measurable footprint and cost.
5. **Prove two different programs in game.** Capture two seam-spanning houses through the native Bevy executable with the same art kit. Walk from the street into the living and service rooms, climb, save and reload, then descend and exit. Inspect the upper roof offsets and room cutaways. Replay one walkthrough with the second kit and compare the save bytes. Use the runtime plans to verify direct tile queries, streamed projections, and normal movement agree across the seam.

Keep the program compiler in `worldgen`, movement and persistence in `sandbox_world`, and projected meshes, room cutaways, and material kits in Bevy. This permits headless generation audits and lets the native app spend its frame budget on the resident neighborhood. Intentional landmarks can enter the same pipeline as authored original plans, with validation and streaming shared by every family. [Bevy Quick Start](https://bevy.org/learn/quick-start/introduction/)

#### Scaling the building grammar

Author a program once for each recurring building use. Keep its required rooms, access, and light and clearance requirements in the family. Give it a few compatible footprint and service-core choices. A block selects families and material proportions together. Parcels then vary depth, height, setback, floor program, and room partition within those families. This yields recognizable streets with meaningful differences inside neighboring buildings.

Build each candidate in this order.

1. Reserve legal frontage, entrances, stairs, landings, and any shared service spine. Keep public paths, residential circulation, and service access explicit in the topology.
2. Pick each floor's supported occupied mask, including repeated floors and deliberate setbacks. Keep core cells common to the connected levels. Reserve shafts and stair openings before placing walls.
3. Pack rooms around the core with bounded axis-aligned splits. Use unions of rectangles where a wing, alcove, or wrapped room needs them. Admit candidates only when required adjacencies have a usable shared edge and the exterior walls can take required windows.
4. Place portals and fixtures, then flood-fill the actual walkable geometry to verify the required routes and access restrictions. A room label or contact between rooms cannot prove reachability.
5. Commit one versioned plan per building. Derive chunk, storey, and visibility data from that plan. Seed furnishing and materials separately so a visual kit change cannot alter the save or layout.

Use three independent fingerprints to judge variety: the stack of occupied masks, physical room partition boundaries, and the labeled graph of traversable portals and stairs. Compare repeat groups and nearby repeats within the same building family and district. Track failed fits and fallbacks so the measurements include parcels where a rule cannot generate its intended layout. Audit many windows headlessly and select a small number of native Bevy routes to show the entrances, interior routes, and storey differences.

#### Walk-up pilot implementation plan

Start with ordinary suburban walk-up apartments. In the v14 survey, 530 fitted apartments across 24 metro suburban windows on seeds 42, 731, and 20261117 yielded four distinct portal graphs. The same audit found 154 in 2,867 metro-core apartments. Suburban lots give the next compiler a clear baseline for changing interiors while maintaining lot admission, the exterior envelope, dwelling yield, and the street network. The existing detached houses, storefront stacks, setbacks, towers, cellars, and industrial mezzanines provide working stage and camera examples. See `local/evidence/district-variety-v14.csv`.

The v14 side-hall house rerun on seed 731 gives the pilot a native capture baseline. The plan spans four chunks and shrinks from 84 ground footprint tiles to 77 upstairs, including the stair opening. The route visits the living room and kitchen, proves that the closed bedroom door blocks its approach, saves and reloads upstairs, then returns to the street. See `local/evidence/house-v14-side-hall-wing-731-survey/`.

1. **Resolve topology from the plan.** Start in `worldgen` with a shared query over `BuildingStoreys`. Identify each connected room component by building ID, signed level, and its smallest tile. Identify doors by their signed position and stairs by their two landings. Record which components each portal connects and distinguish public, shared, private, and service access where the program declares them. Validate the links against actual cells with props applied. Replace the audit and Bevy room probes’ parallel component searches after checking agreement on existing versions. This is a derived query and leaves the save schema intact.
2. **Fit one program two ways.** Select a fixed-height suburban apartment parcel and reserve its street approach, stair flights, landings, and services. Fit the same unit count and room requirements to the same supported floor masks. In the first candidate, a common hall serves successive private doors. In the second, the landing serves two vestibules behind operable shared doors, adding portals before the unit entries. Fit the remaining private rooms around those paths. Use eligible shell dimensions and entry side to choose the bounded candidate set. For each, place shared circulation, reserve perimeter light for living and sleeping rooms, group kitchen and bathroom service edges, then partition the remaining area. Publish only plans with valid openings, accessible private entrances, and no alternate path into a closed unit. Keep the validated existing fit when both alternatives fail and record the rejected rule.
3. **Extend by floor and use.** On proven plans, compile a grade lobby or retail floor independently of the run of typical floors, and compile a terminal floor to its own supported mask. Treat public and private routes as separate graph constraints. Reuse the same compiler for an original attached dwelling and a small public-use building only after it has generated the two apartment circulation patterns through normal parcel admission. Leave exceptional landmarks available as authored original plans that use the same graph, validation, and streaming interfaces.
4. **Keep generation out of the render loop.** Version any change that alters projected geometry or persisted door coordinates. Derive plan candidates from stable world, parcel, level, and purpose keys. Generate the complete plan before partitioning ownership by chunk and storey. Measure how often point, chunk, and Bevy active-floor queries expand it. If repeat expansion is significant, keep a bounded cache of resident plans keyed by world seed, generator version, and building ID. Bevy projects the result into meshes, cutaways, LOD, and interchangeable kit assets. [Bevy ECS](https://bevy.org/learn/quick-start/getting-started/ecs/)
5. **Compare and walk both alternatives.** Run matched v14 and candidate windows across the three seeds. Report successful fits and fallbacks, grade and upper mask changes, room partitions, portal graphs, and neighboring repeats by program. Require real topology differences under the same shell, matched dwelling counts for the chosen pilot, agreement between whole-plan and chunk projections, and no blocked stair or required room. Through `Sandbox::step`, `interact`, and `use_stairs`, walk from sidewalk to both apartment arrangements, open one unit while the neighbor stays closed, traverse a chunk seam, save and reload upstairs, and descend. Capture the route in Bevy with focused cutaways. Repeat one verified route with a second kit and compare the save bytes.

### Verified assembly checkpoint

Formatting, Clippy with warnings denied, and all 32 workspace tests pass. Native Bevy demos rendered five validated 1440×900 PNGs per run into a fixed offscreen target. The runs exercised both outpost archetypes, both visual kits, and loading a kit JSON by path. Manual play uses the regular Bevy window and F12 capture.

| Demo | Steps | Chunks visited | Chunk evictions |
| --- | ---: | ---: | ---: |
| Seed 731 field station, `coastal` | 147 | 6 | 30 |
| Seed 731 field station, `survey` | 147 | 6 | 30 |
| Seed 20261117 storehouse, `assets/kits/survey.json` | 118 | 4 | 25 |

Both seed-731 kits produced identical saves, matching the original procedural checkpoint’s save byte for byte. The wider cutaway kept the same player tile and building ID while switching the core chunks from near to mid detail. The Survey lantern loaded from glTF in the close shot. The overview used the procedural detail rules. In all three runs, loading restored the open door, empty cache, and powered relay. See the captures and `playthrough.json` in `local/evidence/assembly-731-coastal/`, `local/evidence/assembly-731-survey/`, and `local/evidence/assembly-20261117-survey/`.

### Verified procedural checkpoint before assembly

The renderer samples the same generated terrain on both sides of each chunk edge and batches terrain and objects into one mesh per resident chunk. The world state loads up to three chunks per frame within a 5×5 window and discards the generated base when it leaves that window. The save carries the seed, generator and schema versions, player position, and sparse feature edits.

The full Rust verification passed formatting, Clippy with warnings denied, and 22 tests. The generator tests cover route connectivity across 98 seeds, signed road and chunk seams, load-order independence, and variation across seeds. State tests cover load budgets, collision, feature edits after eviction, restoration, and malformed save rejection.

| Bevy expedition | Steps | Chunks visited | Chunk evictions | Recovered after load |
| --- | ---: | ---: | ---: | --- |
| Seed 731, field station | 147 | 6 | 30 | Open door, empty cache, powered relay |
| Seed 42, field station | 116 | 6 | 25 | Open door, empty cache, powered relay |
| Seed 20261117, storehouse | 118 | 4 | 25 | Open door, empty cache, powered relay |

Each playthrough used the native Bevy entry point and produced four in-game screenshots. Repeated playthroughs over seed 731 also exercised replacement of an existing save. See the seed directories under `local/evidence/` for the screenshots, saved state, and `playthrough.json`.

The current world uses a single ground layer, fixed road spacing with seed-dependent bends, two outpost archetypes, and local routing. The simulation covers exploration and durable interactions around one expedition objective.

## Archived compatibility checkpoint

The historical R0–R3 compatibility research checkpoint has been archived to [CHANGELOG.md](CHANGELOG.md#prior-compatibility-checkpoint).
