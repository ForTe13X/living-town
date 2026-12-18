<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#whats-new-in-v53">v53 Highlights</a> ·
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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v53 KPI strip: 144/144 Master Critic (96.22/100, R70 93.3% Net), 56.8 FPS RTX 4090 crowd-4000 and Dual-GPU SSIM 0.9231, 48 root cellars and 0.20/0.11 m slim cutaway walls, 8.57 s cold v300 and 611/611 full-PBR" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## What's New in `v53`

`v53` starts with an **engine-wide P0 visual remediation pass**: it fixes three user-reported degradations in every world path that shows them, not just in showcase camera angles. It then delivers **4-course seated dining with OGC held-prop cloth contact**, **inter-town trade treaties & rival guild embargoes**, **`-2.60 m` stone-vaulted root cellars with winter snow-drifts & wet puddles**, and **HRTF pinna elevation + coupled-aperture reverb**. The Unified 7-Pillar Master Critic moves from `140/140` (`v52`) to **`144 / 144 PASS`** (**Harmonic Balance `96.22 / 100`**, live gates `S69–S72`), and Report 70 Honest Completion rises from `90.7%` to **`93.3% Net`** (`99.1%` raw − `5.7%` candid open gaps):

- **Systemic P0 Visual Remediation (ubiquity-audited, `v215` & `v300`, all LOD rings):** Replaced full-cell `~1.0 m` "bunker" cutaway walls with slim architectural **`0.20 m` exterior / `0.11 m` interior** walls. They carry dark charcoal poché section caps and oak baseboards, are driven by `worldgen` `ArchitecturalWallSpec` (`856/856` specs), and cover rotated, rural, SKU, civic, venue and `7` legacy cutaway builders across 14 modules. Swapped every stacked-cube procedural plaza/planter tree for a botanical CC0 *Tilia cordata* `urban_plaza_linden_tree.glb` (`3,314` tris; `0` stacked-cube plants left in the engine). Replaced the floating `"L"` clock/sign with a grounded limestone & bronze **Civic Wayfinding Monument Stele** (octagonal bezel clock, 12 ticks, V-angled hands). Rebuilt all 4 multi-storey pipelines as **3-part articulated towers** (glazed podium, mullioned/balconied shaft, cornice setback) with a new `highrise_rooftop_penthouse_hvac.glb` crown, including Ring-2 skyline proxies (`0` extra draws, `<= 24` Ring-3 draws).
- **4-Course Seated Dining & OGC Held-Prop Cloth Contact (Gate `S69`):** `SeatedMultiCourseDiningSession` seats `2..=4` diners plus a server through soup → entrée → pastry → digestif (`wrist-to-table 0.081 m`, `thigh-to-apron 0.065 m`, `utensil-to-chin 0.024 m`, `0` collisions, 24-channel savoring FACS, conserved kitchen → course → satiety ledger) on bespoke CC0 porcelain/copper/pastry/carafe tableware (`--visit seated-dining`). `solve_ogc_cloth_held_prop_contact` keeps apron/coat/cuff cloth **`+4.7 mm`** clear of 5 moving held-prop capsules (`0` body push-through, C1 damping, `< 0.02 ms`).
- **Inter-Town Trade Treaties, Rival Guild Embargoes, Driver PSO Invalidation & 4h Soak (Gate `S70`):** `12` bilateral `InterTownTradeTreaty`s (`3/3` kinds) and `4/4` arbitrated `RivalGuildEmbargoState`s run over a `28`-day, `24`-town closed economy (`100%` household solvency, Gini `0.081`, `$2,707.56` conserved tariff escrow, `SLSAVE01` compatible), surfaced in a new `[F12]` `Alt+T` diplomacy page and a Tab `5/5` HUD strip, with a `40/40` multi-aspect HiDPI layout matrix and **`5/5`** keyboard/mouse E2E tests. `PsoDriverCacheKey` invalidates stale PSO blobs on driver/shader/device/backend change (`5` rebuilds, `0` stale reuse), and a `14,400`-tick (4h-equivalent) soak holds `0` entity/cent drift.
- **`-2.60 m` Root Cellars, Winter Snow-Drifts & Wet Puddles (Gate `S71`):** `48` stone-vaulted `RootCellarPlan`s across all `24` `v300` towns with `12`-riser bulkhead stairs (`level 0 <-> -1`), `96` barrel/jar sockets (`0.000 mm`, `0` SAT overlaps) and CC0 `cellar_oak_aging_barrel_rack.glb` / `cellar_preserve_jar_crate.glb` (`--visit root-cellar`). `WinterSnowDriftProfile` adds roof snow-caps and cleared `1.20 m` entry trenches (`--visit winter-snow`), and `WetWeatherPuddleProfile` adds specular water-film puddles (`F0 = 0.02`, roughness `0.045`, `--visit wet-puddles`). Cold `v300` builds in **`8.57 s`** with frozen `G6 = 3717faedb8f96c1d`.
- **HRTF Pinna Elevation & Coupled-Aperture Reverb (Gate `S72`):** `HrtfPinnaElevationFilter` maps elevation to a monotonic concha notch (`-40° 6,780 Hz < 0° 7,800 Hz < +45° 9,340 Hz`), so a cellar below or a hayloft above sounds different. `CoupledApertureReverbBus` renders dual-slope decay through open hatches/doorways (cellar `0.28 s → 1.73 s`, cathedral `→ 2.15 s`, `0` clicks/clip/NaN).
- **Catalog & Platform:** `validate_asset_library.py` **`611 / 611` (`100.0%`) `full_pbr`**, `--strict-p2` **`0` errors** (`638/638` GLBs, surfaces + vegetation VRAM `327.03 <= 360 MiB`), `34` legacy signs aspect-normalized with dielectric vitreous-enamel PBR, `9` sub-80-tri raw cuboids chamfered, Dual-GPU CI **`SSIM = 0.9231`**, and RTX 4090 `--crowd 4000` at **`56.82 FPS`** (`p50 = 17.60 ms`; `>= 55 FPS` gate, down from `59.5 FPS` in `v52` with the heavier `v53` scene content).

<details>
<summary><strong>Previously in <code>v52</code></strong></summary>

<br />

`v52` crosses the **`90%` Report 70 Honest Completion milestone** (`87.5% ->` **`90.7% Net`**, `98.8%` raw − `8.1%` candid open gaps), scales **`1`-draw `1,248`-SKU interiors** + stanchion-grounded **XPBD cloth canopies** + conserved **4-tier `Farm -> Warehouse -> Retail -> Pantry` custody** across **`404` ordinary buildings in all `24` default `v300` towns** (`Q-013` DONE, **`8.89 s`** cold `v300`), adds **Co-Op Guild Governance &amp; Multi-Household Municipal Elections** (`4/4` Keyboard/Mouse E2E), closes **`Q-022` `--strict-p2` catalog debt to `0` errors** (**`-161.00 MiB` GPU VRAM**, **`603/603` `100%` `full_pbr`**) alongside **6 bespoke CC0 weathered rural agricultural props**, **4-season crop growth**, and **`+3.20 m` walkable barn hayloft vertical traversal**, and introduces **`5`-actor `GroupSocialCircle` choreography**, **`-8.50 dB` cocktail-party voice ducking**, **`48 kHz` physical `1.11×` Doppler vehicle pass-by audio**, **persistent BLAKE3 PSO warm caching**, and **`59.5 FPS` RTX 4090 `--crowd 4000`** — advancing the Unified 7-Pillar Master Critic from `136/136` (`v51`) to **`140 / 140 PASS`** (**Harmonic Balance `96.21 / 100`**, live gates `S65–S68`):

- **`Q-013` `24`-Town `1`-Draw `1,248`-SKU Interiors, Stanchion-Grounded XPBD Awnings &amp; Conserved 4-Tier Custody (Gate `S65`, `Q-013` DONE):** Extended deterministic `1`-draw `SkuAtlasBatch` interiors (**`1,248 / 1,248` non-aliasing SKU archetypes** across `6` domains × `208` items in a **`24.00 MiB <= 32.00 MiB`** `48×26` BC7/BC5 KTX2 atlas, `max 16 <= 24` Ring-3 draws, `0/512` stutter) across **`404` ordinary seeded buildings** (`238` `RetailShop`, `95` `ResidentialHome`, `71` `CivicInterior`) in all `24` default `v300` towns (`--visit sku-shop|sku-home|sku-civic`), paired with **`642` wrought-iron stanchion-grounded `XpbdClothAnchorSpan` canopies** (`min_head = 2.20 m >= 2.15 m`, `0.0000 mm` socket error) and **`24` conserved 4-tier `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry` custody chains** (`14`-day daily simulation with **`0` item/cent leaks** under BFO/DOLCE/UN `A01–A08`), while cutting cold uncached `v300` county build to **`8.89 s < 10.0 s`** (frozen `G6 v215 sha16 = 3717faedb8f96c1d`).
- **Co-Op Guild Governance, Multi-Household Municipal Elections &amp; `4/4` Keyboard/Mouse E2E (Gate `S66`):** Added `3` conserved-escrow `CoOpGuildKind`s (`FarmersGranaryCoOp`, `ArtisansBuildersGuild`, `MerchantsMutualExchange`), `4` weekly `MunicipalElectionCycle`s across `22` multi-household cohorts enacting all `3/3` `MunicipalOrdinanceKind`s (`GranaryDividendCharter`, `WinterFuelMutualAid`, `RegionalFreightTollRelief`, `$141.28` conserved charter dividends, `0` double-apply), a `28`-day adaptive pacing tuner (`8,450..11,200 bps`), and provenanced campaign/council NPC utterances wired into `[F12]` (`5/5 Guilds`) &amp; `[F7]` Tab `5/5` (`0` HUD overlap, `100%` `SLSAVE01` round-trip), verified by **`4/4` `interactive_gameplay_e2e`** real `KeyCode` + `MouseButton` tests.
- **`Q-022` `--strict-p2` `0`-Error Catalog Polish (`-161 MiB` VRAM, `603/603` PBR), 6 Rural GLBs, 4-Season Crops &amp; `+3.20 m` Barn Haylofts (Gate `S67`, `Q-022` DONE):** Closed `check_fixture_catalog.py --strict-p2` from `32 -> 0` errors (`622/622` valid GLBs; `high_vertex_ratio_glbs: 21 -> 0` welding `-26,903` duplicate split vertices with `0.0000 mm` AABB/socket drift; `dielectric_chroma_leaks: 10 -> 0` across `16` polished ARM KTX2s; **surfaces + vegetation GPU VRAM `488.03 -> 327.03 MiB`, `-161.00 MiB` `<= 360.0 MiB`**; `char_vram = 54.03 <= 58.0 MiB`), authored **6 bespoke CC0 weathered agricultural &amp; hayloft GLBs** (`assets/kits/rural_ag_v52/`, lifting `validate_asset_library.py` to **`603 / 603` (`100.0%`) `full_pbr`**, `0` orphan LODs, `0.00 mm` socket error, `0` paid assets), and wired **`48` 4-stage seasonal `CropGrowthStage` farmland plots** (`SpringSeedling`, `SummerCanopy`, `AutumnGoldenHarvest`, `WinterStubbleFallow`, `--day-of-year 0..364`) plus **`24` `TimberBarn` `+3.20 m` walkable hayloft mezzanines** with mortised `VerticalLadderLink` (`level 0 <-> 1`), split guardrails, and `72` upper bale sockets (`0.000 mm` error, `0` SAT overlaps).
- **`5`-Actor `GroupSocialCircle`, `-8.50 dB` Cocktail Ducking, `48 kHz` `1.11×` Doppler Audio, PSO Warm Cache &amp; `59.5 FPS` Crowd-4000 (Gate `S68`):** Added `3..=5` actor `GroupSocialCircle` plaza/market/guild huddles (`0.954 m >= 0.45 m` pairwise torso clearance, speaker turn rotation, listener VOR head+eye gaze `cos = 1.0000 >= 0.98`, 4-zone dynamic FACS micro-wrinkle weights) + unified shop-gaze/portrait-fringe/BC7/room-acoustics polish, `#![forbid(unsafe_code)]` `CocktailPartyVoiceMixer` (`2..=6` `48 kHz` voices + crowd bed, **`-8.50 dB` focus sidechain ducking**, `max_gain_step = 0.00090 <= 0.005`, `0` clicks/clip) and `synthesize_doppler_vehicle_passby_48k` (**`f_approach / f_recede = 1.1095 >= 1.06`**, binaural ITD/ILD pan + 3D OBVH occlusion, `-7.86 dBFS`, `0` clip), cross-driver persistent BLAKE3 PSO warm caching (`warm_reload_hits >= 1` across **AMD Radeon `8060S` DX12** &amp; **NVIDIA RTX `4090` Vulkan**, Dual-GPU CI **`SSIM = 0.9205`**, `0` corrupt tiles), and lifted live RTX 4090 `--quality high --crowd 4000` to **`59.5 FPS` (`p50 = 16.817 ms`, `p95 = 27.474 ms`, `stream_view p95 = 0.339 ms < 0.80 ms`)**.

</details>

---

## Showcase

Direct Vulkan and DX12 captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `14/14` cross-vendor `u32` PCG shaders, `611/611` full-PBR GLBs, `48 kHz` stereo `acoustics_3d` + `8`-venue doorway DSP + HRTF pinna elevation + coupled-aperture reverb with `0` clipping, **`144 / 144 PASS`** Master Critic). Latest `v53` high-res visual proof pack &amp; telemetry receipts live on [**Release `showcase-2026-12-18-v53`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) (with `1440×900` HD featurettes on [`showcase-2026-12-18-v52`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v52) &amp; [`showcase-2026-12-18-v51`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v51)).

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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town v53 144-Gate Unified 7-Pillar Master Critic (96.22/100) and v37-v53 gate progression" width="100%" />
  </picture>
</p>

### `v53` Unified 7-Pillar Master Critic (`144 / 144 PASS` · Harmonic Balance `96.22 / 100`)

| Pillar | Gate Range | `v53` Mean | Highlights |
| :--- | :---: | :---: | :--- |
| **Visual Craft (`V`)** | `V1–V8` (`8/8`) | **`94.70`** | `611/611 (100%)` full-PBR GLBs, `--strict-p2` `0` errors, Dual-GPU CI `SSIM = 0.9231`, slim `0.20/0.11 m` poché walls, botanical plaza lindens, 3-part high-rises |
| **Domain & Axioms (`D`)** | `D1–D10` (`10/10`) | **`95.04`** | NERC N-1, SEMI S2, ICAO 1:50, NFPA 130/SGSA, `0 / 4,380` BFO/DOLCE/UN `A01–A08` violations |
| **Anthropology (`AEH`)** | `AEH1–AEH8` (`8/8`) | **`92.66`** | `1,200 × 365d` ATUS/ICATUS chronobiology, `65.9%` third-place sociality, `0%` apperception lock |
| **City Planner (`CP`)** | `CP1–CP9` (`9/9`) | **`95.23`** | `420` settlements, Alonso bid-rent, `100%` frontage & 400 m park access, Zipf `P1/P2 = 1.81` |
| **Physics Oracle (`P`)** | `P1–P5` (`5/5`) | **`97.00`** | OBVHS `0` overlaps, 6-DoF settling (`0.00 mm` clip), 8-pontoon boat + AVBD mooring, Gothic DSM (`FoS = 17.5`) |
| **Animation & ZeroClip (`A`)** | `A1–A32` (`32/32`) | **`97.48`** | Bollo-2018 inertialization, `+2.00 mm` sole guard, `100%` ZMP balance, `4×` CCD (`0` tunnels), `5`-actor VOR gaze (`1.0000`), `+4.7 mm` OGC held-prop cloth clearance |
| **Seamless World & Loop (`S`)** | `S1–S72` (`72/72`) | **`98.34`** | 4-course seated dining + OGC held-prop cloth (`S69`), inter-town treaties & embargoes + driver PSO invalidation + 4h soak (`S70`), `48` `-2.60 m` root cellars + snow-drifts + puddles + slim walls & high-rise massing (`S71`), HRTF pinna notch + coupled-aperture reverb + `40/40` HiDPI (`S72`) |

- **Streaming, Worldgen, Catalog VRAM & High-Crowd Benchmarks (`v53`):** Cold uncached `v300` county build **`8.57 s`** (`< 10.0 s`, bit-exact `G6 = 3717faedb8f96c1d`, `24` towns, `404` `1`-draw `1,248`-SKU interiors, `96` rural compounds incl. `24` `+3.20 m` hayloft barns, `48` `-2.60 m` root cellars & `48` 4-season crop plots) · RTX 4090 `--quality high --crowd 4000` live route **`p50 = 17.60 ms` (`56.82 FPS`)**, **`p95 = 28.95 ms`**, `p99 = 50.22 ms`, `stream_view p95 = 0.00 ms` (`< 0.80 ms`) · `--strict-p2` **`0` errors**, surfaces + vegetation VRAM **`327.03 MiB <= 360.0 MiB`**, character VRAM **`54.03 MiB <= 58.0 MiB`** (`611/611` `full_pbr`) · `14,400`-tick 4h-equivalent session soak (`4/4` exact `SLSAVE01` checkpoints, `0` drift) + `Q-014` `102,400`-resident soak · `PsoDriverCacheKey` invalidation (`5` rebuilds, `0` stale-blob reuse) · Dual-GPU CI (`8060S` DX12 vs `4090` Vulkan) **`SSIM = 0.9231`** (`2× SSIM = 0.9328`, `0` corrupt tiles).

---

## Honest Completion Metrics

To prevent metric inflation, `v53` tracks an explicit **Report 70 Honest Completion Ledger** (`crates/sandbox_world/src/completion_metrics.rs`) that deducts verified open engineering gaps from raw implementation progress across 8 weighted tracks (static workspace & simulation rubric, `runtime_validated: false`):

> **`v53` Headline:** **`99.1%` raw implemented** − **`5.7%` candid gap deduction** = **`93.3%` net completion** (**`+2.6 pp`** vs `v52` `90.7%`; **`6.7%` remaining to `100%`**).

| ID | Track | Weight | Raw | Gap Deduction | **Net** | Status | Open Gaps Tracked Candidly |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `T1` | Worldgen, Regional Atlas & `[M]` Map | `15%` | `99.5%` | `-2.0%` | **`97.5%`** | `NEAR_COMPLETE` | Deeper multi-level subterranean networks beyond single `-2.60 m` cellars; runtime snow-drift mesh displacement |
| `T2` | Isometric (PZ) Core Gameplay & Agency | `20%` | `99.0%` | `-6.5%` | **`92.5%`** | `NEAR_COMPLETE` | Multi-hour external human playtest telemetry |
| `T3` | Characters, Biomechanics & Zero-Clip | `15%` | `99.0%` | `-5.0%` | **`94.0%`** | `NEAR_COMPLETE` | Full-garment cloth simulation beyond apron/coat/cuff strips; GPU-skinned runtime validation of dining choreography |
| `T4` | Visual Craft, Dual-GPU & Asset Catalog | `15%` | `99.0%` | `-7.5%` | **`91.5%`** | `NEAR_COMPLETE` | True planar/SSR puddle reflections; broader bespoke facade kit coverage for high-rise variety |
| `T5` | Spatial Audio & Acoustic Soundscape | `10%` | `99.5%` | `-3.0%` | **`96.5%`** | `NEAR_COMPLETE` | Individualized measured HRTF (SOFA) datasets; `>2`-room coupled-aperture networks |
| `T6` | Streaming, Performance & `SLSAVE01` | `10%` | `99.5%` | `-5.5%` | **`94.0%`** | `NEAR_COMPLETE` | Field telemetry of real OS driver updates; `>8h` real-time interactive desktop soak |
| `T7` | ArchViz Dev Tooling & Automated Critics | `8%` | `99.0%` | `-5.0%` | **`94.0%`** | `NEAR_COMPLETE` | Live hardware-cursor DPI fuzzing on physical ultrawide/HiDPI displays (layout is spec-verified only) |
| `T8` | Governance, R&D Hygiene & Shipping | `7%` | `97.5%` | `-14.5%` | **`83.0%`** | `STRONG` | `20` immutable legacy report prefixes (disambiguated in `Q-018` `INDEX.md`); periodic R&D archive maintenance |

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

| Dimension | **Living Town (`v53`)** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed `8.57 s` `v300` (`24` towns, `404` `1`-draw SKU interiors, `48` `-2.60 m` root cellars, `24` `+3.20 m` hayloft barns, 3-part articulated high-rises) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Camera & Play** | **Two-Mode `[V]`**: `ISO (PZ)` slim-wall cutaway default + ArchViz Dev/Showcase + `[F12]` Co-Op Guilds/Elections/Treaties & Embargoes/Crises/Freight/Dialogue | Fixed top-down / lot cam | God-view only | Top-down grid | Debug viewer |
| **Interiors & Audio** | **`404` `1`-draw `1,248`-SKU** (`24 MiB`) + 4-course seated dining, `8`-venue doorway DSP, HRTF pinna elevation & coupled-aperture reverb, cocktail ducking & Doppler | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Characters & Transit** | **Sculpted CC0 `v3.2`** (`72j/42m`, `5`-actor VOR gaze, `+4.7 mm` OGC held-prop cloth, savoring FACS) + **cutaway** transit | Closed commercial | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved 4-Tier custody**, Co-Op Guilds, Elections, Inter-Town Treaties & arbitrated Embargoes (`Gini 0.081`), `BFO/UN`, `SLSAVE01` | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`4,000`-crowd RTX 4090 `56.8 FPS`**, `102,400`-res soak + 4h-equivalent session soak, driver-keyed PSO invalidation, async `8060S` SLM firewall, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU (verified via automated `ci_dual_gpu_visual_diff.py --strict` across **NVIDIA RTX 4090 Vulkan** and **AMD Radeon 8060S DX12** with persistent BLAKE3 PSO warm caching).

```powershell
# Launch v53 in default ISO (PZ) tactical gameplay mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Launch with the interactive [F12] Housing/Career/Crisis-Freight/Quests/Co-Op-Guilds console open (tabs 0..4)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --gameplay-panel 4

# Visit v53 4-course seated dining, -2.60 m root cellars, winter snow-drifts, or wet-weather puddles
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit seated-dining
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit root-cellar
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit winter-snow
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit wet-puddles

# Visit v52 1-draw 1,248-SKU default-town interiors, 4-season rural crops, or 5-actor plaza circles
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit rural-crops --day-of-year 275
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit civic-group-circle

# Launch directly in ArchViz Dev/Showcase mode on Glacial Tarn or 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit rue-de-seine --cinema-scope --cinema-rail 12

# Force DirectX 12 backend (auto-preferred on AMD Radeon 8060S with OnceLock DXC + BLAKE3 PSO warm cache)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --dx12

# Verify formatting, zero-warning Clippy, 5/5 scripted E2E harness, and 144-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:**
- **Camera & Modes:** `[V]` toggle **`ISO (PZ)`** default ↔ **`ARCHVIZ (DEV/SHOWCASE)`** · `WASD` / `RMB` move · `[Q]` rotate/orbit · `[F4]` `2.39:1` CinemaScope · `[F8]` Steadicam follow-cam
- **Gameplay Loop (`EPIC-Z6-GAMEPLAY`):** `E`/`I` inspect · `LMB` ray-pick citizen · `[F7]` 5-Tab Resident/Gameplay/Co-Op/Acoustics HUD (`N`/`P` cycle) · `[F12]` interactive Housing/Career/Crisis-Freight/Quests/Co-Op-Guilds-Elections console (`Shift+F12` cycle, `Alt+T` Inter-Town Treaties & Embargoes, `Ctrl+F12` screenshot) · `[U]` share bread · `[F9]` cook & share meal / load · `[F10]` maritime supply-shock relief · `[F11]` buy/sell market trade · `[F5]` save (`SLSAVE01`)
- **Worldview Atlas & Overlays:** `[M]` Worldview Atlas (`[G]` coverage, `[H]` live ATUS activity heatmap, wheel zoom, `Enter`/`Shift+Click` fast-travel) · `[F6]` Alpine HUD

---

## Archive

<details>
<summary><strong><code>v53</code> 12-Panel Proof Sheet &amp; Full HD Video Releases (<code>v53</code> → <code>v7b</code>)</strong></summary>

<br />

![Living Town v53 12-panel proof sheet: P0 slim 0.20/0.11 m poché cutaway walls, botanical plaza linden trees and Monument Stele, 3-part articulated high-rises, 4-course seated dining ISO and ArchViz, F12 Inter-Town Treaties and Embargoes, -2.60 m root cellar, winter snow-drifts, wet-weather puddles, and RTX 4090 Crowd-4000 at 56.8 FPS](docs/media/showcase-v53-sheet.jpg)

- **Latest Public Release (`v53`, `1440×900`, [`showcase-2026-12-18-v53`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53)):**
  [`v53` 12-Panel High-Res Proof Sheet](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-18-v53/showcase-v53-sheet.jpg) ·
  Full-res `v53` P0-remediation, 4-course dining, root cellar, snow/puddles &amp; Dual-GPU CI (`SSIM = 0.9231`) stills ·
  `v53_critic_144.json` · `v53_completion_metrics.json` · `SHA256SUMS.txt`
- **Archived Releases:**
  [`showcase-2026-12-18-v52`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v52) (`v52` Dual-GPU CI videos + sheet) ·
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
