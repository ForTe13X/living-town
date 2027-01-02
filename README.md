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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town overview: 144,000 square kilometer single-seed world with 10M-tree hierarchical voxel forests, 55.8 FPS with 4,000 citizens on RTX 4090, 613 100 percent CC0 PBR models with 6-room 3D audio, and 2,775 Rust tests" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town live gameplay reel: sunlit wildflower meadow with forked birches and hares, rain-slicked plaza with umbrella crowds, Houdini-fitted kitchen interior, and walkable cutaway surface railcar" width="880" />
</p>

> **Public Mirror:** Active development syncs here from the primary repository (early prototype preserved on [`master`](https://github.com/ForTe13X/living-town/tree/master)). Full `1440×900` RTX 4090 woodland-edge, birch-forest, fitted-kitchen, multi-floor stairwell, dawn-mist, and rainy-plaza reels and plates are published on [**Release `showcase-2027-01-01`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2027-01-01).

---

## Gallery

Real-time Vulkan captures from the native Rust &amp; Bevy client — `Plan | 3D | ArchViz` camera modes, `10M`-tree distant voxel forests, 4-pass GPU fluid ground mist, Houdini-fitted interiors with anatomical reach &amp; foley, Deferred SSR rain puddles, reflecting-basin courtyards, walkable cutaway transit, and **`613`** procedural `100%` CC0 PBR models.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/demo-woodland-meadow.gif" alt="Walking across a sunlit wildflower meadow with hares and forked birches into a dappled birch forest understory with ferns and moss" width="100%" />
      <br />
      <strong>Wildflower Meadows &amp; Birch Understory</strong><br />
      Forked birch canopies, open-whorl distant conifers, wildflower drifts, moss and leaf-litter floors, and roaming wildlife.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/demo-rainy-plaza.gif" alt="Dawn reflecting-basin courtyard with drifting fluid ground mist followed by a rain-slicked plaza with hydrangeas, warm bollards, and upright rain umbrellas" width="100%" />
      <br />
      <strong>Courtyard Fluid Mist &amp; Rain-Slicked Plaza</strong><br />
      4-pass GPU Eulerian ground mist over reflecting stone basins, Deferred SSR wet flagstones, and autonomous umbrella crowds.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/demo-fitted-interiors.gif" alt="Houdini-fitted kitchen with espresso machine and range, multi-floor hallway with oval mirror and stairwell, and the fog-free shadowed Oak and Brass Tavern" width="100%" />
      <br />
      <strong>Houdini Fitted Interiors &amp; Shadowed ArchViz</strong><br />
      Procedural fitted kitchens, stairwells, and fog-free dining halls with anatomical hand reaches, shower trays, and surface foley.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/demo-cutaway-transit.gif" alt="Walkable cutaway surface railcar departing a busy platform followed by the Prairie Loop cutaway shuttle bus turning past tree-lined streets" width="100%" />
      <br />
      <strong>Walkable Cutaway Rail &amp; Shuttle Transit</strong><br />
      Zero-loading-screen passenger railcars and local shuttle buses with seated riders, live boarding, moving audio, and stop timers.
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-woodland-meadow.jpg" alt="Sunlit woodland edge with blooming wildflowers, forked birches, hares on a grassy slope, and distant open-whorl conifer ridges" width="100%" />
      <br />
      <sub><em>Woodland Edge · Wildflower Meadow, Birches &amp; Conifers</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-courtyard-basin.jpg" alt="Dawn reflecting-basin courtyard with blooming cherry-blossom and green island trees, blue hydrangeas, climbing ivy on stone columns, warm glowing bollard lanterns, and strolling citizens" width="100%" />
      <br />
      <sub><em>Dawn Courtyard · Reflecting Basin, Climbing Ivy &amp; Lanterns</em></sub>
    </td>
    <td width="33.3%" align="center" valign="top">
      <img src="docs/media/still-tavern-shadows.jpg" alt="Enclosed Oak and Brass Tavern interior with oak wainscoting, warm brass pendant lighting casting crisp table-leg shadows across a Persian rug, and four seated diners" width="100%" />
      <br />
      <sub><em>Oak &amp; Brass Tavern · Shadowed ArchViz Interior</em></sub>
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

- **Anatomical Citizens, Handrail Stair IK &amp; Surface Foley Audio:** Dual-resolution CC0 characters feature knuckle/tendon/nail-bed hands, pigmented eye islands with live glTF blink &amp; gaze expressions, all `48` hairlines fitted from scalp to nape, tailored closures/cuffs/field packs/footwear, arm-counterbalanced planted turns, Houdini two-grip chair pulls &amp; sits, sole-pressed grass, palm-guided handrail tracking across straight, turning, and spiral stairs, wrist-frame stock handoffs, and shower-tray turn steps — paired with `6`-room 3D HRTF audio, `12` original wildlife landing/call field effects, and distinct chair, washroom, meadow, woodland, timber-tread, pencil, thread-reel, and bound-book foley verified against lossless PCM.
- **Fitted Venues, Live Houdini Preview &amp; Botanical Horizon:** Supervised Houdini batch kits cook verified fittings previewable directly in the client without rebuilding alongside live powered cinemas with sightline-priced seating, bookable hotels, public washrooms, staffed counters &amp; freight fulfillment; outdoors pairs forked birch &amp; curved crown-rim broadleaf sprays, open-whorl distant conifers, moss/litter/fern understory, live snowpack switching soil/crowns/cutaways together, 4-pass GPU fluid ground mist, and Ring-1 `512²` GPU VRCS caustics.
- **Tensor-Network GI, Exact Ecology &amp; In-Crate SIMD:** `SLGI01` compresses 4D sky-diffuse and urban-canyon bounce GI `18.9×` (`53.8 dB` PSNR, `0` extra GPU taps); exact `ChristallerTtn`/`HybridRingTtn` resolves `420` settlements in **`34–40 µs`** (`+2.97×` AVX2+FMA); Euclidean wire-cost partitioning cuts cross-shard commutes `70.5% → 12.2%` across `102.4k` Merkle-sharded residents; plus zero-external-compiler Rust `AVX-512VBMI`/`AVX-512F` SIMD, `SLISP01` declarative rules, orthographic **`Plan`** / matte-poché **`3D`** / fog-free shadowed **`ArchViz`** views, Deferred SSR puddles, and `262k` GPU light clusters.
- **Verified Performance &amp; Open Asset Craft:** **`55.8 FPS`** with `4,000` active citizens on RTX 4090, `144,000 km²` generated in `8.57 s`, streaming sparse county saves verified across full weekly resident soaks, **`613`** `100%` CC0 full-PBR models audited across all 9 UE Fab asset-quality dimensions (`0` paid assets), and **`2,775`** Rust tests across Vulkan &amp; DirectX 12.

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
| **Assets &amp; Stack** | **Pure Rust + Bevy (`2,775` tests) · Houdini batch kits · `613` CC0 models** | Closed | Closed | Closed |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan or DirectX 12 GPU.

```powershell
# Launch the procedural region (press [V] anytime to cycle Plan / 3D / ArchViz views)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey

# Jump straight into a cutaway railcar, bus shuttle, or walk-in retail shop
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit train-cutaway
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit sku-shop

# Run formatting, Clippy, and all 2,775 workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:** `V` cycle `Plan` / `3D` / `ArchViz` · `WASD`/`RMB` move or drive · `E` interact / board vehicle · `Q` orbit · `F1` frame profiler · `F4` widescreen · `F7` HUD · `M` regional map · `F5`/`F9` save &amp; load.

---

## Archive

<details>
<summary><strong>Gallery Proof Sheet, Releases &amp; Workspace Crates</strong></summary>

<br />

![Living Town 9-panel proof sheet showing 4th-floor apartment cutaway, top-down architectural Plan view, dawn reflecting-basin courtyard with climbing ivy, rain-slicked SSR plaza with upright umbrellas, shadowed Oak and Brass Tavern interior, sunlit woodland-edge wildflower meadow with forked birches and conifers, Houdini-fitted kitchen with live stock and foley audio, fitted multi-floor stairwell hall with oval mirror, and nocturnal lantern courtyard](docs/media/showcase-sheet.jpg)

- **Latest ([`showcase-2027-01-01`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2027-01-01)):** Synced to `2,775`-test build adding `12` wildlife field effects, sole-pressed grass, chair &amp; washroom foley, scalp-to-nape hair fitting, streaming sparse county saves, woodland-edge meadow &amp; birch forest reels, Houdini-fitted kitchen &amp; stairwell walks, dawn fluid-mist &amp; rainy-plaza captures, stills, refreshed 9-panel proof sheet &amp; checksums
- **Previous Releases:**
  [`2026-12-31`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-31) ·
  [`2026-12-29`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-29) ·
  [`2026-12-27`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-27) ·
  [`2026-12-26`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-26) ·
  [`2026-12-25`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-25) ·
  [`2026-12-24`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-24) ·
  [`2026-12-23`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-23) ·
  [`2026-12-22`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-22-v54-w3) ·
  [`2026-12-18`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-18-v53) ·
  [`2026-12-14`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46)
- **Workspace Crates:** `crates/worldgen` · `crates/sandbox_world` · `crates/bevy_client` · `crates/art_baker` · `assets/kits` · `assets/shaders`
- **Design &amp; Play Guides:** [Playing occupied towns](docs/occupied-towns.md) · [Fields &amp; forests](docs/vegetation.md) · [Building generation](docs/building-generation.md) · [Terrain &amp; climate](docs/terrain-climate-plan.md) · [Changelog](docs/CHANGELOG.md)

</details>

---

## License

Copyright © ForTe13X. All Rights Reserved — see [`LICENSE`](LICENSE).
