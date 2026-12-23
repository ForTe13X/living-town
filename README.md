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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v54 Wave-3 key metrics: 152/152 Critic and live G1-G8 gates (96.21/100, R70 93.6% Net), 56.8 FPS RTX 4090 crowd-4000 with driving and rail cutaways, 622/622 full-PBR CC0 GLBs under 8 CI gates, and 8.57 s cold v300 with 1,795 tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town v54 Wave-3 live RTX 4090 highlight reel: rain-slicked Civic Commons Plaza ArchViz walk and crowd, tangent-aligned cutaway Surface Railcar departing crowded station, slim-wall Bookshop cutaway shopping, and Prairie Loop cutaway bus shuttle" width="880" />
</p>

> **Snapshot:** Active development runs in private `bevy-survival-lab` and syncs here on `main` (legacy prototype on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Uncut `1440×900` RTX 4090 Wave-3 gameplay reels &amp; proof sheet live on [**Release `showcase-2026-12-22-v54-w3`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3).

---

## Gallery

Live `v54` Wave-3 Vulkan captures from the native Rust/Bevy client (**`144 / 144` Master Critic + `8 / 8` live `G1–G8` gates**, **`622 / 622` full-PBR CC0 GLBs** under 8 asset CI gates, `48 kHz` stereo spatial acoustics). Retired legacy `v37–v53` media remain archived on GitHub Releases.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v54-wet-plaza.gif" alt="v54 Wave-3 rain-slicked Civic Commons Plaza ArchViz walk past botanical lindens, Monument Stele clock, 3-part brick buildings, and strolling citizens" width="100%" />
      <br />
      <strong>Civic Commons Plaza · ArchViz Rain Walk &amp; Crowd</strong><br />
      Botanical lindens, limestone Monument Stele clock, 3-part towers, wet paving, and live crowd steering.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v54-surface-rail.gif" alt="v54 Wave-3 tangent-aligned Surface Railcar cutaway with seated passengers, café tables, and conductor departing a crowded station platform" width="100%" />
      <br />
      <strong>Surface Railcar · Live Walkable Train Cutaway</strong><br />
      Tangent-aligned railcar with trapezoidal cruise, CC0 operator, café tables, and live station crowd.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v54-bookshop-cutaway.gif" alt="v54 slim 0.20/0.11 m poché Bookshop interior cutaway with live shelf shopping, bag UI, clerk, and active sidewalk crowd" width="100%" />
      <br />
      <strong>Slim-Wall Bookshop Cutaway &amp; Shelf Shopping</strong><br />
      <code>0.20/0.11 m</code> poché walls, conserved <code>1</code>-draw SKU shelves, bag pickup, and active street life.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v54-bus-shuttle.gif" alt="v54 Prairie Loop shuttle bus cutaway gliding smoothly down regional streets past bus shelters and foliage" width="100%" />
      <br />
      <strong>Prairie Loop Shuttle · Live Cutaway Bus Transit</strong><br />
      Zero-rabbithole bus commute with live chunk streaming, moving Doppler passbys, and curb alighting.
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/v54-surface-rail.jpg" alt="v54 Wave-3 tangent-aligned Surface Railcar cutaway crossing winter tracks with seated riders and café tables" width="100%" />
      <br />
      <sub><em>Surface Railcar · Walkable Cutaway</em></sub>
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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town v54 Wave-3 152-Gate Critic scorecard (144 Master + 8 live G1-G8 gates) and v37 to v54 progression" width="100%" />
  </picture>
</p>

- **Interactive Driving &amp; Cutaway Conveyance (`Wave 3`):** Player driving custody (`Car`, `Rv`, `Bicycle`) with terrain-grounded curbs, live moving-chunk cutaway trips (`--visit bus-cutaway|car-cutaway|train-cutaway`), tangent-aligned `SurfaceRail` &amp; `Ferry` boarding, and live moving-vehicle Doppler.
- **Asset Pipeline Hardening (`8` Permanent CI Gates):** All **`622 / 622`** (`100%`) CC0 GLBs remediated (box UV0, idempotent `1×` AO, crease-angle welding, dielectric glass/mirror/optic PBR, `0` flipped normals/tangents, `0` orphan KTX2s — reclaimed `26.9 MiB` VRAM).
- **Executable Truth Gates (`G1–G8`, `8 / 8 PASS`):** `< 1.5%` `dt`-invariance across `30/60/144 Hz` (camera, OGC cloth, locomotion), `0` chunk/LOD hysteresis thrash, `<= 20`-tap `natural_soil.wesl`, zero-alloc rain/VFX, `24`-cap live HRTF/reverb/cocktail/Doppler, honest `[F1]` 120f profiler, and WCAG AAA / `>= 44 px` UI.
- **Scale, Persistence &amp; Parity:** Cold `v300` in **`8.57 s`** (`144,000 km²`, `48` `-2.60 m` root cellars, `404` `1`-draw SKU buildings), unified `SLSAVE01`/JSON saves, RTX 4090 `--crowd 4000` at **`56.8 FPS`**, Dual-GPU CI **`SSIM = 0.9231`**, and **`1,795`** Rust tests.

<details>
<summary><strong>Report-70 Honest Completion Ledger (<code>93.6%</code> Net · <code>G1–G8</code> Runtime-Validated)</strong></summary>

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
| **Interiors &amp; Transit** | **Slim-wall cutaways + `1`-draw `1,248`-SKU** + drivable cars &amp; walkable rail/bus/ferry | Small lots / rabbitholes | Shells only | Grid tiles |
| **Audio &amp; Physics** | **24-cap HRTF + coupled reverb + live Doppler** · `dt`-invariant OGC cloth &amp; KCC | Canned audio | Ambient loops | Minimal |
| **Economy &amp; Runtime** | **Conserved 4-tier custody, treaties, `56.8 FPS` 4K-crowd, `152/152` gates, `$0` local** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch v54 in default ISO (PZ) mode (press [V] anytime for ArchViz Dev/Showcase)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump directly to cutaway railcar, bus shuttle, drivable car, or slim-wall SKU shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit train-cutaway
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Verify formatting, zero-warning Clippy, G1–G8 live gates, 8 asset CI gates, and 144-gate critics
./tools/dev.ps1 -Action Verify
```

**Controls:** `[V]` ISO ↔ ArchViz · `WASD`/`RMB` move or steer · `[E]` board/exit vehicle · `[Q]` orbit · `[F1]` 120f budget profiler · `[F4]` CinemaScope · `[F7]` 5-Tab HUD · `[F8]` follow-cam · `[F12]` Guilds/Treaties (`Alt+T`) · `[M]` Atlas · `[F5]`/`[F9]` save/load.

---

## Archive

<details>
<summary><strong><code>v54</code> Wave-3 Proof Sheet &amp; Release Archive</strong></summary>

<br />

![Living Town v54 Wave-3 9-panel proof sheet: tangent-aligned Surface Railcar cutaway, ArchViz wet plaza crowd walk, grounded sedan driving, Civic Plaza 5-actor huddle, 3-part downtown high-rises, slim-wall SKU shop cutaway, Prairie Loop shuttle, winter streetscape, and outer rural compound](docs/media/showcase-v54-sheet.jpg)

- **Latest (`v54` Wave-3, `1440×900`, [`showcase-2026-12-22-v54-w3`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3)):** Uncut RTX 4090 Wave-3 reels (`archviz_wet_plaza_long_after.mp4`, `train_cutaway_long_after.mp4`, `drive_sedan_after.mp4`), 9-panel proof sheet, `1440×900` stills &amp; `SHA256SUMS.txt`
- **Previous:**
  [`v54-w2`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54) ·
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
