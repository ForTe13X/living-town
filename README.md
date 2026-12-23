<h1 align="center">Living Town</h1>

<p align="center">
  Procedural living-world &amp; life-simulation engine in <strong>Rust</strong> &amp; <strong>Bevy</strong>.
</p>

<p align="center">
  <a href="#gallery">Gallery</a> ·
  <a href="#engineering">Engineering</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#comparison">Comparison</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#archive">Archive</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/kpi-strip-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/kpi-strip-light.svg">
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town overview: 144,000 square kilometer single-seed world with 24 towns and 404 shops, 56.8 FPS with 4,000 citizens on RTX 4090, 622 100 percent CC0 PBR models with 3D HRTF audio, and 1,826 Rust tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town live gameplay reel: browsing shelves inside a bookshop and stepping onto a brick street, strolling through Civic Commons Plaza, riding a walkable cutaway surface railcar, and commuting on the Prairie Loop cutaway bus" width="880" />
</p>

> **Public Mirror:** Active development syncs here from the primary repository (early prototype preserved on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Full `1440×900` RTX 4090 gameplay reels, stills, and proof sheet are published on [**Release `showcase-2026-12-23`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-23).

---

## Gallery

Real-time Vulkan captures from the native Rust &amp; Bevy client — walk-in shops, crowded plazas, drivable vehicles, walkable cutaway transit, and **`622`** procedural `100%` CC0 PBR models.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/demo-shop-street.gif" alt="Character browsing stocked bookshop shelves with bag UI and stepping outside onto a brick storefront street with strolling neighbors" width="100%" />
      <br />
      <strong>Walk-In Bookshop &amp; Street-Level Exploration</strong><br />
      Stocked single-draw retail shelves, sculpted hair and layered clothing, and seamless indoor-to-street transitions.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/demo-civic-plaza.gif" alt="Bustling Civic Commons Plaza in street-level view with fountain, clock monument, wildflowers, linden trees, diverse citizens, and horizon compass" width="100%" />
      <br />
      <strong>Civic Commons Plaza &amp; Living Crowds</strong><br />
      Botanical trees, wildflowers, limestone monuments, autonomous pedestrian steering, and a live horizon compass.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/demo-surface-rail.gif" alt="Walkable cutaway surface railcar with seated passengers, cafe tables, and conductor departing a busy station platform" width="100%" />
      <br />
      <strong>Surface Railcar · Walkable Train Cutaway</strong><br />
      Real-time cutaway passenger rail with interior seating, café tables, live boarding, and smooth track following.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/demo-bus-transit.gif" alt="Sunlit Prairie Loop cutaway shuttle bus turning around tree-lined streets past pedestrians, crosswalks, and a bus shelter with live stop countdown" width="100%" />
      <br />
      <strong>Prairie Loop Shuttle · Live Cutaway Bus</strong><br />
      Zero-loading-screen bus commutes with visible seated riders, sidewalk traffic, moving Doppler audio, and stop timers.
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-bookshop-street.jpg" alt="Street-level view of brick storefronts, window planters, and strolling neighbors outside the bookshop" width="100%" />
      <br />
      <sub><em>Street-Level View · Brick Storefronts</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-civic-plaza.jpg" alt="Civic Commons Plaza filled with citizens, wildflowers, linden trees, and the limestone clock monument" width="100%" />
      <br />
      <sub><em>Civic Commons Plaza · Living Crowd</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-surface-rail.jpg" alt="Cutaway passenger railcar crossing winter tracks with seated riders and cafe tables" width="100%" />
      <br />
      <sub><em>Surface Railcar · Walkable Cutaway</em></sub>
    </td>
  </tr>
</table>

---

## Engineering

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/benchmarks-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/benchmarks-light.svg">
    <img src="docs/charts/benchmarks-light.svg" alt="Living Town runtime performance budgets on RTX 4090 and world simulation specifications" width="100%" />
  </picture>
</p>

- **Single-Seed Regional Scale:** Generates a **`144,000 km²`** region in **`8.57 s`** — `24` towns, `404` walk-in shops (`1`-draw-call `1,248`-item instanced shelves), `48` vaulted root cellars, `3,840` procedural facade variants, and multi-storey cutaway interiors.
- **No-Rabbithole Transit &amp; Driving:** Drive cars, RVs, and bicycles directly on grounded roads, or ride walkable cutaway surface trains, shuttle buses, and ferries while surrounding neighborhoods stream seamlessly.
- **Physical Craft, Cloth &amp; Spatial Audio:** Sculpted lock-curl hair, 2D-pattern cloth simulation, inertia-bounded tool/melee physics, granular terrain tracks &amp; two-way shallow-water wakes, and **`24`-voice** 3D HRTF, room reverb, and vehicle Doppler audio.
- **Verified Performance &amp; Open Asset Craft:** **`56.8 FPS`** with `4,000` active citizens on RTX 4090, `< 1.5%` frame-rate drift across `30/60/144 Hz`, **`622`** `100%` CC0 full-PBR models (`0` paid dependencies), and **`1,826`** Rust tests across Vulkan &amp; DirectX 12.

---

## Architecture

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/architecture-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/architecture-light.svg">
    <img src="docs/charts/architecture-light.svg" alt="Living Town four-crate Rust and Bevy pipeline: worldgen, sandbox_world, bevy_client, art_baker" width="100%" />
  </picture>
</p>

---

## Comparison

| Dimension | **Living Town** | Life Sims | City Builders | Colony Sims |
| :--- | :--- | :--- | :--- | :--- |
| **World Scale** | **`144,000 km²`** (`8.57 s` generation · 24 towns · 404 shops) | Small neighborhoods | Exterior shells | Single map tile |
| **Interiors &amp; Transit** | **Walk-in cutaways + drivable cars &amp; walkable rail, bus, ferry** | Lot loading screens | Non-playable shells | Top-down tiles |
| **Audio &amp; Physics** | **3D HRTF, coupled reverb &amp; Doppler · cloth, tracks &amp; wakes** | Preset loops | Ambient beds | Minimal |
| **Assets &amp; Stack** | **Pure Rust + Bevy (`1,826` tests) · `622` 100% CC0 models** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch the procedural region (press [V] anytime to switch isometric <-> street-level view)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump straight into a cutaway railcar, bus shuttle, or walk-in retail shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit train-cutaway
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Run formatting, Clippy, and all 1,826 workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:** `V` isometric ↔ street view · `WASD`/`RMB` move or drive · `E` interact / board vehicle · `Q` orbit · `F1` frame profiler · `F4` widescreen · `F7` HUD · `M` regional map · `F5`/`F9` save &amp; load.

---

## Archive

<details>
<summary><strong>Gallery Proof Sheet, Releases &amp; Workspace Crates</strong></summary>

<br />

![Living Town 9-panel proof sheet showing bookshop interior, brick streetscape, Civic Commons Plaza crowd, Prairie Loop bus cutaway, Surface Railcar cutaway, drivable sedan, downtown articulated blocks, slim-wall cutaway shop, and winter season streetscape](docs/media/showcase-sheet.jpg)

- **Latest ([`showcase-2026-12-23`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-23)):** Uncut `1440×900` RTX 4090 gameplay reels (bookshop-to-street walk, Civic Plaza, Prairie Loop bus, Surface Railcar), `1440×900` stills, 9-panel proof sheet &amp; checksums
- **Previous Releases:**
  [`2026-12-22`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3) ·
  [`2026-12-18`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) ·
  [`2026-12-14`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46) ·
  [`2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13-v37) ·
  [`2026-12-12`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-12) ·
  [`2026-12-10`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-10)
- **Workspace Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Design Notes:** [Building generation](docs/building-generation.md) · [Terrain &amp; climate](docs/terrain-climate-plan.md) · [Changelog](docs/CHANGELOG.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
