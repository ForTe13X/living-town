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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town overview: 144,000 square kilometer single-seed world with 24 towns and 404 shops, 56.8 FPS with 4,000 citizens on RTX 4090, 613 100 percent CC0 PBR models with 6-room 3D audio, and 2,154 Rust tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town live gameplay reel: browsing shelves inside a bookshop and stepping onto a brick street, strolling through a rain-slicked plaza with umbrella crowds, riding a walkable cutaway surface railcar, and commuting on the Prairie Loop cutaway bus" width="880" />
</p>

> **Public Mirror:** Active development syncs here from the primary repository (early prototype preserved on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Full `1440×900` RTX 4090 gameplay reels, architectural plates, and proof sheet are published on [**Release `showcase-2026-12-25`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-25).

---

## Gallery

Real-time Vulkan captures from the native Rust &amp; Bevy client — `Plan | 3D | ArchViz` camera modes, Deferred SSR rain puddles, reflecting-basin courtyards, shadowed interiors, walkable cutaway transit, and **`613`** procedural `100%` CC0 PBR models.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/demo-shop-street.gif" alt="Character browsing stocked bookshop shelves with bag UI and stepping outside onto a brick storefront street with strolling neighbors" width="100%" />
      <br />
      <strong>Walk-In Bookshop &amp; Street-Level Exploration</strong><br />
      Stocked single-draw retail shelves, sculpted hair and layered clothing, and seamless indoor-to-street transitions.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/demo-rainy-plaza.gif" alt="Rain-slicked Civic Commons Plaza walkthrough with glossy wet flagstones, stone steps, trees, and citizens walking under upright rain umbrellas" width="100%" />
      <br />
      <strong>Rain-Slicked Plaza &amp; Umbrella Crowds</strong><br />
      Glossy wet flagstones, upright rain umbrellas, autonomous pedestrian steering, and a live horizon compass.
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
      <img src="docs/media/still-tavern-shadows.jpg" alt="Enclosed Oak and Brass Tavern interior with oak wainscoting, warm brass pendant lighting casting crisp table-leg shadows across a Persian rug, and four seated diners" width="100%" />
      <br />
      <sub><em>Oak &amp; Brass Tavern · Shadowed ArchViz Interior</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-courtyard-basin.jpg" alt="Rain-slicked Civic Commons Plaza with Deferred SSR puddles, reflecting pool with cherry-blossom island trees and blue hydrangeas, and umbrella pedestrians" width="100%" />
      <br />
      <sub><em>Reflecting-Basin Courtyard · Deferred SSR Puddles</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-apartment-cutaway.jpg" alt="Fourth-floor residential apartment isometric cutaway with matte charcoal wall poche, warm kitchen and bedroom interiors, and live shelf bag interface" width="100%" />
      <br />
      <sub><em>4th-Floor Apartment · Isometric Cutaway &amp; UI</em></sub>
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

- **Single-Seed Regional Scale &amp; Equilibrium:** Generates a **`144,000 km²`** region in **`8.57 s`** via parallel `StageDag` waves, `BLAKE3`-signed elevation datums, and `12/12` balanced facility calibration across `420` settlements — `24` towns, `404` walk-in shops, `48` vaulted cellars, `3,840` facades, and a `16 km` packed horizon arena.
- **Three-Mode Architectural Views &amp; Cutaway Transit:** Switch seamlessly across orthographic **`Plan`** (with floor area &amp; daily sunlight readouts), matte-poché **`3D`** isometric cutaways, and fog-free shadowed **`ArchViz`** rooms; drive grounded vehicles or ride walkable cutaway trains, shuttle buses, and ferries.
- **Deferred SSR Wetness, `512²` Continuum &amp; 3D Audio:** Vulkan Deferred SSR puddle mirrors, unburied reflecting-basin courtyards with blossom trees &amp; hydrangeas, `512 × 512` GPU VRCS granular tracks &amp; Beer–Lambert spectral water, `32 B` adaptive night lighting, `36` pattern garments &amp; `48` hairstyles, and `6`-room 3D HRTF + Doppler audio.
- **Verified Performance &amp; Open Asset Craft:** **`56.8 FPS`** with `4,000` active citizens on RTX 4090, `< 1.5%` frame-rate drift (`30/60/144 Hz`), `102.4k` Merkle-sharded saves, **`613`** `100%` CC0 full-PBR models (`0` paid assets), and **`2,154`** Rust tests across Vulkan &amp; DirectX 12.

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
| **World Scale** | **`144,000 km²`** (`8.57 s` · `420` calibrated settlements · `16 km` horizon) | Small neighborhoods | Exterior shells | Single map tile |
| **Interiors &amp; Transit** | **`Plan` / `3D` / `ArchViz` rooms + drivable cars &amp; walkable rail/bus/ferry** | Lot loading screens | Non-playable shells | Top-down tiles |
| **Visuals &amp; Audio** | **Deferred SSR puddles · `512²` VRCS water · `6`-room 3D HRTF &amp; Doppler** | Preset loops | Ambient beds | Minimal |
| **Assets &amp; Stack** | **Pure Rust + Bevy (`2,154` tests) · `613` 100% CC0 models** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch the procedural region (press [V] anytime to cycle Plan / 3D / ArchViz views)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump straight into a cutaway railcar, bus shuttle, or walk-in retail shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit train-cutaway
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Run formatting, Clippy, and all 2,154 workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:** `V` cycle `Plan` / `3D` / `ArchViz` · `WASD`/`RMB` move or drive · `E` interact / board vehicle · `Q` orbit · `F1` frame profiler · `F4` widescreen · `F7` HUD · `M` regional map · `F5`/`F9` save &amp; load.

---

## Archive

<details>
<summary><strong>Gallery Proof Sheet, Releases &amp; Workspace Crates</strong></summary>

<br />

![Living Town 9-panel proof sheet showing 4th-floor apartment cutaway, top-down architectural Plan view, reflecting-basin courtyard with blossom trees and hydrangeas, rain-slicked SSR plaza with umbrellas, shadowed Oak and Brass Tavern interior, calibrated midnight street, Prairie Loop bus cutaway, Surface Railcar cutaway, and downtown articulated high-rises](docs/media/showcase-sheet.jpg)

- **Latest ([`showcase-2026-12-25`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-25)):** Synced to `2,154`-test build with Deferred SSR rain puddles, reflecting-basin courtyards, orthographic `Plan` view, shadowed ArchViz interiors, calibrated midnight streetlamps, `1440×900` RTX 4090 reels &amp; plates, 9-panel proof sheet &amp; checksums
- **Previous Releases:**
  [`2026-12-24`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-24) ·
  [`2026-12-23`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-23) ·
  [`2026-12-22`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3) ·
  [`2026-12-18`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) ·
  [`2026-12-14`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46) ·
  [`2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13-v37)
- **Workspace Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Design Notes:** [Building generation](docs/building-generation.md) · [Terrain &amp; climate](docs/terrain-climate-plan.md) · [Changelog](docs/CHANGELOG.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
