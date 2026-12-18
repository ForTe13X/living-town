<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#whats-new-in-v51">v51 Highlights</a> ·
  <a href="#showcase">Showcase</a> ·
  <a href="#telemetry">Telemetry</a> ·
  <a href="#honest-completion-metrics">Completion Audit</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#comparison">Comparison</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#archive">Archive</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/kpi-strip-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/kpi-strip-light.svg">
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v51 KPI strip: 136/136 Master Critic (96.20/100), 55.8 FPS RTX 4090 crowd-4000, 102,400-resident 16-shard SLSAVE01 in 4.21 ms, 9.29 s cold v300 and 597/597 full-PBR" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## What's New in `v51`

`v51` ships **Sculpted Anatomical CC0 `v3.2`** with `O(1)` elevated `CivicPlaza` masonry-slab grounding and a **`+29.5%` RTX 4090 `--crowd 4000` FPS boost** (`43.1 -> 55.8 FPS`), expands `[F12]` gameplay with multi-stage **Civic-Crisis** arcs, 4-stage conserved **Regional Freight**, and a scripted keyboard/mouse E2E harness, adds click-free **8-Venue Doorway Transition DSP** + spatialized **`48 kHz` FACS formant dialogue voice** + automated **Dual-GPU Visual/Audio CI**, and closes **`Q-011`** (`96` multi-room rural interiors across `24` `v300` towns in `9.29 s`), **`Q-014`** (`102,400`-resident `16`-shard `SLSAVE01` soak in `4.21 ms`), and **`Q-018`** (`RoutineProp` smoothstep scale-in & chronological report indexing) — advancing the Unified 7-Pillar Master Critic from `132/132` (`v50`) to **`136 / 136 PASS`** (**Harmonic Balance `96.20 / 100`**, live gates `S61–S64`) and lifting **Report 70 Honest Completion** from `85.3%` to **`87.5% Net`** (`97.6%` raw − `10.2%` candid open gaps):

- **Sculpted Anatomical CC0 `v3.2`, Elevated `0.247 m` Plaza Grounding & `55.8 FPS` RTX 4090 Crowd-4000 (Gate `S61`, `Q-012` DONE):** Refined `cc0_human_v3_sculpt_lod0/1.glb` (`8.569`/`0.883 MiB`, `72j/42m`, `38j/6m`) & `modular_wardrobe_v3_sculpt.glb` (`9.740 MiB < 10 MiB`, `100` meshes, `54.03 MiB <= 58 MiB` char VRAM, `100%` CC0 with zero paid external assets) eliminating side-hair grazing sheen, adding barber-tapered `56×14` `ScalpCap` + feathered `AlphaMode::Mask` temple contours, and verifying `0.0 mm` walk-stride blazer/collar/chest clearance + `0` HM08 closed-boot skin pixels. Wired `O(1)` `0.247 m` `CivicPlaza` masonry-slab & `0.255 m` octagon-apron grounding (`0` buried ankles, `0.725 m` planter rims blocked), `Crowd4000FastPath` (`0.063–0.116 ms/frame`, `0 B` churn), `CrowdVatMaterial` prepass bypass (`0` sky-blue depth-prepass artifacts), and `160`-citizen (`<= 32 m`) CC0 `v3.2` skeletal promotion — boosting live RTX 4090 `--quality high --crowd 4000` from `43.1 FPS` (`23.23 ms`) to **`55.8 FPS` (`p50 = 17.927 ms`, `-22.8%` frame time; `p95 = 29.148 ms`, `-35.1%`; `stream_view p95 = 0.360 ms < 0.80 ms`)**.
- **Civic-Crisis Arcs, 4-Stage Conserved Regional Freight & Keyboard/Mouse E2E Harness (Gate `S62`, `Q-004` DONE):** Added `3/3` multi-stage `CivicCrisisArc`s (`WinterGridBrownout`, `RiverLeveeReinforcement`, `ClinicSupplyTriage`), conserved 4-stage `Farm -> GranaryWarehouse -> Depot -> RetailMerchant` `RegionalFreightContract`s across `v300` venues, and `36` structured quest templates (`64+` deterministic multi-day quests, `28`-day full-arc verification, `100%` `SLSAVE01` round-trip, `0` double-apply) wired into zero-overlap `[F12]` (`1/4..4/4`) & Tab `5/5`, verified by `3/3` `interactive_gameplay_e2e` real `KeyCode` + `MouseButton` tests (`[V]`, `[M]/[G]/[H]`, `[F12]/[Shift+F12]`, `[U]` `ShareBread` isolation, `[F5]/[F9]`).
- **Continuous 8-Venue Doorway Transition DSP, `48 kHz` Spatial FACS Voice & Dual-GPU Parity CI (Gate `S63`, `Q-015` & `Q-019` DONE):** Added `#![forbid(unsafe_code)]` `InteriorTransitionDspBus` smoothly cross-fading LPF cutoff, early reflections, Sabine/Eyring RT60, occlusion, and `5`-stem `AdaptiveMusicStemMix` across all `8` `VenueAcousticClass`es (`max_step = 0.00830`, `0` clicks/NaNs/denormals), coupled deterministic `48 kHz` stereo formant voice synthesis (`synthesize_spatial_dialogue_voice_48k`) directly to `ResidentDNA` + `24`-ch ARKit FACS `jawOpen` (`r = 0.950 >= 0.85`, `-5.20 dBFS`, `0` clip), and shipped `tools/ci_dual_gpu_visual_diff.py --strict` enforcing **AMD Radeon 8060S DX12 ↔ NVIDIA RTX 4090 Vulkan** visual & stereo audio parity (`SSIM = 0.9201`, `2× SSIM = 0.9283`, `p10_luma = 42.80 / 29.67 > 8.0`, `0` corrupt tiles, `48 kHz` WAV `-9.00 / -9.00 dBFS`, `0` clip).
- **`Q-011` `24`-Town Multi-Room Outer Rural Interiors (`9.29 s` `v300`), `Q-014` `102,400`-Resident `16`-Shard `SLSAVE01` Soak & `Q-018` Scale-In Ease (Gate `S64`, `Q-011`/`Q-014`/`Q-018` DONE):** Streamed `96` multi-room outer rural compounds (`FarmlandHomestead`, `TimberBarn`, `GrainSiloGranary`, `RuralGeneralStore` with `5×5` OBB stone retaining plinths, `0` hillside grass intrusion, `96` conserved agricultural sockets at `0.000 mm` error, `0` SAT overlaps, `14 <= 24` Ring-3 draws) across all `24` default `v300` towns in **`9.29 s`** cold build (frozen `G6 v215 sha16 = 3717faedb8f96c1d`), verified **`102,400`** active residents across `16` county `SLSAVE01` shards (**`117.68 B/resident <= 304 B`**, parallel tick + dirty-shard save **`4.21 ms` avg / `5.03 ms` max `< 30.0 ms`**, `max_shard = 808 KiB << 64 MiB`, bit-exact BLAKE3 round-trip + `7/7` tamper rejection), and smoothed `RoutineProp` switches with a `0.22 s` cubic smoothstep scale-in curve.

---

## Showcase

Direct Vulkan and DX12 captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `14/14` cross-vendor `u32` PCG shaders, `597/597` full-PBR GLBs, `48 kHz` stereo `acoustics_3d` + `8`-venue doorway transition DSP + `48 kHz` FACS dialogue voice with `0` clipping, **`136 / 136 PASS`** Master Critic). Full `1440×900` HD featurettes (with `48 kHz` spatial stereo audio) &amp; dual-GPU CI captures live on [**Release `showcase-2026-12-18-v51`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v51).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v48-gameplay-zeroclip.gif" alt="v48-v51 ZeroClip embodied kinematics, 35mm CharGen cast, Glacial Tarn dock and moored skiff, Guild Atelier sunlit interior, and CivicPlaza F8 Steadicam meadow walk" width="100%" />
      <br />
      <strong><code>v48–v51</code> ZeroClip Kinematics, Sculpted CC0 <code>v3.2</code> &amp; <code>48 kHz</code> Stereo</strong><br />
      <code>v13</code> Bollo-2018 inertial kinematics, <code>v14</code> ZeroClip <code>4×</code> CCD + OGC cloth, <code>+2.00 mm</code> sole guard, Sculpted CC0 <code>v3.2</code> + <code>0.247 m</code> Plaza grounding + 24-ch FACS voice &amp; handoffs, <code>55.8 FPS</code> RTX 4090 crowd-4000, and sticky <code>F8</code> follow-cam.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v44-castle-anatomy-sanctuaries.gif" alt="v43-v44 GlacierCellar cleaver, BasaltHearth geothermal forge, Burger Frontier craft grill, Viceroy Vault brass lantern, and Peak Castle candlelit hall" width="100%" />
      <br />
      <strong><code>v43–v44</code> Sanctuaries, Candlelit Castle &amp; Gastronomy</strong><br />
      All <code>14 / 14</code> biopic &amp; castle sanctuaries with <code>2K</code> PBR sweeps, <code>10</code> bone-socketed held props (<code>GlacierCleaver</code>, <code>BrassLantern</code>, <code>LuthierViolin</code>), and live <code>F7</code>/<code>F12</code> resident anatomy &amp; gameplay HUD.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v37-cinema-alpine-cast.gif" alt="v33-v37 2.39:1 CinemaScope 14 Rue de Seine Plan-Sequence, 1-draw 1,100-SKU Konbini, Glacial Tarn botanical conifers, and Alpine Pilgrim KCC climbers" width="100%" />
      <br />
      <strong><code>2.39:1</code> CinemaScope, <em>14 Rue de Seine</em> &amp; <code>1,100+</code>-SKU Konbini</strong><br />
      Haussmann × Machiya parallax block, walk-in <code>72/28</code> Konbini packing <code>1,100+</code> 3D SKUs in <code>1</code> GPU draw call with <code>0 mm</code> fixed shelves, branched alpine conifers, and live KCC/AVBD mooring physics.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-transit-cutaways.gif" alt="Walkable cutaway transit interiors: XD40 bus, CTA 5000 metro, Boeing 737-800 airliner, and Incat 26 m harbor ferry" width="100%" />
      <br />
      <strong>Walkable Multi-Modal Transit Cutaways</strong><br />
      Zero-rabbithole commutes inside live cutaway buses, underground metros, regional railcars, harbor ferries, and commercial airliners with conserved physical cargo.
    </td>
  </tr>
</table>

---

## Telemetry

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/critic-telemetry-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/critic-telemetry-light.svg">
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town v51 136-Gate Unified 7-Pillar Master Critic (96.20/100) and v37-v51 gate progression" width="100%" />
  </picture>
</p>

### `v51` Unified 7-Pillar Master Critic (`136 / 136 PASS` · Harmonic Balance `96.20 / 100`)

| Pillar | Gate Range | `v51` Mean | Highlights |
| :--- | :---: | :---: | :--- |
| **Visual Craft (`V`)** | `V1–V8` (`8/8`) | **`94.70`** | `597/597 (100%)` full-PBR GLBs, `0` orphan LODs, Dual-GPU CI `SSIM = 0.9201`, `0.00%` stutter, `8.6 ms` frame budget |
| **Domain & Axioms (`D`)** | `D1–D10` (`10/10`) | **`95.04`** | NERC N-1, SEMI S2, ICAO 1:50, NFPA 130/SGSA, `0 / 4,380` BFO/DOLCE/UN `A01–A08` violations |
| **Anthropology (`AEH`)** | `AEH1–AEH8` (`8/8`) | **`92.66`** | `1,200 × 365d` ATUS/ICATUS chronobiology, `65.9%` third-place sociality, `0%` apperception lock |
| **City Planner (`CP`)** | `CP1–CP9` (`9/9`) | **`95.23`** | `420` settlements, Alonso bid-rent, `100%` frontage & 400 m park access, Zipf `P1/P2 = 1.81` |
| **Physics Oracle (`P`)** | `P1–P5` (`5/5`) | **`97.00`** | OBVHS `0` overlaps, 6-DoF settling (`0.00 mm` clip), 8-pontoon boat + AVBD mooring, Gothic DSM (`FoS = 17.5`) |
| **Animation & ZeroClip (`A`)** | `A1–A32` (`32/32`) | **`97.48`** | Bollo-2018 inertialization, `+2.00 mm` sole guard, `100%` ZMP balance, `4×` CCD (`0` tunnels), `RoutineProp` `0.22 s` ease, `SlmMicroActAdapter` (`0.03 µs`) |
| **Seamless World & Loop (`S`)** | `S1–S64` (`64/64`) | **`98.21`** | Crowd-4000 `55.8 FPS` + CC0 `v3.2` + Plaza slab (`S61`), `3/3` Civic-Crisis + 4-stage Freight + E2E (`S62`), 8-venue transition DSP + `48 kHz` FACS voice (`S63`), `Q-011` `96` rural interiors + `Q-014` `102.4k` `16`-shard `SLSAVE01` (`S64`) |

- **Streaming, Worldgen, Sharded Soak & High-Crowd Benchmarks (`v51`):** Cold uncached `v300` county build **`9.29 s`** (`< 10.0 s`, bit-exact `G6 = 3717faedb8f96c1d`, `24` towns, `356` urban rotated interiors + `96` multi-room rural compounds) · RTX 4090 `--quality high --crowd 4000` live route **`p50 = 17.927 ms` (`55.8 FPS`, `+29.5%` vs `v50`)**, **`p95 = 29.148 ms` (`-35.1%`)**, `p99 = 47.369 ms`, **`stream_view p95 = 0.360 ms`** (`< 0.80 ms`), VRAM peak **`6,669.0 MiB`** · `Q-014` **`102,400`-resident `16`-shard `SLSAVE01` soak `4.21 ms` avg / `5.03 ms` max** (`117.68 B/resident <= 304 B`, `max_shard = 808 KiB << 64 MiB`, bit-exact BLAKE3 round-trip) · Sculpted CC0 `v3.2` character VRAM **`54.03 MiB <= 58.0 MiB`** · `InteriorTransitionDspBus` `8` venues (`max_step = 0.00830`, `0` clicks) + `48 kHz` FACS voice (`jawOpen r = 0.950`, `-5.20 dBFS`, `0` clip) · Dual-GPU CI (`8060S` DX12 vs `4090` Vulkan) `SSIM = 0.9201`, WAV `-9.00 / -9.00 dBFS` (`0` clip).

---

## Honest Completion Metrics

To prevent metric inflation, `v51` tracks an explicit **Report 70 Honest Completion Ledger** (`crates/sandbox_world/src/completion_metrics.rs`) that deducts verified open engineering gaps from raw implementation progress across 8 weighted tracks:

> **`v51` Headline:** **`97.6%` raw implemented** − **`10.2%` candid gap deduction** = **`87.5%` net completion** (**`+2.2 pp`** vs `v50` `85.3%`; **`12.5%` remaining to `100%`**).

| ID | Track | Weight | Raw | Gap Deduction | **Net** | Status | Open Gaps Tracked Candidly |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `T1` | Worldgen, Regional Atlas & `[M]` Map | `15%` | `99.5%` | `-5.5%` | **`94.0%`** | `NEAR_COMPLETE` | Multi-season crop-growth visual stages & upper hayloft ladder/mezzanine vertical interior traversal across rural barns |
| `T2` | Isometric (PZ) Core Gameplay & Agency | `20%` | `96.5%` | `-12.5%` | **`84.0%`** | `STRONG` | Multi-hour human playtest pacing & difficulty curve tuning; emergent multi-household co-op guild governance & municipal election depth |
| `T3` | Characters, Biomechanics & Zero-Clip | `15%` | `97.5%` | `-10.5%` | **`87.0%`** | `STRONG` | Multi-actor group choreography (`>2` actors); live dynamic facial micro-wrinkle normal maps; continuous OGC cloth-to-held-prop collision response |
| `T4` | Visual Craft, Dual-GPU & Asset Catalog | `15%` | `97.0%` | `-13.0%` | **`84.0%`** | `STRONG` | Legacy Tier-2 `--strict-p2` imported GLB geometry debt (`102` high-vertex / `225` aspect-outlier props); bespoke weathered rural agricultural prop meshes |
| `T5` | Spatial Audio & Acoustic Soundscape | `10%` | `98.0%` | `-8.0%` | **`90.0%`** | `NEAR_COMPLETE` | Multi-speaker cocktail-party dynamic voice ducking & physical Doppler vehicle pass-by synthesis |
| `T6` | Streaming, Performance & `SLSAVE01` | `10%` | `98.0%` | `-9.0%` | **`89.0%`** | `NEAR_COMPLETE` | Multi-hour continuous interactive desktop session soak & cross-driver DX12/Vulkan PSO disk-cache warm persistence |
| `T7` | ArchViz Dev Tooling & Automated Critics | `8%` | `99.0%` | `-6.0%` | **`93.0%`** | `NEAR_COMPLETE` | Windowed OS hardware-cursor DPI scaling visual regression fuzzing across ultrawide/HiDPI aspect ratios |
| `T8` | Governance, R&D Hygiene & Shipping | `7%` | `96.0%` | `-16.0%` | **`80.0%`** | `STRONG` | `20` immutable legacy report prefixes (disambiguated in `Q-018` `INDEX.md`); periodic R&D archive maintenance |

---

## Architecture

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/architecture-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/architecture-light.svg">
    <img src="docs/charts/architecture-light.svg" alt="Living Town 4-stage Rust and Bevy workspace pipeline: worldgen, sandbox_world, bevy_client, Master Critics" width="100%" />
  </picture>
</p>

---

## Comparison

| Dimension | **Living Town (`v51`)** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed `9.29 s` `v300` (`Z1–Z4` + `Q-010` urban + `Q-011` `96` multi-room rural compounds) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Camera & Play** | **Two-Mode `[V]`**: `ISO (PZ)` cutaway default + ArchViz Dev/Showcase + `[F12]` Crisis/Freight/Quests/Dialogue | Fixed top-down / lot cam | God-view only | Top-down grid | Debug viewer |
| **Interiors & Audio** | **Cutaways + `1`-draw `1,100+`-SKU** (`0 mm` shelves) + `8`-venue click-free doorway DSP & `48 kHz` FACS voice | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Characters & Transit** | **Sculpted CC0 `v3.2`** (`72j/42m`, `0.247 m` Plaza grounding, FACS, handoffs) + **live cutaway** transit | Closed commercial | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved `67M`-SKU + 4-stage Regional Freight**, `3/3` Civic Crises, `BFO/UN`, `16`-shard `102.4k` `SLSAVE01` | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`4,000`-crowd RTX 4090 `55.8 FPS`**, `102,400`-res `4.21 ms` soak, async `8060S` SLM `8/8` firewall, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU (verified via automated `ci_dual_gpu_visual_diff.py --strict` across **NVIDIA RTX 4090 Vulkan** and **AMD Radeon 8060S DX12**).

```powershell
# Launch v51 in default ISO (PZ) tactical gameplay mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Launch with the interactive [F12] Housing/Career/Crisis-Freight/Quests/Dialogue console open (tabs 0..3)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --gameplay-panel 0

# Launch directly in ArchViz Dev/Showcase mode on CivicPlaza, Glacial Tarn, or 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit glacial-lake
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit rue-de-seine --cinema-scope --cinema-rail 12

# Force DirectX 12 backend (auto-preferred on AMD Radeon 8060S with OnceLock DXC cache)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --dx12

# Verify formatting, zero-warning Clippy, scripted E2E harness, and 136-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:**
- **Camera & Modes:** `[V]` toggle **`ISO (PZ)`** default ↔ **`ARCHVIZ (DEV/SHOWCASE)`** · `WASD` / `RMB` move · `[Q]` rotate/orbit · `[F4]` `2.39:1` CinemaScope · `[F8]` Steadicam follow-cam
- **Gameplay Loop (`EPIC-Z6-GAMEPLAY`):** `E`/`I` inspect · `LMB` ray-pick citizen · `[F7]` 5-Tab Resident/Gameplay/Acoustics HUD (`N`/`P` cycle) · `[F12]` interactive Housing/Career/Crisis-Freight/Quests/Dialogue console (`Shift+F12` cycle, `Ctrl+F12` screenshot) · `[U]` share bread · `[F9]` cook & share meal / load · `[F10]` maritime supply-shock relief · `[F11]` buy/sell market trade · `[F5]` save (`SLSAVE01`)
- **Worldview Atlas & Overlays:** `[M]` Worldview Atlas (`[G]` coverage, `[H]` live ATUS activity heatmap, wheel zoom, `Enter`/`Shift+Click` fast-travel) · `[F6]` Alpine HUD

---

## Archive

<details>
<summary><strong><code>v51</code> 12-Panel Proof Sheet &amp; Full HD Video Releases (<code>v51</code> → <code>v7b</code>)</strong></summary>

<br />

![Living Town v51 12-panel proof sheet: Sculpted CC0 v3.2 0.247 m CivicPlaza grounding, HM08 closed-boot footwear, RTX 4090 Crowd-4000 at 55.8 FPS, F12 Housing/Career/Quests-Freight/FACS-Dialogue console, Q-011 multi-room rural cutaways, and Regional Atlas v300](docs/media/showcase-v51-sheet.jpg)

- **Latest Public Video Release (`v48–v51`, `1440×900`, [`showcase-2026-12-18-v51`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v51)):**
  [`v48` ZeroClip, Gameplay &amp; `48 kHz` Spatial Stereo 4-Act `86s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v51/living-town-v48-gameplay-zeroclip-4act-stereo.mp4) ·
  [`v51` Dual-GPU CI Capture — RTX 4090 Vulkan](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v51/living-town-v51-dual-gpu-ci-rtx4090-vk.mp4) ·
  [`v51` Dual-GPU CI Capture — Radeon 8060S DX12](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v51/living-town-v51-dual-gpu-ci-8060s-dx12.mp4) ·
  [`v51` 12-Panel High-Res Proof Sheet](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v51/showcase-v51-sheet.jpg)
- **Archived Releases:**
  [`showcase-2026-12-14-v46`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46) (`v43–v46`) ·
  [`showcase-2026-12-13-v37`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13-v37) (`v33–v37`) ·
  [`showcase-2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13) (`v28–v30`) ·
  [`showcase-2026-12-12`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-12) (`v22–v24`) ·
  [`showcase-2026-12-10`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-10) (`v7b` `10m 30s` &amp; 24h continuous day)

</details>

<details>
<summary><strong>Workspace Crates, Audits &amp; Documentation Index</strong></summary>

<br />

- **Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Multi-GPU & Audits:** `./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release -Adapter 'NVIDIA GeForce RTX 4090'` · `python tools/ci_dual_gpu_visual_diff.py --help` · `python tools/audit_extension_packs.py` · `python tools/audit_fixture_sockets.py`
- **Docs:** [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Building plan](docs/building-implementation-plan.md) · [Terrain & climate](docs/terrain-climate-plan.md) · [Inhabited worlds](docs/evidence/inhabited-worlds.md) · [Working neighborhoods](docs/evidence/working-neighborhoods.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
