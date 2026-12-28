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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town overview: 144,000 square kilometer single-seed world with 10M-tree hierarchical voxel forests, 55.8 FPS with 4,000 citizens on RTX 4090, 613 100 percent CC0 PBR models with 6-room 3D audio, and 2,411 Rust tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town live gameplay reel: browsing shelves inside a bookshop and stepping onto a brick street, strolling through a rain-slicked plaza with umbrella crowds, riding a walkable cutaway surface railcar, and commuting on the Prairie Loop cutaway bus" width="880" />
</p>

> **Public Mirror:** Active development syncs here from the primary repository (early prototype preserved on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Full `1440×900` RTX 4090 woodland, fluid ground-mist, and rainy-plaza reels, architectural plates, and proof sheet are published on [**Release `showcase-2026-12-27`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-27).

---

## Gallery

Real-time Vulkan captures from the native Rust &amp; Bevy client — `Plan | 3D | ArchViz` camera modes, `10M`-tree distant voxel forests, 4-pass GPU fluid ground mist, tensor-network 4D sky/canyon GI, Deferred SSR rain puddles, reflecting-basin courtyards, walkable cutaway transit, and **`613`** procedural `100%` CC0 PBR models.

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
      <img src="docs/media/still-courtyard-basin.jpg" alt="Dawn reflecting-basin courtyard with blooming cherry-blossom and green island trees, blue hydrangeas, climbing ivy on stone columns, warm glowing bollard lanterns, and strolling citizens" width="100%" />
      <br />
      <sub><em>Dawn Courtyard · Reflecting Basin, Climbing Ivy &amp; Lanterns</em></sub>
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

- **Fitted Venues, Live Cinemas, Hotels &amp; Real-Economy Simulation:** Procedural Houdini joinery cooks verified interior fittings and projects live shop stock onto real shelves and counters; cinemas fit projection screens to signed rooms, animate shared films on live power, and price only unobstructed sightline seats; hotels book furnished guest rooms with signed keys and verified resting surfaces; staffed retail counters, remote household freight fulfillment, work shifts, leases, and clinical/guest departments settle through one unified spatial-truth model across `worldgen`, `sandbox_world`, and `bevy_client`.
- **Unified Roads, Vehicles &amp; 10M-Tree Voxel Forests:** A single terrain-conforming road grade links surveyed highways, county crossings, river-mouth bridges, and town streets while parked, cutaway, and drivable vehicles share one continuous identity and door footprint; distant horizons render `10M`-tree hierarchical voxel-aggregate forest tiles (`<= 64 MiB` VRAM), 4-pass GPU fluid ground mist with unified wind, `DistantGrass v2` + climbing ivy, and Ring-1 `512²` GPU VRCS with granular avalanches, wet-sand adhesion, chromatic caustics, and cellular foam.
- **Tensor-Network GI, Exact Ecology &amp; In-Crate SIMD:** `SLGI01` compresses 4D sky-diffuse and urban-canyon bounce GI `18.9×` (`53.8 dB` PSNR, `0` extra GPU taps); exact `ChristallerTtn`/`HybridRingTtn` resolves `420` settlements in **`34–40 µs`** (`+2.97×` AVX2+FMA); Euclidean wire-cost partitioning cuts cross-shard commutes `70.5% → 12.2%` across `102.4k` Merkle-sharded residents; plus zero-external-compiler Rust `AVX-512VBMI`/`AVX-512F` SIMD, `SLISP01` declarative rules, orthographic **`Plan`** / matte-poché **`3D`** / fog-free shadowed **`ArchViz`** views, Deferred SSR puddles, and `262k` GPU light clusters.
- **Verified Performance &amp; Open Asset Craft:** **`55.8 FPS`** with `4,000` active citizens on RTX 4090, `144,000 km²` generated in `8.57 s`, `6`-room 3D HRTF + Doppler audio, **`613`** `100%` CC0 full-PBR models audited across all 9 UE Fab asset-quality dimensions (`0` paid assets), and **`2,411`** Rust tests across Vulkan &amp; DirectX 12.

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
| **World Scale** | **`144,000 km²`** (`8.57 s` · `10M`-tree voxel forests · `34 µs` TTN) | Small neighborhoods | Exterior shells | Single map tile |
| **Interiors &amp; Transit** | **`Plan` / `3D` / `ArchViz` rooms + drivable cars &amp; walkable rail/bus/ferry** | Lot loading screens | Non-playable shells | Top-down tiles |
| **Visuals &amp; Audio** | **SLGI01 GI · 4-pass fluid mist · `512²` VRCS caustics · `6`-room 3D HRTF** | Preset loops | Ambient beds | Minimal |
| **Assets &amp; Stack** | **Pure Rust + Bevy (`2,411` tests) · Houdini fittings · `613` CC0 models** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch the procedural region (press [V] anytime to cycle Plan / 3D / ArchViz views)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump straight into a cutaway railcar, bus shuttle, or walk-in retail shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit train-cutaway
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Run formatting, Clippy, and all 2,411 workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:** `V` cycle `Plan` / `3D` / `ArchViz` · `WASD`/`RMB` move or drive · `E` interact / board vehicle · `Q` orbit · `F1` frame profiler · `F4` widescreen · `F7` HUD · `M` regional map · `F5`/`F9` save &amp; load.

---

## Archive

<details>
<summary><strong>Gallery Proof Sheet, Releases &amp; Workspace Crates</strong></summary>

<br />

![Living Town 9-panel proof sheet showing 4th-floor apartment cutaway, top-down architectural Plan view, dawn reflecting-basin courtyard with climbing ivy, rain-slicked SSR plaza with upright umbrellas and caustics, shadowed Oak and Brass Tavern interior, sunlit woodland forest with 10M-tree distant voxel proxy tiles and fern understory, Prairie Loop bus cutaway, Surface Railcar cutaway, and downtown articulated high-rises](docs/media/showcase-sheet.jpg)

- **Latest ([`showcase-2026-12-27`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-27)):** Synced to `2,254`-test build with `10M`-tree hierarchical voxel forests, 4-pass GPU fluid ground mist &amp; `AetherWind`, `DistantGrass v2` + climbing ivy, avalanche/caustics/foam continuum, `613` Fab-audited CC0 PBR models, `1440×900` RTX 4090 woodland/mist/plaza reels &amp; plates, refreshed 9-panel proof sheet &amp; checksums
- **Previous Releases:**
  [`2026-12-26`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-26) ·
  [`2026-12-25`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-25) ·
  [`2026-12-24`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-24) ·
  [`2026-12-23`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-23) ·
  [`2026-12-22`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3) ·
  [`2026-12-18`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) ·
  [`2026-12-14`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46)
- **Workspace Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Design Notes:** [Building generation](docs/building-generation.md) · [Terrain &amp; climate](docs/terrain-climate-plan.md) · [Changelog](docs/CHANGELOG.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
