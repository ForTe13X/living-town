<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#whats-new-in-v50">v50 Highlights</a> ·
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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town KPI overview strip: Master Critic verification, 144,000 km2 single-seed region, 1,100+ SKUs in 1 GPU draw call, under 60 ms cohort throughput (updated to 132/132 PASS in v50)" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## What's New in `v50`

`v50` unifies production safety & tactile shop-encounter gameplay, graduates our **Blender-sculpted anatomical CC0 `v3.1`** character kit with live 24-channel ARKit FACS lip-sync and two-actor handoffs, wires **`Q-010`** rotated interiors & spline road ribbons into `< 10 s` cold `v300` towns, and ships a dedicated **`[F12]` interactive `Q-004` panel** with `8`-venue adaptive music DSP — advancing the Unified 7-Pillar Master Critic from `128/128` (`v49`) to **`132 / 132 PASS`** (**Harmonic Balance `96.20 / 100`**, live gates `S57–S60`) and lifting **Report 70 Honest Completion** from `82.5%` to **`85.3% Net`** (`95.6%` raw − `10.4%` candid open gaps):

- **Unified `v48-safety` + `shop-encounter` Gameplay & Custody Hardening (Gate `S57`):** Reconciled `94` crate/tool files bringing binary save quarantine & header/checksum tamper isolation (`save_slot.rs`, `64 MiB` max save, `save_guard`), `0.00 mm` fixed shelf layouts (`shelf_layout.rs`), eye-pivot gaze correction (`character_gaze.rs`), strict non-forging single-owner hotkeys (`session_keys.rs`), conservation-exact `town_actions.rs`, and full tactile `shop_encounter` / `bag` / `pickup` / `menu` / `portrait` / `coat` interaction (`499/499` `bevy_client` lib tests, `0` schedule ambiguities).
- **Sculpted Anatomical CC0 `v3.1` Cast, Live 24-ch ARKit FACS Lip-Sync & Two-Actor Handoffs (Gate `S59`):** Graduated our Blender-sculpted CC0 `v3.1` `72`-joint / `42`-morph anatomical base (`cc0_human_v3_sculpt_lod0/1.glb`, `45°` A-pose) and `100`-mesh modular wardrobe (`modular_wardrobe_v3_sculpt.glb`, `9.73 MiB < 10 MiB`, `54.56 MiB <= 58 MiB` char VRAM, `0/10,000` male skirt/heel invariants, `100%` CC0/procedural with zero paid external assets), wired live 24-channel ARKit FACS viseme lip-sync (`1.00 µs`) and 5-phase zero-clip two-actor prop handoffs (`0.041 m` wrist / `0.400 m` torso clearance, conservation-exact custody), and preserved `0`-skin-pixel MakeHuman `HM08` closed-boot tucking via `portrait::boot::covered_skin`.
- **`Q-010` P6.5 Rotated Interiors, P6.6 Spline Road Ribbons & `< 10 s` Cold `v300` Atlas (Gate `S58`):** Wired non-axis-aligned interiors (`356` interiors across `24` default `v300` towns including `72` Oak & Brass Tavern front patios, `0.000 mm` socket error, `0` SAT overlaps, `can_round_corner`) and `120` Catmull-Rom spline road ribbons (`0.000 mm` fillet gap, `10/24` Ring-3 `6.14 km` draw budget), while accelerating cold uncached `v300` county generation from `21.99 s` down to **`9.11 s`** (`5.82×` vs `53.06 s`, 100% bit-exact, frozen `G6 v215 sha16 = 3717faedb8f96c1d`).
- **Interactive `[F12]` `Q-004` Panel, `8`-Venue Live Acoustics & `5`-Stem Adaptive Music DSP (Gate `S60`):** Dedicated `[F12]` (`--gameplay-panel 0..3`, zero HUD overlap) panel exposing interactive Housing/Mortgage, 4-Tier Career, `54`-Quest 6-Domain Board, and 3–5 Turn provenanced NPC dialogue (`8060S` SLM director + `8/8` firewall, `0` stalls), alongside all `8` `VenueAcousticClass` OBVH mixer presets (`RT60 0.42..2.45 s`), `48 kHz` `5`-stem `AdaptiveMusicStemMix` (`0` clipping), and 1:1 **AMD Radeon 8060S DX12 ↔ NVIDIA RTX 4090 Vulkan** audio/visual parity (`-9.0 dBFS`, `0` clip on both).
- **Live RTX 4090 `--quality high --crowd 4000` Profile & `100%` Full-PBR Hygiene:** Verified live `4,000`-citizen high-quality Vulkan route profiling on RTX 4090 (**`p50 = 23.227 ms` / `43.1 FPS`**, `p95 = 44.941 ms`, `p99 = 59.030 ms`, **`stream_view p95 = 0.326 ms < 0.8 ms`**, VRAM peak `6,769.0 MiB` / `+2,230.5 MiB` process delta), holding `597/597 (100.0%)` full-PBR GLBs, `0` orphan LODs, `0` files `>= 10 MiB`, and `0` Clippy warnings (`-D warnings`).

---

## Showcase

Direct Vulkan and DX12 captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `14/14` cross-vendor `u32` PCG shaders, `597/597` full-PBR GLBs, `48 kHz` stereo `acoustics_3d` + `5`-stem adaptive music with `0` clipping, **`132 / 132 PASS`** Master Critic). Archived `1440×900` 4-act HD featurettes live on [**Release `showcase-2026-12-14-v46`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v46-patios-biomech-hud.gif" alt="v46-v50 embodied kinematics, 16 physical footwear PBR kits, sculpted CC0 v3.1 cast, 3 third-place 2K patios, Glacial Tarn dock, Guild Atelier, and F8 Steadicam follow-cam" width="100%" />
      <br />
      <strong><code>v46–v50</code> Kinematics, Sculpted CC0 <code>v3.1</code> &amp; <code>2K</code> Patios</strong><br />
      <code>v13</code> Bollo-2018 inertial kinematics, <code>v14</code> ZeroClip <code>4×</code> CCD + OGC cloth, <code>+2.00 mm</code> sole guard, Sculpted CC0 <code>v3.1</code> + 24-ch FACS lip-sync &amp; handoffs, <code>ResidentDNA v2.1</code>, <code>16</code> bone-socketed footwear kits, all-3 third-place <code>2K</code> stone patios, and sticky <code>F8</code> follow-cam.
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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town Unified 7-Pillar Master Critic scorecard baseline (expanded to 132/132 PASS in v50)" width="100%" />
  </picture>
</p>

### `v50` Unified 7-Pillar Master Critic (`132 / 132 PASS` · Harmonic Balance `96.20 / 100`)

| Pillar | Gate Range | `v50` Mean | Highlights |
| :--- | :---: | :---: | :--- |
| **Visual Craft (`V`)** | `V1–V8` (`8/8`) | **`94.70`** | `597/597 (100%)` full-PBR GLBs, `0` orphan LODs, `0` blank frames, `0.00%` stutter, `8.6 ms` frame budget |
| **Domain & Axioms (`D`)** | `D1–D10` (`10/10`) | **`95.04`** | NERC N-1, SEMI S2, ICAO 1:50, NFPA 130/SGSA, `0 / 4,380` BFO/DOLCE/UN `A01–A08` violations |
| **Anthropology (`AEH`)** | `AEH1–AEH8` (`8/8`) | **`92.66`** | `1,200 × 365d` ATUS/ICATUS chronobiology, `65.9%` third-place sociality, `0%` apperception lock |
| **City Planner (`CP`)** | `CP1–CP9` (`9/9`) | **`95.23`** | `420` settlements, Alonso bid-rent, `100%` frontage & 400 m park access, Zipf `P1/P2 = 1.81` |
| **Physics Oracle (`P`)** | `P1–P5` (`5/5`) | **`97.00`** | OBVHS `0` overlaps, 6-DoF settling (`0.00 mm` clip), 8-pontoon boat + AVBD mooring, Gothic DSM (`FoS = 17.5`) |
| **Animation & ZeroClip (`A`)** | `A1–A32` (`32/32`) | **`97.48`** | Bollo-2018 inertialization, `+2.00 mm` sole guard, `100%` ZMP balance, `4×` CCD (`0` tunnels), OGC cloth, `SlmMicroActAdapter` (`0.03 µs`) |
| **Seamless World & Loop (`S`)** | `S1–S60` (`60/60`) | **`98.14`** | `v48-safety`+`shop-encounter` (`S57`), `Q-010` P6.5/P6.6 + `9.11 s` `v300` (`G6 = 3717faedb8f96c1d`, `S58`), CC0 `v3.1` + FACS/handoffs (`S59`), `8`-venue music DSP + `[F12]` `Q-004` (`S60`), `acoustics_3d` + `8060S` SLM |

- **Streaming, Worldgen & High-Crowd Benchmarks (`v50`):** Cold uncached `v300` county build **`9.11 s`** (`5.82×` vs `53.06 s`, bit-exact) · RTX 4090 `--quality high --crowd 4000` live route **`p50 = 23.227 ms` (`43.1 FPS`)**, `p95 = 44.941 ms`, `p99 = 59.030 ms`, **`stream_view p95 = 0.326 ms`** (`< 0.8 ms`), VRAM peak **`6,769.0 MiB`** (`+2,230.5 MiB` delta) · Sculpted CC0 `v3.1` character VRAM **`54.56 MiB <= 58.0 MiB`** · `acoustics_3d` `32` moving sources `0.050 ms` + `8` venue presets & `5`-stem adaptive music (`-9.0 dBFS`, `0` clip on 8060S DX12 & 4090 Vulkan) · `SLSAVE01` `10,000`-agent snapshot `6.80 ms` write / `3.16 ms` load (`918 KiB`, tamper-quarantined) · `2,000 × 365d` cohort `< 60 ms` (`304 B/resident`).

---

## Honest Completion Metrics

To prevent metric inflation, `v50` tracks an explicit **Report 70 Honest Completion Ledger** (`crates/sandbox_world/src/completion_metrics.rs`) that deducts verified open engineering gaps from raw implementation progress across 8 weighted tracks:

> **`v50` Headline:** **`95.6%` raw implemented** − **`10.4%` candid gap deduction** = **`85.3%` net completion** (**`+2.8 pp`** vs `v49` `82.5%`; **`14.7%` remaining to `100%`**).

| ID | Track | Weight | Raw | Gap Deduction | **Net** | Status | Open Gaps Tracked Candidly |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `T1` | Worldgen, Regional Atlas & `[M]` Map | `15%` | `99.0%` | `-6.0%` | **`93.0%`** | `NEAR_COMPLETE` | Outer rural village interior procedural depth partial; full curved spline-mesh & rotated-interior client streaming breadth across all `24` default towns |
| `T2` | Isometric (PZ) Core Gameplay & Agency | `20%` | `94.0%` | `-13.0%` | **`81.0%`** | `STRONG` | Deeper emergency/civic-crisis & regional freight gameplay arcs; full multi-week live playtest breadth across all `30` quest templates & merchant chains |
| `T3` | Characters, Biomechanics & Zero-Clip | `15%` | `96.0%` | `-10.0%` | **`86.0%`** | `STRONG` | Live facial micro-wrinkle normal maps; multi-actor group choreography (`>2` actors); continuous OGC cloth-to-held-prop collision response |
| `T4` | Visual Craft, Dual-GPU & Asset Catalog | `15%` | `95.0%` | `-11.0%` | **`84.0%`** | `STRONG` | Residual AMD `8060S` DX12 glTF prop texture darkening verification on live captures; dual-GPU perceptual parity sweep; architectural interior prop variety |
| `T5` | Spatial Audio & Acoustic Soundscape | `10%` | `96.0%` | `-9.0%` | **`87.0%`** | `STRONG` | Live continuous Bevy audio-mixer DSP bus streaming across all interior transitions & spatialized procedural dialogue voice playback |
| `T6` | Streaming, Performance & `SLSAVE01` | `10%` | `96.0%` | `-10.0%` | **`86.0%`** | `STRONG` | Cold GPU PSO warmup latency; long-haul multi-hour save-file soak testing (`100k+` shard soak; RTX 4090 `--crowd 4000` live baseline verified in `v50`) |
| `T7` | ArchViz Dev Tooling & Automated Critics | `8%` | `98.0%` | `-6.0%` | **`92.0%`** | `NEAR_COMPLETE` | Automated dual-GPU perceptual visual-diff CI baseline & scripted interactive keyboard/mouse gameplay E2E harness |
| `T8` | Governance, R&D Hygiene & Shipping | `7%` | `90.0%` | `-19.0%` | **`71.0%`** | `ACTIVE_DEBT` | `20` immutable legacy report prefixes (`Q-018` index); periodic R&D archive maintenance; synced `v50` public release push (`v49` published) |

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

| Dimension | **Living Town (`v50`)** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed `9.11 s` `v300` (`Z1–Z4` + `Q-010` rotated blocks & spline roads) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Camera & Play** | **Two-Mode `[V]`**: `ISO (PZ)` cutaway default + ArchViz Dev/Showcase + `[F12]` `Q-004` panel | Fixed top-down / lot cam | God-view only | Top-down grid | Debug viewer |
| **Interiors & Audio** | **Cutaways + `1`-draw `1,100+`-SKU** (`0 mm` shelves) + `8`-venue 3D OBVHS acoustics & `5`-stem music | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Characters & Transit** | **Sculpted CC0 `v3.1`** (`72j/42m`, FACS lip-sync, handoffs) + **live cutaway** bus/metro/rail/ferry/airliner | Closed commercial | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved `67M`-SKU chain** + `BFO/UN`, `v9c`, tactile `shop_encounter`, housing/career & hardened `SLSAVE01` | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`4,000`-crowd RTX 4090 `43.1 FPS`**, `ResidentDNA v2.1` (`64 B`), async `8060S` SLM `8/8` firewall, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU (verified on **NVIDIA RTX 4090 Vulkan** and **AMD Radeon 8060S DX12**).

```powershell
# Launch v50 in default ISO (PZ) tactical gameplay mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Launch with the interactive [F12] Q-004 Housing/Career/Quests/Dialogue panel open (tabs 0..3)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --gameplay-panel 0

# Launch directly in ArchViz Dev/Showcase mode on CivicPlaza, Glacial Tarn, or 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit glacial-lake
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit rue-de-seine --cinema-scope --cinema-rail 12

# Force DirectX 12 backend (auto-preferred on AMD Radeon 8060S with OnceLock DXC cache)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --dx12

# Verify formatting, zero-warning Clippy, and 132-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:**
- **Camera & Modes:** `[V]` toggle **`ISO (PZ)`** default ↔ **`ARCHVIZ (DEV/SHOWCASE)`** · `WASD` / `RMB` move · `[Q]` rotate/orbit · `[F4]` `2.39:1` CinemaScope · `[F8]` Steadicam follow-cam
- **Gameplay Loop (`EPIC-Z6-GAMEPLAY`):** `E`/`I` inspect · `LMB` ray-pick citizen · `[F7]` 5-Tab Resident/Gameplay/Acoustics HUD (`N`/`P` cycle) · `[F12]` interactive `Q-004` Housing/Career/Quests/Dialogue panel (`Shift+F12` cycle, `Ctrl+F12` screenshot) · `[U]` share bread · `[F9]` cook & share meal / load · `[F10]` maritime supply-shock relief · `[F11]` buy/sell market trade · `[F5]` save (`SLSAVE01`)
- **Worldview Atlas & Overlays:** `[M]` Worldview Atlas (`[G]` coverage, `[H]` live ATUS activity heatmap, wheel zoom, `Enter`/`Shift+Click` fast-travel) · `[F6]` Alpine HUD

---

## Archive

<details>
<summary><strong><code>v46</code> 12-Panel Contact Sheet &amp; Full HD Video Releases (<code>v46</code> → <code>v7b</code>)</strong></summary>

<br />

![Living Town v46 12-panel 2.39:1 CinemaScope overview: CharacterCast v13 kinematics, Glacial Tarn botanical conifers, Guild Atelier, CivicPlaza 2K flagstones and F8 Steadicam meadow, GlacierCellar, BasaltHearth, Burger Frontier, and Peak Castle banquet hall](docs/media/showcase-v46-sheet.jpg)

- **Latest Public Video Release (`v43–v46`, `1440×900 @ 30 fps`, [`showcase-2026-12-14-v46`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46)):**
  [`v46` Kinematics, Footwear & `2K` Patios `86s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-14-v46/living-town-v46-v13-footwear-patios-4act.mp4) ·
  [`v44` Resident Anatomy & Final Sanctuaries `86s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-14-v46/living-town-v44-anatomy-exteriors-sanctuaries-4act.mp4) ·
  [`v43` Editorial HUD, Vault & Candlelit Castle `86s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-14-v46/living-town-v43-editorial-hud-vault-castle-4act.mp4)
- **Archived Releases:**
  [`showcase-2026-12-13-v37`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13-v37) (`v33–v37`) ·
  [`showcase-2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13) (`v28–v30`) ·
  [`showcase-2026-12-12`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-12) (`v22–v24`) ·
  [`showcase-2026-12-10`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-10) (`v7b` `10m 30s` & 24h continuous day)

</details>

<details>
<summary><strong>Workspace Crates, Audits &amp; Documentation Index</strong></summary>

<br />

- **Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Multi-GPU & Audits:** `./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release -Adapter 'NVIDIA GeForce RTX 4090'` · `python tools/audit_extension_packs.py` · `python tools/audit_fixture_sockets.py`
- **Docs:** [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Building plan](docs/building-implementation-plan.md) · [Terrain & climate](docs/terrain-climate-plan.md) · [Inhabited worlds](docs/evidence/inhabited-worlds.md) · [Working neighborhoods](docs/evidence/working-neighborhoods.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
