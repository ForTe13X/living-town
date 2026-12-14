<h1 align="center">Living Town</h1>

<p align="center">
  Deterministic procedural living-world &amp; life-simulation engine built in <strong>Rust 1.97.1</strong> &amp; <strong>Bevy 0.20.1</strong>.
</p>

<p align="center">
  <a href="#showcase">Showcase</a> ·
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
    <img src="docs/charts/kpi-strip-light.svg" alt="Living Town v46 key metrics: 88/88 Master Critic, 144,000 km2 single-seed region, 1,100+ SKUs in 1 GPU draw call, under 60 ms cohort throughput" width="100%" />
  </picture>
</p>

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town v46 highlight reel: CivicPlaza 2K flagstones and F8 Steadicam meadow walk, Glacial Tarn backlit botanical conifers, Guild Atelier wine press, Peak Castle candlelit banquet hall, and Burger Frontier craft grill" width="880" />
</p>

> **Repository model:** Active development runs in private `bevy-survival-lab` and syncs here on `main` as clean squashed snapshots. The archived legacy prototype remains on [`master`](https://github.com/ForTe13X/living-town/tree/master).

---

## Showcase

Direct Vulkan captures from the playable Rust/Bevy client (`0 / 512` stutter, `0` blank frames, `13/13` cross-vendor `u32` PCG shaders, **`88 / 88 PASS`** Master Critic). Full `1440×900` 4-act HD featurettes live on [**Release `showcase-2026-12-14-v46`**](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46).

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v46-patios-biomech-hud.gif" alt="v46 v13 embodied kinematics, 16 physical footwear PBR kits, 3 third-place 2K patios, Glacial Tarn dock, Guild Atelier, and F8 Steadicam follow-cam" width="100%" />
      <br />
      <strong><code>v46</code> Kinematics, Footwear PBR &amp; <code>2K</code> Patios</strong><br />
      <code>v13</code> Bollo-2018 inertial kinematics, VOR gaze, <code>16</code> bone-socketed <code>v12</code> footwear kits, all-3 Oldenburg third-place <code>2K</code> stone patios, and frame-0 sticky <code>F8</code> follow-cam.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v44-castle-anatomy-sanctuaries.gif" alt="v43-v44 GlacierCellar cleaver, BasaltHearth geothermal forge, Burger Frontier craft grill, Viceroy Vault brass lantern, and Peak Castle candlelit hall" width="100%" />
      <br />
      <strong><code>v43–v44</code> Sanctuaries, Candlelit Castle &amp; Gastronomy</strong><br />
      All <code>14 / 14</code> biopic &amp; castle sanctuaries with <code>2K</code> PBR sweeps, <code>10</code> bone-socketed held props (<code>GlacierCleaver</code>, <code>BrassLantern</code>, <code>LuthierViolin</code>), and live <code>F7</code> resident anatomy HUD.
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
    <img src="docs/charts/critic-telemetry-light.svg" alt="Living Town 88-Gate Unified 7-Pillar Master Critic scorecard and v37 to v46 gate progression" width="100%" />
  </picture>
</p>

- **Embodied `v13` Biomechanics & Footwear (`A1–A24`, `97.14`):** Quintic `InertialSpring1D` (`0.0000 rad` settle), footwear-coupled ankle bank, `VOR head_free = 0.88`, `4×` sub-stepped prop pendulums, and `1,024`-citizen `p05/p95` tail-risk ratchet (`arm_p95 = 0.000 mm`, `sole_p05 = +4.45 mm`).
- **Deterministic Cross-Vendor Rendering (`S1–S24`, `97.48`):** `13 / 13` `.wesl` shaders verified on integer `u32` PCG hashing (`99.98%` NVIDIA 4090 / AMD 8060S parity), `99.6%` 1K–2K BC7/BC5 PBR surfaces, `6.14 km` Ring 0–3 horizon, and `Z1–Z4` slippy `[M]` atlas.
- **Axiomatic Cohort & Conserved Custody (`P2–P4`):** `2,000 × 365d` (`730,000` resident-days) in `< 60 ms` (`304 B/res`), audited live by BFO/DOLCE/UN `A01–A08` axioms and compiled `modular_variants_v9c.json` (`15H / 24S`, `0` hard violations).
- **Live Tier-0 Physics & Structural Oracle (`P5`, `97.00`):** Dual-foot switchback KCC climbers, 8-pontoon `ArchimedeanBoatBody` + SIGGRAPH 2025 `AvbdCableChain` mooring, XPBD cloth (`0` penetrations), and Gothic buttress DSM FEM (`FoS = 17.5`).

---

## Architecture

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/charts/architecture-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/charts/architecture-light.svg">
    <img src="docs/charts/architecture-light.svg" alt="Living Town 4-stage Rust and Bevy workspace pipeline: worldgen, sandbox_world, bevy_client, 88-Gate Critics" width="100%" />
  </picture>
</p>

---

## Comparison

| Dimension | **Living Town** | Commercial Life Sims | City Builders | Colony Sims | LLM-Agent Demos |
| --- | --- | --- | --- | --- | --- |
| **World Scale** | **`144,000 km²`** single-seed (`Z1–Z4` + `6.14 km` horizon) | Compact lots / districts | Regional zoning shells | Single colony tile | Tiny scripted map |
| **Interiors & Retail** | **Cutaways + `1`-draw `1,100+`-SKU** conserved shelves | Rich small-lot interiors | Exterior shells only | Player-built tiles | Static props |
| **Transit** | **Live cutaway** bus, metro, rail, ferry & airliner | Off-map rabbitholes | Statistical commuters | Rare abstraction | Teleport / walk |
| **Economy & Axioms** | **Conserved `67M`-SKU chain** + `BFO/UN` & `v9c` gates | Infinite household buy | Aggregate freight flows | Local stockpiles | Unconstrained text |
| **Autonomy & Runtime** | **`2,000 × 365d < 60 ms`**, native Rust/Bevy, `$0` API | Closed commercial | Closed commercial | Closed commercial | Slow cloud LLM |

---

## Quick Start

Requires [Rust `1.97.1`](https://rustup.rs/) (`rust-toolchain.toml`), Windows SDK / VS Build Tools, and a Vulkan GPU.

```powershell
# Launch v46 Glacial Tarn, CivicPlaza, or 2.39:1 CinemaScope 14 Rue de Seine
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit glacial-lake
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit rue-de-seine --cinema-scope --cinema-rail 12

# Verify formatting, zero-warning Clippy, and 88-gate workspace tests
./tools/dev.ps1 -Action Verify
```

**Controls:** `WASD` / `RMB` move · `E`/`I` inspect · `LMB` ray-pick citizen · `F4` `2.39:1` CinemaScope · `F6` Alpine HUD · `F7` Anatomy/Trajectory HUD (`N`/`P` cycle) · `F8` Steadicam follow-cam · `M` Worldview Atlas · `F5`/`F9` save/load.

---

## Archive

<details>
<summary><strong><code>v46</code> 12-Panel Contact Sheet &amp; Full HD Video Releases (<code>v46</code> → <code>v7b</code>)</strong></summary>

<br />

![Living Town v46 12-panel 2.39:1 CinemaScope overview: CharacterCast v13 kinematics, Glacial Tarn botanical conifers, Guild Atelier, CivicPlaza 2K flagstones and F8 Steadicam meadow, GlacierCellar, BasaltHearth, Burger Frontier, and Peak Castle banquet hall](docs/media/showcase-v46-sheet.jpg)

- **Latest (`v43–v46`, `1440×900 @ 30 fps`, [`showcase-2026-12-14-v46`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-14-v46)):**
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
