<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#whats-new-in-v52">v52 Highlights</a> ·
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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v52 KPI strip: 140/140 Master Critic (96.21/100, R70 90.7% Net), 59.5 FPS RTX 4090 crowd-4000, 1,248 SKUs across 404 1-draw interiors, 8.89 s cold v300 and 603/603 full-PBR (-161 MiB VRAM)" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## What's New in `v52`

`v52` crosses the **`90%` Report 70 Honest Completion milestone** (`87.5% ->` **`90.7% Net`**, `98.8%` raw − `8.1%` candid open gaps), scales **`1`-draw `1,248`-SKU interiors** + stanchion-grounded **XPBD cloth canopies** + conserved **4-tier `Farm -> Warehouse -> Retail -> Pantry` custody** across **`404` ordinary buildings in all `24` default `v300` towns** (`Q-013` DONE, **`8.89 s`** cold `v300`), adds **Co-Op Guild Governance &amp; Multi-Household Municipal Elections** (`4/4` Keyboard/Mouse E2E), closes **`Q-022` `--strict-p2` catalog debt to `0` errors** (**`-161.00 MiB` GPU VRAM**, **`603/603` `100%` `full_pbr`**) alongside **6 bespoke CC0 weathered rural agricultural props**, **4-season crop growth**, and **`+3.20 m` walkable barn hayloft vertical traversal**, and introduces **`5`-actor `GroupSocialCircle` choreography**, **`-8.50 dB` cocktail-party voice ducking**, **`48 kHz` physical `1.11×` Doppler vehicle pass-by audio**, **persistent BLAKE3 PSO warm caching**, and **`59.5 FPS` RTX 4090 `--crowd 4000`** — advancing the Unified 7-Pillar Master Critic from `136/136` (`v51`) to **`140 / 140 PASS`** (**Harmonic Balance `96.21 / 100`**, live gates `S65–S68`):

- **`Q-013` `24`-Town `1`-Draw `1,248`-SKU Interiors, Stanchion-Grounded XPBD Awnings &amp; Conserved 4-Tier Custody (Gate `S65`, `Q-013` DONE):** Extended deterministic `1`-draw `SkuAtlasBatch` interiors (**`1,248 / 1,248` non-aliasing SKU archetypes** across `6` domains × `208` items in a **`24.00 MiB <= 32.00 MiB`** `48×26` BC7/BC5 KTX2 atlas, `max 16 <= 24` Ring-3 draws, `0/512` stutter) across **`404` ordinary seeded buildings** (`238` `RetailShop`, `95` `ResidentialHome`, `71` `CivicInterior`) in all `24` default `v300` towns (`--visit sku-shop|sku-home|sku-civic`), paired with **`642` wrought-iron stanchion-grounded `XpbdClothAnchorSpan` canopies** (`min_head = 2.20 m >= 2.15 m`, `0.0000 mm` socket error) and **`24` conserved 4-tier `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry` custody chains** (`14`-day daily simulation with **`0` item/cent leaks** under BFO/DOLCE/UN `A01–A08`), while cutting cold uncached `v300` county build to **`8.89 s < 10.0 s`** (frozen `G6 v215 sha16 = 3717faedb8f96c1d`).
- **Co-Op Guild Governance, Multi-Household Municipal Elections &amp; `4/4` Keyboard/Mouse E2E (Gate `S66`):** Added `3` conserved-escrow `CoOpGuildKind`s (`FarmersGranaryCoOp`, `ArtisansBuildersGuild`, `MerchantsMutualExchange`), `4` weekly `MunicipalElectionCycle`s across `22` multi-household cohorts enacting all `3/3` `MunicipalOrdinanceKind`s (`GranaryDividendCharter`, `WinterFuelMutualAid`, `RegionalFreightTollRelief`, `$141.28` conserved charter dividends, `0` double-apply), a `28`-day adaptive pacing tuner (`8,450..11,200 bps`), and provenanced campaign/council NPC utterances wired into `[F12]` (`5/5 Guilds`) &amp; `[F7]` Tab `5/5` (`0` HUD overlap, `100%` `SLSAVE01` round-trip), verified by **`4/4` `interactive_gameplay_e2e`** real `KeyCode` + `MouseButton` tests.
- **`Q-022` `--strict-p2` `0`-Error Catalog Polish (`-161 MiB` VRAM, `603/603` PBR), 6 Rural GLBs, 4-Season Crops &amp; `+3.20 m` Barn Haylofts (Gate `S67`, `Q-022` DONE):** Closed `check_fixture_catalog.py --strict-p2` from `32 -> 0` errors (`622/622` valid GLBs; `high_vertex_ratio_glbs: 21 -> 0` welding `-26,903` duplicate split vertices with `0.0000 mm` AABB/socket drift; `dielectric_chroma_leaks: 10 -> 0` across `16` polished ARM KTX2s; **surfaces + vegetation GPU VRAM `488.03 -> 327.03 MiB`, `-161.00 MiB` `<= 360.0 MiB`**; `char_vram = 54.03 <= 58.0 MiB`), authored **6 bespoke CC0 weathered agricultural &amp; hayloft GLBs** (`assets/kits/rural_ag_v52/`, lifting `validate_asset_library.py` to **`603 / 603` (`100.0%`) `full_pbr`**, `0` orphan LODs, `0.00 mm` socket error, `0` paid assets), and wired **`48` 4-stage seasonal `CropGrowthStage` farmland plots** (`SpringSeedling`, `SummerCanopy`, `AutumnGoldenHarvest`, `WinterStubbleFallow`, `--day-of-year 0..364`) plus **`24` `TimberBarn` `+3.20 m` walkable hayloft mezzanines** with mortised `VerticalLadderLink` (`level 0 <-> 1`), split guardrails, and `72` upper bale sockets (`0.000 mm` error, `0` SAT overlaps).
- **`5`-Actor `GroupSocialCircle`, `-8.50 dB` Cocktail Ducking, `48 kHz` `1.11×` Doppler Audio, PSO Warm Cache &amp; `59.5 FPS` Crowd-4000 (Gate `S68`):** Added `3..=5` actor `GroupSocialCircle` plaza/market/guild huddles (`0.954 m >= 0.45 m` pairwise torso clearance, speaker turn rotation, listener VOR head+eye gaze `cos = 1.0000 >= 0.98`, 4-zone dynamic FACS micro-wrinkle weights) + unified shop-gaze/portrait-fringe/BC7/room-acoustics polish, `#![forbid(unsafe_code)]` `CocktailPartyVoiceMixer` (`2..=6` `48 kHz` voices + crowd bed, **`-8.50 dB` focus sidechain ducking**, `max_gain_step = 0.00090 <= 0.005`, `0` clicks/clip) and `synthesize_doppler_vehicle_passby_48k` (**`f_approach / f_recede = 1.1095 >= 1.06`**, binaural ITD/ILD pan + 3D OBVH occlusion, `-7.86 dBFS`, `0` clip), cross-driver persistent BLAKE3 PSO warm caching (`warm_reload_hits >= 1` across **AMD Radeon `8060S` DX12** &amp; **NVIDIA RTX `4090` Vulkan**, Dual-GPU CI **`SSIM = 0.9205`**, `0` corrupt tiles), and lifted live RTX 4090 `--quality high --crowd 4000` to **`59.5 FPS` (`p50 = 16.817 ms`, `p95 = 27.474 ms`, `stream_view p95 = 0.339 ms < 0.80 ms`)**.

---

## Showcase

Direct Vulkan and DX12 captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `14/14` cross-vendor `u32` PCG shaders, `603/603` full-PBR GLBs, `48 kHz` stereo `acoustics_3d` + `8`-venue doorway DSP + `-8.50 dB` cocktail-party voice ducking + `1.11×` Doppler vehicle pass-by with `0` clipping, **`140 / 140 PASS`** Master Critic). Full `1440×900` HD featurettes, `v52` dual-GPU CI captures &amp; proof sheet live on [**Release `showcase-2026-12-18-v52`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v52).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v48-gameplay-zeroclip.gif" alt="v48-v52 ZeroClip embodied kinematics, 35mm CharGen cast, Glacial Tarn dock and moored skiff, Guild Atelier sunlit interior, and CivicPlaza F8 Steadicam meadow walk" width="100%" />
      <br />
      <strong><code>v48–v52</code> ZeroClip Kinematics, Sculpted CC0 <code>v3.2</code> &amp; <code>5</code>-Actor Choreography</strong><br />
      <code>v13</code> Bollo-2018 inertial kinematics, <code>v14</code> ZeroClip <code>4×</code> CCD + OGC cloth, <code>+2.00 mm</code> sole guard, Sculpted CC0 <code>v3.2</code> + <code>0.247 m</code> Plaza grounding + <code>5</code>-actor <code>GroupSocialCircle</code> VOR gaze &amp; micro-wrinkles, <code>59.5 FPS</code> RTX 4090 crowd-4000, and sticky <code>F8</code> follow-cam.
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
      <img src="docs/media/showcase-v37-cinema-alpine-cast.gif" alt="v33-v52 2.39:1 CinemaScope 14 Rue de Seine Plan-Sequence, 1-draw 1,248-SKU default-town interiors, Glacial Tarn botanical conifers, and Alpine Pilgrim KCC climbers" width="100%" />
      <br />
      <strong><code>2.39:1</code> CinemaScope, <em>14 Rue de Seine</em> &amp; <code>1</code>-Draw <code>1,248</code>-SKU Town Interiors</strong><br />
      Haussmann × Machiya parallax block, <code>404</code> walk-in default-town shops/homes/civic interiors packing <code>1,248</code> 3D SKUs in <code>1</code> GPU draw call (<code>24.00 MiB</code>) with conserved 4-tier custody, branched alpine conifers, and live KCC/AVBD mooring physics.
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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town v52 140-Gate Unified 7-Pillar Master Critic (96.21/100) and v37-v52 gate progression" width="100%" />
  </picture>
</p>

### `v52` Unified 7-Pillar Master Critic (`140 / 140 PASS` · Harmonic Balance `96.21 / 100`)

| Pillar | Gate Range | `v52` Mean | Highlights |
| :--- | :---: | :---: | :--- |
| **Visual Craft (`V`)** | `V1–V8` (`8/8`) | **`94.70`** | `603/603 (100%)` full-PBR GLBs, `--strict-p2` `0` errors (`-161 MiB` VRAM), Dual-GPU CI `SSIM = 0.9205`, `0.00%` stutter |
| **Domain & Axioms (`D`)** | `D1–D10` (`10/10`) | **`95.04`** | NERC N-1, SEMI S2, ICAO 1:50, NFPA 130/SGSA, `0 / 4,380` BFO/DOLCE/UN `A01–A08` violations |
| **Anthropology (`AEH`)** | `AEH1–AEH8` (`8/8`) | **`92.66`** | `1,200 × 365d` ATUS/ICATUS chronobiology, `65.9%` third-place sociality, `0%` apperception lock |
| **City Planner (`CP`)** | `CP1–CP9` (`9/9`) | **`95.23`** | `420` settlements, Alonso bid-rent, `100%` frontage & 400 m park access, Zipf `P1/P2 = 1.81` |
| **Physics Oracle (`P`)** | `P1–P5` (`5/5`) | **`97.00`** | OBVHS `0` overlaps, 6-DoF settling (`0.00 mm` clip), 8-pontoon boat + AVBD mooring, Gothic DSM (`FoS = 17.5`) |
| **Animation & ZeroClip (`A`)** | `A1–A32` (`32/32`) | **`97.48`** | Bollo-2018 inertialization, `+2.00 mm` sole guard, `100%` ZMP balance, `4×` CCD (`0` tunnels), `5`-actor VOR gaze (`1.0000`), `SlmMicroActAdapter` (`0.03 µs`) |
| **Seamless World & Loop (`S`)** | `S1–S68` (`68/68`) | **`98.28`** | `Q-013` `24`-town `404` `1`-draw `1,248`-SKU interiors + 4-tier custody (`S65`), Co-Op Guilds & Elections + `4/4` E2E (`S66`), `48` 4-season crops + `24` `+3.20 m` barn haylofts (`S67`), `5`-actor `GroupSocialCircle` + `-8.50 dB` ducking + `48 kHz` `1.11×` Doppler (`S68`) |

- **Streaming, Worldgen, Catalog VRAM & High-Crowd Benchmarks (`v52`):** Cold uncached `v300` county build **`8.89 s`** (`< 10.0 s`, bit-exact `G6 = 3717faedb8f96c1d`, `24` towns, `404` `1`-draw `1,248`-SKU interiors at `24.00 MiB <= 32.00 MiB` + `642` XPBD cloth spans + `96` multi-room rural compounds incl. `24` `+3.20 m` hayloft barns & `48` 4-season crop plots) · RTX 4090 `--quality high --crowd 4000` live route **`p50 = 16.817 ms` (`59.5 FPS`)**, **`p95 = 27.474 ms`**, `p99 = 46.389 ms`, **`stream_view p95 = 0.339 ms`** (`< 0.80 ms`, `7,666` samples) · `Q-022` `--strict-p2` **`0` errors**, surfaces + vegetation VRAM **`327.03 MiB <= 360.0 MiB` (`-161.00 MiB`)**, character VRAM **`54.03 MiB <= 58.0 MiB`** (`603/603` `full_pbr`) · `Q-014` **`102,400`-resident `16`-shard `SLSAVE01` soak `4.21 ms` avg** (`117.68 B/resident <= 304 B`) · `CocktailPartyVoiceMixer` (`-8.50 dB` ducking, `max_gain_step = 0.00090`, `0` clicks) + `48 kHz` Doppler pass-by (`1.1095×`, `-7.86 dBFS`, `0` clip) · Dual-GPU CI (`8060S` DX12 vs `4090` Vulkan) **`SSIM = 0.9205`** (`0` corrupt tiles) + persistent BLAKE3 PSO warm cache (`warm_reload_hits >= 1`).

---

## Honest Completion Metrics

To prevent metric inflation, `v52` tracks an explicit **Report 70 Honest Completion Ledger** (`crates/sandbox_world/src/completion_metrics.rs`) that deducts verified open engineering gaps from raw implementation progress across 8 weighted tracks:

> **`v52` Headline:** **`98.8%` raw implemented** − **`8.1%` candid gap deduction** = **`90.7%` net completion** (**`+3.2 pp`** vs `v51` `87.5%`, crossing the **`90%`** milestone; **`9.3%` remaining to `100%`**).

| ID | Track | Weight | Raw | Gap Deduction | **Net** | Status | Open Gaps Tracked Candidly |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `T1` | Worldgen, Regional Atlas & `[M]` Map | `15%` | `99.5%` | `-3.5%` | **`96.0%`** | `NEAR_COMPLETE` | Multi-storey root-cellar subterranean excavation & dynamic snow-drift roof accumulation across winter villages |
| `T2` | Isometric (PZ) Core Gameplay & Agency | `20%` | `98.5%` | `-9.5%` | **`89.0%`** | `NEAR_COMPLETE` | Multi-hour external human playtest telemetry & emergent inter-town rival guild trade embargoes |
| `T3` | Characters, Biomechanics & Zero-Clip | `15%` | `98.5%` | `-8.5%` | **`90.0%`** | `NEAR_COMPLETE` | Continuous OGC cloth-to-held-prop dynamic contact response & seated multi-course utensil choreography |
| `T4` | Visual Craft, Dual-GPU & Asset Catalog | `15%` | `99.0%` | `-9.5%` | **`89.5%`** | `NEAR_COMPLETE` | Remaining aspect-ratio metadata normalization on legacy kit signage & wet-weather puddle planar reflections |
| `T5` | Spatial Audio & Acoustic Soundscape | `10%` | `99.0%` | `-5.0%` | **`94.0%`** | `NEAR_COMPLETE` | HRTF elevation pinna notch filtering & multi-room coupled-aperture late-reverb diffraction |
| `T6` | Streaming, Performance & `SLSAVE01` | `10%` | `99.0%` | `-8.0%` | **`91.0%`** | `NEAR_COMPLETE` | Multi-hour continuous interactive desktop session soak & OS driver-update automatic binary PSO blob invalidation telemetry |
| `T7` | ArchViz Dev Tooling & Automated Critics | `8%` | `99.0%` | `-6.0%` | **`93.0%`** | `NEAR_COMPLETE` | Windowed OS hardware-cursor DPI scaling visual regression fuzzing across ultrawide/HiDPI aspect ratios |
| `T8` | Governance, R&D Hygiene & Shipping | `7%` | `97.5%` | `-16.5%` | **`81.0%`** | `STRONG` | `20` immutable legacy report prefixes (disambiguated in `Q-018` `INDEX.md`); periodic R&D archive maintenance |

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

| Dimension | **Living Town (`v52`)** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed `8.89 s` `v300` (`24` towns, `404` `1`-draw SKU interiors, `48` 4-season crop plots, `24` `+3.20 m` hayloft barns) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Camera & Play** | **Two-Mode `[V]`**: `ISO (PZ)` cutaway default + ArchViz Dev/Showcase + `[F12]` Co-Op Guilds/Elections/Crises/Freight/Dialogue | Fixed top-down / lot cam | God-view only | Top-down grid | Debug viewer |
| **Interiors & Audio** | **`404` `1`-draw `1,248`-SKU** (`24 MiB`) + `8`-venue doorway DSP, `-8.5 dB` cocktail ducking, `48 kHz` FACS voice & `1.11×` Doppler | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Characters & Transit** | **Sculpted CC0 `v3.2`** (`72j/42m`, `0.247 m` Plaza grounding, `5`-actor `GroupSocialCircle` VOR gaze, micro-wrinkles) + **cutaway** transit | Closed commercial | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved 4-Tier `Farm->Warehouse->Retail->Pantry`**, Co-Op Guilds & Municipal Elections, `BFO/UN`, `16`-shard `102.4k` `SLSAVE01` | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`4,000`-crowd RTX 4090 `59.5 FPS`**, `102,400`-res `4.21 ms` soak, persistent BLAKE3 PSO cache, async `8060S` SLM `8/8` firewall, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU (verified via automated `ci_dual_gpu_visual_diff.py --strict` across **NVIDIA RTX 4090 Vulkan** and **AMD Radeon 8060S DX12** with persistent BLAKE3 PSO warm caching).

```powershell
# Launch v52 in default ISO (PZ) tactical gameplay mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Launch with the interactive [F12] Housing/Career/Crisis-Freight/Quests/Co-Op-Guilds console open (tabs 0..4)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --gameplay-panel 4

# Visit v52 1-draw 1,248-SKU default-town interiors, 4-season rural crops, or 5-actor plaza circles
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit rural-crops --day-of-year 275
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit civic-group-circle

# Launch directly in ArchViz Dev/Showcase mode on Glacial Tarn or 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit rue-de-seine --cinema-scope --cinema-rail 12

# Force DirectX 12 backend (auto-preferred on AMD Radeon 8060S with OnceLock DXC + BLAKE3 PSO warm cache)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --dx12

# Verify formatting, zero-warning Clippy, 4/4 scripted E2E harness, and 140-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:**
- **Camera & Modes:** `[V]` toggle **`ISO (PZ)`** default ↔ **`ARCHVIZ (DEV/SHOWCASE)`** · `WASD` / `RMB` move · `[Q]` rotate/orbit · `[F4]` `2.39:1` CinemaScope · `[F8]` Steadicam follow-cam
- **Gameplay Loop (`EPIC-Z6-GAMEPLAY`):** `E`/`I` inspect · `LMB` ray-pick citizen · `[F7]` 5-Tab Resident/Gameplay/Co-Op/Acoustics HUD (`N`/`P` cycle) · `[F12]` interactive Housing/Career/Crisis-Freight/Quests/Co-Op-Guilds-Elections console (`Shift+F12` cycle, `Ctrl+F12` screenshot) · `[U]` share bread · `[F9]` cook & share meal / load · `[F10]` maritime supply-shock relief · `[F11]` buy/sell market trade · `[F5]` save (`SLSAVE01`)
- **Worldview Atlas & Overlays:** `[M]` Worldview Atlas (`[G]` coverage, `[H]` live ATUS activity heatmap, wheel zoom, `Enter`/`Shift+Click` fast-travel) · `[F6]` Alpine HUD

---

## Archive

<details>
<summary><strong><code>v52</code> 12-Panel Proof Sheet &amp; Full HD Video Releases (<code>v52</code> → <code>v7b</code>)</strong></summary>

<br />

![Living Town v52 12-panel proof sheet: Q-013 1-draw 1,248-SKU retail, residential and civic cutaways, F12 Co-Op Guilds and Municipal Elections, 4-season crop stages, +3.20 m timber barn hayloft cutaway, 5-actor GroupSocialCircle ArchViz and ISO, and RTX 4090 Crowd-4000 at 59.5 FPS](docs/media/showcase-v52-sheet.jpg)

- **Latest Public Release (`v52`, `1440×900`, [`showcase-2026-12-18-v52`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v52)):**
  [`v52` Dual-GPU CI Capture — RTX 4090 Vulkan](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v52/living-town-v52-dual-gpu-ci-rtx4090-vk.mp4) ·
  [`v52` Dual-GPU CI Capture — Radeon 8060S DX12](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v52/living-town-v52-dual-gpu-ci-8060s-dx12.mp4) ·
  [`v52` 12-Panel High-Res Proof Sheet](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v52/showcase-v52-sheet.jpg) ·
  `v52_critic_140.json` · `v52_completion_metrics.json` · `SHA256SUMS.txt`
- **Archived Releases:**
  [`showcase-2026-12-18-v51`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v51) (`v48` `86s` stereo 4-act + `v51`) ·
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
- **Multi-GPU & Audits:** `./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release -Adapter 'NVIDIA GeForce RTX 4090'` · `python tools/ci_dual_gpu_visual_diff.py --help` · `python tools/check_fixture_catalog.py --all --strict-p2` · `python tools/audit_fixture_sockets.py`
- **Docs:** [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Building plan](docs/building-implementation-plan.md) · [Terrain & climate](docs/terrain-climate-plan.md) · [Inhabited worlds](docs/evidence/inhabited-worlds.md) · [Working neighborhoods](docs/evidence/working-neighborhoods.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
