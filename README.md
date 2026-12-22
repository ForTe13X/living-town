<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#gallery">Gallery</a> ·
  <a href="#telemetry">Telemetry</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#comparison">Comparison</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#archive">Archive</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/kpi-strip-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/kpi-strip-light.svg">
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v54 key metrics: 152/152 Critic and live G1-G8 gates (96.21/100, R70 93.6% Net), 56.8 FPS RTX 4090 crowd-4000 and Dual-GPU SSIM 0.9231, 626/626 full-PBR CC0 GLBs, and 8.57 s cold v300 with 1,758 tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Snapshot:** Active development runs in private `bevy-survival-lab` and syncs here on `main` (legacy prototype on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Full `1440×900` RTX 4090 gameplay reels &amp; proof sheets live on [**Release `showcase-2026-12-22-v54`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54).

---

## Gallery

Direct Vulkan and DirectX 12 captures from the native Rust/Bevy client (**`144 / 144` Master Critic + `8 / 8` live `G1–G8` gates**, **`626 / 626` full-PBR CC0 GLBs**, `48 kHz` stereo spatial acoustics with `0` clipping).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v54-living-world.gif" alt="v54 live RTX 4090 Vulkan gameplay: rain-slicked Civic Commons Plaza ArchViz walk past Monument Stele and botanical lindens, slim-wall Bookshop cutaway shopping, and live cutaway Prairie Loop bus" width="100%" />
      <br />
      <strong><code>v54</code> Live World: Wet Plaza, Bookshop &amp; Transit</strong><br />
      Native RTX 4090 walks across rain-slicked plazas, slim-wall cutaway shops, and live Prairie Loop shuttles.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v48-gameplay-zeroclip.gif" alt="ZeroClip embodied kinematics, 35mm CharGen cast, Glacial Tarn dock and moored skiff, Guild Atelier sunlit interior, and CivicPlaza F8 Steadicam meadow walk" width="100%" />
      <br />
      <strong>ZeroClip Kinematics, CC0 <code>v3.2</code> &amp; Follow-Cam</strong><br />
      Bollo-2018 inertial motion, <code>4×</code> CCD + <code>dt</code>-invariant OGC cloth, 5-actor VOR gaze, and sticky <code>[F8]</code> camera.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v37-cinema-alpine-cast.gif" alt="2.39:1 CinemaScope 14 Rue de Seine Plan-Sequence, 1-draw 1,248-SKU town interiors, Glacial Tarn botanical conifers, and Alpine Pilgrim KCC climbers" width="100%" />
      <br />
      <strong><code>2.39:1</code> CinemaScope, <em>14 Rue de Seine</em> &amp; <code>1</code>-Draw SKUs</strong><br />
      Haussmann × Machiya streetscape, <code>404</code> walk-in <code>1,248</code>-SKU shops in 1 GPU draw call, and AVBD mooring.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v44-castle-anatomy-sanctuaries.gif" alt="GlacierCellar cleaver, BasaltHearth geothermal forge, Burger Frontier craft grill, Viceroy Vault brass lantern, and Peak Castle candlelit hall" width="100%" />
      <br />
      <strong>Candlelit Sanctuaries, Props &amp; Anatomy HUD</strong><br />
      <code>14 / 14</code> biopic &amp; castle sanctuaries, bone-socketed held props, and live <code>[F7]</code>/<code>[F12]</code> resident HUD.
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/v54-civic-plaza-rain.jpg" alt="v54 Civic Commons Plaza in rain with 5-actor social huddle, botanical linden tree, Monument Stele clock, and meadow rabbit" width="100%" />
      <br />
      <sub><em>Civic Commons Plaza · 5-Actor Huddle &amp; Stele</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/v54-downtown-skyline.jpg" alt="v54 3-part articulated downtown high-rise skyline surrounding a central courtyard park" width="100%" />
      <br />
      <sub><em>Downtown District · 3-Part Articulated Towers</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/v54-sku-shop-cutaway.jpg" alt="v54 slim 0.20/0.11 m poché cutaway shop with stanchion striped awning, stocked shelves, and lower staircase" width="100%" />
      <br />
      <sub><em>Slim Poché Cutaway · 1-Draw SKU Shop</em></sub>
    </td>
  </tr>
</table>

---

## Telemetry

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/critic-telemetry-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/critic-telemetry-light.svg">
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town v54 152-Gate Critic scorecard (144 Master + 8 live G1-G8 gates) and v37 to v54 progression" width="100%" />
  </picture>
</p>

- **Live Client Wiring &amp; Persistence (`v54`):** Live weather/puddles, `GpuIndirectFacadeMaterial`, 3-tier high-rises, `1`-draw SKU shelves, unified `SLSAVE01`/JSON saves (community, clock, county shards, dining, custody), and surgical donor-block lot-cache eviction.
- **Frame-Rate Invariance, Shaders &amp; Nav (`G1–G6`):** `< 1.5%` divergence across `30/60/144 Hz` (camera, OGC cloth, locomotion), `0` chunk/LOD hysteresis thrash, `<= 20`-tap `natural_soil.wesl`, `crowd_vat.wesl` motion vectors, zero-alloc rain/VFX, `120 ms` input buffer, and live `A*`/`FlowField` routing.
- **Spatial Audio, HUD &amp; Accessibility (`G5–G8`):** Live HRTF pinna notch + coupled-aperture reverb + cocktail ducking + Doppler under a `24`-voice cap, honest `[F1]` 120-frame profiler, WCAG AAA palette, `>= 44 px` hit targets, and `reduce_motion`.
- **Scale, Catalog &amp; Parity:** Cold `v300` in **`8.57 s`** (`144,000 km²`, `48` `-2.60 m` root cellars, `404` SKU buildings), **`626 / 626` (`100%`) full-PBR CC0 GLBs** (`0` `--strict-p2` errors), RTX 4090 `--crowd 4000` at **`56.8 FPS`**, Dual-GPU CI **`SSIM = 0.9231`**, and **`1,758`** Rust tests.

<details>
<summary><strong>Report-70 Honest Completion Ledger (<code>v54</code> · <code>93.6%</code> Net · <code>G1–G8</code> Runtime-Validated)</strong></summary>

<br />

`Raw 99.0%` − `Gap Deduction 5.5%` = **`93.6% Net`** (`runtime_validated: true` under `live_runtime_and_sim_verified`, `144/144` Master Critic `96.21/100` + `8/8` `G1–G8`)

| Track | Weight | Raw | Gap | **Net** | Open Gaps Tracked Candidly |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `T1` **Worldgen &amp; `[M]` Atlas** | `15%` | `99.5%` | `-2.5%` | **`97.0%`** | Cellar planar reflections &amp; deep underground lighting parity |
| `T2` **ISO Gameplay &amp; Agency** | `20%` | `99.0%` | `-5.5%` | **`93.5%`** | Multi-hour external human playtest &amp; market shock balancing |
| `T3` **Characters &amp; Zero-Clip** | `15%` | `99.0%` | `-5.5%` | **`93.5%`** | Full-garment cloth beyond apron/coat/cuff; GPU-skinned dining check |
| `T4` **Visual Craft &amp; Catalog** | `15%` | `99.0%` | `-5.5%` | **`93.5%`** | Legacy allowlisted utility materials, char LODs &amp; signage metadata |
| `T5` **Spatial Audio &amp; DSP** | `10%` | `99.0%` | `-5.0%` | **`94.0%`** | Individualized SOFA HRTF datasets; `> 2`-room aperture networks |
| `T6` **Streaming &amp; `SLSAVE01`** | `10%` | `99.5%` | `-4.5%` | **`95.0%`** | Field OS driver-update telemetry; `> 8h` real-time desktop soak |
| `T7` **Tooling &amp; Critics** | `8%` | `99.0%` | `-4.5%` | **`94.5%`** | Physical ultrawide/HiDPI hardware-cursor visual regression fuzzing |
| `T8` **Governance &amp; Shipping** | `7%` | `97.5%` | `-14.5%` | **`83.0%`** | Periodic R&amp;D archive hygiene &amp; legacy report prefix maintenance |

</details>

---

## Architecture

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/architecture-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/architecture-light.svg">
    <img src="docs/charts/architecture-light.svg" alt="Living Town 4-stage Rust and Bevy workspace pipeline: worldgen, sandbox_world, bevy_client, 152-Gate Critics" width="100%" />
  </picture>
</p>

---

## Comparison

| Dimension | **Living Town (`v54`)** | Life Sims | City Builders | Colony Sims |
| :--- | :--- | :--- | :--- | :--- |
| **World Scale** | **`144,000 km²`** (`8.57 s` `v300`, `404` SKU buildings, `48` cellars, 3-part towers) | Compact lots | Zoning shells | Single tile |
| **Interiors &amp; Transit** | **Slim-wall cutaways + `1`-draw `1,248`-SKU** + walkable bus/metro/rail/ferry | Small lots / rabbitholes | Shells only | Grid tiles |
| **Audio &amp; Physics** | **24-cap HRTF + coupled reverb + Doppler** · `dt`-invariant OGC cloth &amp; KCC | Canned audio | Ambient loops | Minimal |
| **Economy &amp; Runtime** | **Conserved 4-tier custody, treaties, `56.8 FPS` 4K-crowd, `152/152` gates, `$0` local** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch v54 in default ISO (PZ) mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump directly to wet-weather puddles, slim-wall SKU shop, seated dining, or root cellars
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit wet-puddles
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Verify formatting, zero-warning Clippy, G1–G8 live gates, E2E, and 144-gate critics
./tools/dev.ps1 -Action Verify
```

**Controls:** `[V]` ISO ↔ ArchViz · `WASD`/`RMB` move · `[Q]` orbit · `[F1]` 120f budget profiler · `[F4]` CinemaScope · `[F7]` 5-Tab HUD · `[F8]` follow-cam · `[F12]` Guilds/Treaties (`Alt+T`) · `[M]` Atlas · `[F5]`/`[F9]` save/load.

---

## Archive

<details>
<summary><strong><code>v54</code> &amp; <code>v53</code> Proof Sheets, Transit Cutaways &amp; Release Archive</strong></summary>

<br />

![Living Town v54 9-panel proof sheet: Civic Commons Plaza 5-actor rain huddle, 3-part downtown high-rises, slim-wall SKU shop cutaway, ArchViz wet plaza walk, cutaway Prairie Loop bus, commercial corner, winter skyline, summer puddles, and outer rural compound](docs/media/showcase-v54-sheet.jpg)

![Living Town v53 12-panel proof sheet: 4-course seated dining, F12 treaties and embargoes, -2.60 m vaulted root cellar, winter snow-drifts, and RTX 4090 Crowd-4000](docs/media/showcase-v53-sheet.jpg)

![Walkable cutaway transit interiors: bus, metro, railcar, airliner, and harbor ferry](docs/media/showcase-transit-cutaways.gif)

- **Latest (`v54`, `1440×900`, [`showcase-2026-12-22-v54`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54)):** Native RTX 4090 `w3_recordings` (`archviz_wet_plaza_long.mp4`, `walk_explore_long.mp4`, `drive_transit_long.mp4`), `v54` 9-panel proof sheet &amp; `SHA256SUMS.txt`
- **Previous:**
  [`v53`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) ·
  [`v52`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v52) ·
  [`v51`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v51) ·
  [`v46`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46) ·
  [`v37`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13-v37) ·
  [`v30`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13) ·
  [`v24`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-12) ·
  [`v7b`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-10)

</details>

<details>
<summary><strong>Crates, Audits &amp; Documentation</strong></summary>

<br />

- **Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Audits:** `python tools/validate_asset_library.py` · `python tools/art_pipeline/check_fixture_catalog.py --all --strict-p2` · `python tools/ci_dual_gpu_visual_diff.py --self-test`
- **Docs:** [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Terrain &amp; climate](docs/terrain-climate-plan.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
