<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#whats-new-in-v49">v49 Highlights</a> ·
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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town KPI overview strip: Master Critic verification, 144,000 km2 single-seed region, 1,100+ SKUs in 1 GPU draw call, under 60 ms cohort throughput (updated to 128/128 PASS in v49)" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## What's New in `v49`

`v49` converges validated frontier R&D kernels and full asset-library PBR hygiene directly into the live Rust/Bevy workspace, advancing the Unified 7-Pillar Master Critic from `124/124` (`v48`) to **`128 / 128 PASS`** (**Harmonic Balance `96.19 / 100`**, live gates `S53–S56`) and lifting the candid 8-track **Report 70 Honest Completion** score from `74.8%` to **`82.5% Net`** (`94.4%` raw − `11.9%` open gaps):

- **Live Pure-Rust 3D OBVHS Room Acoustics (`acoustics_3d`, Gate `S53`):** Zero-dependency `#![forbid(unsafe_code)]` 3D acoustic raytracer computing Sabine/Eyring RT60 (`Stone Hall`, `Timber Interior`, `Outdoor Plaza`), **`36.0 dB`** wall/door occlusion delta (`>= 20 dB`), ITD/ILD binaural early reflections, and 4-channel FDN reverb (`32` moving sources in `0.049 ms`, `ir_peak = 0.488`, `0` clipping) wired into live Bevy audio (`footfall_audio.rs`, `audio.rs`) and `48 kHz` stereo capture (`-9.0 dBFS`, `0` clip).
- **Async Dual-GPU System-2 SLM Director & `Q-004` Playable Loop (`ai::social_acting`, Tab `5/5`, Gate `S54`):** Non-blocking Radeon 8060S UMA System-2 dialogue director (`8060S_UMA_32B_Q4`) with `SightingProvenanceLedger`, **`8 / 8` adversarial prompt-injection firewall** (`800/800` hostile blocked, `200/200` benign allowed, `0` false positives), deterministic **`0.15 µs` fallback**, and **`0` System-1 stalls** across 5 latency-cliff regimes (`1,000` concurrent NPCs bit-exact). Docked Tab `5/5` HUD (`top: 118 px`, zero overlap, `[F12]` cycle) exposes multi-week housing/mortgage, 4-tier career ladder, `50+` 6-domain quests, 3–5 turn provenanced dialogue, and live `Acoustics3D` + SLM telemetry alongside `[F9]`/`[F10]`/`[F11]` conserved actions and `SLSAVE01` persistence.
- **`100%` Full-PBR Asset Library & Geometry Hygiene (`Q-009` Closed):** Upgraded **`597 / 597 (100.0%)`** GLBs to full PBR (up from `542/597`; `0` embedded images, `0` sRGB/URI/tangent/normal errors), pruned **`1,245 -> 0` orphan LODs** (reclaiming **`810,878`** dead/orphan triangles), closed **`0` non-character `>10k` outliers** (Boeing 737 interior `12,840 -> 9,420` & `11,460 -> 8,040` tris with `0.0000 mm` AABB drift; `5` hero skinned GLBs kept geometry-untouched), reducing `assets/kits/` disk size by **`-32.76 MiB`** and decoded GPU VRAM by **`-110.56 MiB`** (`372.16 -> 261.60 MiB`) with `0.00 mm` fixture socket error and `0` files `>= 10 MiB`.
- **`ResidentDNA v2.1` & MakeHuman `HM08` Footwear Polish (`resident_dna.rs`, `character_cast.rs`, Gate `S55`):** Bumped schema `2.0.0 -> 2.1.0` preserving the exact `64`-byte `#[repr(C)]` `SLSAVE01` cache-line layout while adding `SynthesisOptions`, **`0 / 10,000`** male skirt/heel invariants across base/work/evening wardrobes, and `45°` A-pose shoulder correctives. Live MakeHuman `HM08` concealed-foot vertex tucking (`is_hm08_skin_mesh_name` matching single-primitive `char_*_Body`) eliminates standing and mid-stride toe-cap poke (`0` skin pixels across all 4 actors) while holding the AEGIS `+2.00 mm` grounded sole guard, `4×` CCD (`0` tunnels), and OGC cloth projection.
- **Parallel Cold `v300` Atlas (`2.41×`), Two-Mode `[V]` Camera & Dual-GPU DXC Cache (Gate `S56`):** Parallelized cold uncached `RegionalWorld::new_v2(42)` from **`53.06 s -> 21.99 s` (`2.41×`)** with 100% bit-exact determinism (`112,107` county segments, `64` venues, frozen `G6 v215 sha16 = 3717faedb8f96c1d`). Cached Windows DXC probe in `OnceLock` (`0` per-frame `fs::read_dir` on DX12), maintaining 1:1 **RTX 4090 Vulkan ↔ Radeon 8060S DX12** parity, Two-Mode **`ISO (PZ)`** cutaway / **`ARCHVIZ (DEV)`** `[V]` toggle, `100%` `[M]` Worldview Atlas (`[G]`/`[H]` ATUS heatmap), and `stream_view p95 = 0.1321 ms` (`< 0.8 ms`).

---

## Showcase

Direct Vulkan and DX12 captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `14/14` cross-vendor `u32` PCG shaders, `597/597` full-PBR GLBs, `48 kHz` stereo `acoustics_3d` audio with `0` clipping, **`128 / 128 PASS`** Master Critic). Archived `1440×900` 4-act HD featurettes live on [**Release `showcase-2026-12-14-v46`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v46-patios-biomech-hud.gif" alt="v46-v49 embodied kinematics, 16 physical footwear PBR kits, 3 third-place 2K patios, Glacial Tarn dock, Guild Atelier, and F8 Steadicam follow-cam" width="100%" />
      <br />
      <strong><code>v46–v49</code> Kinematics, Footwear PBR &amp; <code>2K</code> Patios</strong><br />
      <code>v13</code> Bollo-2018 inertial kinematics, <code>v14</code> ZeroClip <code>4×</code> CCD + OGC cloth, <code>+2.00 mm</code> sole guard, <code>ResidentDNA v2.1</code>, <code>16</code> bone-socketed footwear kits, all-3 Oldenburg third-place <code>2K</code> stone patios, and sticky <code>F8</code> follow-cam.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v44-castle-anatomy-sanctuaries.gif" alt="v43-v44 GlacierCellar cleaver, BasaltHearth geothermal forge, Burger Frontier craft grill, Viceroy Vault brass lantern, and Peak Castle candlelit hall" width="100%" />
      <br />
      <strong><code>v43–v44</code> Sanctuaries, Candlelit Castle &amp; Gastronomy</strong><br />
      All <code>14 / 14</code> biopic &amp; castle sanctuaries with <code>2K</code> PBR sweeps, <code>10</code> bone-socketed held props (<code>GlacierCleaver</code>, <code>BrassLantern</code>, <code>LuthierViolin</code>), and live <code>F7</code> resident anatomy &amp; gameplay HUD.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v37-cinema-alpine-cast.gif" alt="v33-v37 2.39:1 CinemaScope 14 Rue de Seine Plan-Sequence, 1-draw 1,100-SKU Konbini, Glacial Tarn botanical conifers, and Alpine Pilgrim KCC climbers" width="100%" />
      <br />
      <strong><code>2.39:1</code> CinemaScope, <em>14 Rue de Seine</em> &amp; <code>1,100+</code>-SKU Konbini</strong><br />
      Haussmann × Machiya parallax block, walk-in <code>72/28</code> Konbini packing <code>1,100+</code> 3D SKUs in <code>1</code> GPU draw call, branched alpine conifers, and live KCC/AVBD mooring physics.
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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town Unified 7-Pillar Master Critic scorecard baseline (expanded to 128/128 PASS in v49)" width="100%" />
  </picture>
</p>

### `v49` Unified 7-Pillar Master Critic (`128 / 128 PASS` · Harmonic Balance `96.19 / 100`)

| Pillar | Gate Range | `v49` Mean | Highlights |
| :--- | :---: | :---: | :--- |
| **Visual Craft (`V`)** | `V1–V8` (`8/8`) | **`94.70`** | `597/597 (100%)` full-PBR GLBs, `0` orphan LODs, `0` blank frames, `0.00%` stutter, `8.6 ms` frame budget |
| **Domain & Axioms (`D`)** | `D1–D10` (`10/10`) | **`95.04`** | NERC N-1, SEMI S2, ICAO 1:50, NFPA 130/SGSA, `0 / 4,380` BFO/DOLCE/UN `A01–A08` violations |
| **Anthropology (`AEH`)** | `AEH1–AEH8` (`8/8`) | **`92.66`** | `1,200 × 365d` ATUS/ICATUS chronobiology, `65.9%` third-place sociality, `0%` apperception lock |
| **City Planner (`CP`)** | `CP1–CP9` (`9/9`) | **`95.23`** | `420` settlements, Alonso bid-rent, `100%` frontage & 400 m park access, Zipf `P1/P2 = 1.81` |
| **Physics Oracle (`P`)** | `P1–P5` (`5/5`) | **`97.00`** | OBVHS `0` overlaps, 6-DoF settling (`0.00 mm` clip), 8-pontoon boat + AVBD mooring, Gothic DSM (`FoS = 17.5`) |
| **Animation & ZeroClip (`A`)** | `A1–A32` (`32/32`) | **`97.48`** | Bollo-2018 inertialization, `+2.00 mm` sole guard, `100%` ZMP balance, `4×` CCD (`0` tunnels), OGC cloth, `SlmMicroActAdapter` (`0.03 µs`) |
| **Seamless World & Loop (`S`)** | `S1–S56` (`56/56`) | **`98.08`** | Parallel `v300` (`2.41×`, `G6 = 3717faedb8f96c1d`), `acoustics_3d` (`36 dB` occ, `0.049 ms`), `8060S` SLM `8/8` firewall (`0` stalls), `ResidentDNA v2.1`, `100%` `[M]` + `[H]` |

- **Streaming, Worldgen & Persistence Benchmarks (`v49`):** `stream_view` `p50 = 0.0286 ms` / **`p95 = 0.1321 ms`** (`< 0.8 ms` budget) · parallel cold `v300` county build **`21.99 s`** (`2.41×` vs `53.06 s`, bit-exact) · decoded asset library VRAM **`261.60 MiB`** (`-110.56 MiB`) · `acoustics_3d` `32` moving sources `0.049 ms` · `SLSAVE01` `10,000`-agent snapshot `6.80 ms` write / `3.16 ms` load (`918 KiB`) · `5`-tier crowd (`LOD0–LOD4`) in `<= 12` draw batches · `2,000 × 365d` cohort in `< 60 ms` (`304 B/resident`).

---

## Honest Completion Metrics

To prevent metric inflation, `v49` tracks an explicit **Report 70 Honest Completion Ledger** (`crates/sandbox_world/src/completion_metrics.rs`) that deducts verified open engineering gaps from raw implementation progress across 8 weighted tracks:

> **`v49` Headline:** **`94.4%` raw implemented** − **`11.9%` candid gap deduction** = **`82.5%` net completion** (**`+7.7 pp`** vs `v48` `74.8%`; **`17.5%` remaining to `100%`**).

| ID | Track | Weight | Raw | Gap Deduction | **Net** | Status | Open Gaps Tracked Candidly |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `T1` | Worldgen, Regional Atlas & `[M]` Map | `15%` | `100.0%` | `-7.0%` | **`93.0%`** | `NEAR_COMPLETE` | Remaining `~22.0 s` cold uncached `v300` build (lazy hotel/highstreet siting); outer rural village interior procedural depth |
| `T2` | Isometric (PZ) Core Gameplay & Agency | `20%` | `91.0%` | `-15.0%` | **`76.0%`** | `STRONG` | Interactive client UX breadth for multi-week mortgage/career/dialogue panels; deeper emergency/civic-crisis & regional freight arcs |
| `T3` | Characters, Biomechanics & Zero-Clip | `15%` | `94.0%` | `-14.0%` | **`80.0%`** | `STRONG` | Sculpted CC0 anatomical base mesh & weight-painted wardrobe replacement; live facial lip-sync; two-actor handoffs |
| `T4` | Visual Craft, Dual-GPU & Asset Catalog | `15%` | `95.0%` | `-11.0%` | **`84.0%`** | `STRONG` | Ongoing dual-GPU perceptual parity sweep & architectural interior prop variety (`Q-009` `597/597` full-PBR & `-110.6 MiB` VRAM closed) |
| `T5` | Spatial Audio & Acoustic Soundscape | `10%` | `94.0%` | `-12.0%` | **`82.0%`** | `STRONG` | Adaptive multi-stem interactive music playback & full live Bevy audio-mixer DSP routing across every interior venue class |
| `T6` | Streaming, Performance & `SLSAVE01` | `10%` | `94.0%` | `-11.0%` | **`83.0%`** | `STRONG` | RTX 4090 `--quality high --crowd 4000` re-profiling; parallel CPU contention headroom on `SLSAVE01` test; cold GPU PSO warmup |
| `T7` | ArchViz Dev Tooling & Automated Critics | `8%` | `98.0%` | `-6.0%` | **`92.0%`** | `NEAR_COMPLETE` | Automated dual-GPU perceptual visual-diff CI baseline & scripted interactive keyboard/mouse gameplay E2E harness |
| `T8` | Governance, R&D Hygiene & Shipping | `7%` | `89.0%` | `-19.0%` | **`70.0%`** | `ACTIVE_DEBT` | Remaining R&D sandbox archive triage, historical report index cleanup & synced public showcase release publication |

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

| Dimension | **Living Town (`v49`)** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed parallel `v300` (`Z1–Z4` + `6.14 km` horizon) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Camera & Play** | **Two-Mode `[V]`**: `ISO (PZ)` cutaway default + ArchViz Dev/Showcase | Fixed top-down / lot cam | God-view only | Top-down grid | Debug viewer |
| **Interiors & Audio** | **Cutaways + `1`-draw `1,100+`-SKU** + live 3D OBVHS room acoustics (`RT60`/`36 dB` occ) | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Transit** | **Live cutaway** bus, metro, rail, ferry & airliner (`597/597` full-PBR) | Off-map rabbitholes | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved `67M`-SKU chain** + `BFO/UN`, `v9c`, housing/career & `SLSAVE01` | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`2,000 × 365d < 60 ms`**, `ResidentDNA v2.1` (`64 B`), async `8060S` SLM `8/8` firewall, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU (verified on **NVIDIA RTX 4090 Vulkan** and **AMD Radeon 8060S DX12**).

```powershell
# Launch v49 in default ISO (PZ) tactical gameplay mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Launch directly in ArchViz Dev/Showcase mode on CivicPlaza, Glacial Tarn, or 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit glacial-lake
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --view-mode archviz --visit rue-de-seine --cinema-scope --cinema-rail 12

# Force DirectX 12 backend (auto-preferred on AMD Radeon 8060S with OnceLock DXC cache)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --dx12

# Verify formatting, zero-warning Clippy, and 128-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:**
- **Camera & Modes:** `[V]` toggle **`ISO (PZ)`** default ↔ **`ARCHVIZ (DEV/SHOWCASE)`** · `WASD` / `RMB` move · `[Q]` rotate/orbit · `[F4]` `2.39:1` CinemaScope · `[F8]` Steadicam follow-cam
- **Gameplay Loop (`EPIC-Z6-GAMEPLAY`):** `E`/`I` inspect · `LMB` ray-pick citizen · `[F7]` 5-Tab Resident/Gameplay/Acoustics HUD (`N`/`P` cycle) · `[F12]` cycle housing/career/quest/dialogue cards · `[F9]` cook & share meal / load · `[F10]` maritime supply-shock relief · `[F11]` buy/sell market trade · `[F5]` save (`SLSAVE01`)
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
