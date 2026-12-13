# Living Town

Public showcase repository for a deterministic, procedural living-world and life-simulation engine built from scratch in **Rust (`1.97.1`, edition `2024`)** and **Bevy (`0.20.1`, Vulkan)**.

Start anywhere in a single-seed **144,000 km²** region, drop smoothly from regional roads and rivers into organic non-grid or gridded towns, step into *14 Rue de Seine* with `Forward` WGSL parallax facades and a walk-in `72/28` Konbini packing **`1,100+` stocked 3D SKUs into a single GPU draw call**, explore extreme-biome biopic setpieces and the Alpine Peak Castle Hotel, ride inside cutaway buses, metros, trains, ferries, and airliners, and observe `2,000`-resident × `365`-day axiomatic trajectories (`730,000` resident-days in `< 60 ms`) live in the `F7` Trajectory Observatory HUD.

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town v30 in-engine highlight reel: 14 Rue de Seine parallax facade & F7 Trajectory HUD, single-draw 1,100-SKU walk-in Konbini, volcanic Basalt Hearth geothermal setpiece, Alpine Peak Castle Hotel, and golden-hour city" width="820" />
</p>

<p align="center">
  <a href="#showcase">Showcase</a> ·
  <a href="#highlights">Highlights</a> ·
  <a href="#how-it-differs-from-similar-projects">How It Differs</a> ·
  <a href="#start-playing">Start Playing</a> ·
  <a href="#world-engine">World Engine</a> ·
  <a href="#development--verification">Development</a>
</p>

> **Repository model:** Active day-to-day development lives in the private `bevy-survival-lab` repository and is published here on `main` as clean, squashed showcase snapshots. The earlier legacy prototype remains archived on the [`master`](https://github.com/ForTe13X/living-town/tree/master) branch and in earlier [releases](https://github.com/ForTe13X/living-town/releases).

---

## Showcase

All loops below are direct, in-engine Vulkan captures recorded from the playable Rust/Bevy client (`0.0%` stutter fixed-clock capture, `0` blank frames, **`M8 = 81.4 / 100`** CS2 visual benchmark). **Full-length HD videos with audio** are attached to our releases ([latest: `showcase-2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13)):

- **Latest (`v28–v30`, `1440×900 @ 30 fps`, [`showcase-2026-12-13`](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-13)):**
  [**`v30` *14 Rue de Seine*, `1,100+`-SKU Konbini, XPBD Cloth & `F7` HUD `46s`**](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-13/living-town-v30-rue-de-seine-1100-skus-cloth-hud.mp4) ·
  [**`v29` Atelier `Forma/Sculta` SKUs, Ambient VFX & Gait Polish `46s`**](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-13/living-town-v29-atelier-forma-skus-vfx.mp4) ·
  [**`v28` Extreme-Biome Setpieces, 1K PBR & Life-Sim Cohort `46s`**](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-13/living-town-v28-extreme-biomes-pbr-life-sim.mp4)
- **Archived Reels:**
  [`v24` Castle Hotel & Procedural Interiors `1m 42s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-12/living-town-v24-castle-hotel-and-interiors.mp4) ·
  [`v22` ArchViz & Photoreal City `42s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-12/living-town-v22-archviz-photoreal-city.mp4) ·
  [`v22` Real Geology & Peak Castle `1m 18s`](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-12/living-town-v22-geology-peak-castle.mp4) ·
  [`v7b` `10m 30s` 10-chapter showcase](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-10/living-town-showcase-10m30s.mp4) ·
  [`v7b` `5m 36s` continuous 24h day](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-10/living-town-24h-full-day.mp4)

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-v30-rue-de-seine-biopic.gif" alt="v28-v30 14 Rue de Seine Haussmann & Machiya parallax facades, F7 Trajectory HUD, single-draw 1,100-SKU Konbini walk-in, Guild Atelier Forma/Sculta SKUs, Basalt Hearth geothermal pavilion, and Viceroy Vault spice treasury" width="100%" />
      <br />
      <strong>*14 Rue de Seine*, 1-Draw `1,100+`-SKU Konbini, Cloth &amp; Biopic Setpieces (<code>v28–v30</code>)</strong><br />
      Live Haussmann Parisian × Japanese Machiya city block with <code>Forward</code> WGSL ray-box parallax facades, XPBD soft-body awning &amp; chef apron (<code>0</code> penetrations), walk-in <code>72/28</code> Konbini packing <code>1,100+</code> 3D retail SKUs into <code>1</code> GPU draw call, live <code>F7</code> Trajectory Observatory HUD (<code>2,000 × 365d</code>, <code>8/8</code> gates, <code>0/4,380</code> violations), and extreme-biome PBR setpieces (<code>M8 = 81.4 / 100</code>, <code>99.5%</code> 1K–2K surfaces).
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-castle-archviz.gif" alt="Alpine Peak Castle Hotel arrival porte-cochere, candlelit Great Hall, rock-cut subterranean thermal spa, and golden-hour photoreal city skyline" width="100%" />
      <br />
      <strong>Alpine Peak Castle Hotel &amp; Golden Photoreal City (<code>v22–v29</code>)</strong><br />
      De-Lego Alpine Castle Heritage Hotel (12-sided tapered towers, conical slate spires, Porte-Cochère motor court, warmly lit ribbed-vault Great Hall, vaulted turquoise Undercroft Thermal Spa, hollow Keep Tower Suite) verified end-to-end across a 14-stage motoring vacation journey, alongside golden-hour PBR city skylines and 4-way street-fronted mansions.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-geology-interiors.gif" alt="Real-geology conifer forest under Rayleigh sky, redrock desert badlands strata, two-point perspective ArchViz living room, and double-pincer procedural PBR interior" width="100%" />
      <br />
      <strong>Real Geology Biomes, ArchViz &amp; Procedural Interiors (<code>v16–v24</code>)</strong><br />
      10 Whittaker biomes with real lithology &amp; altitude lapse rates (conifers, desert badlands strata, glaciated alpine peaks, Rayleigh sky dome + clouds), two-point perspective Real-Estate ArchViz interiors, modular packs (9/9 typologies + <code>world_gastronomy</code> pack), and double-pincer constraint-driven 3D PBR procedural interior synthesis.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-daily-routine.gif" alt="Continuous 24-hour citizen routine: waking, showering, cooking breakfast, watching TV, and sleeping to Day 2" width="100%" />
      <br />
      <strong>Continuous 24-Hour Daily Routine &amp; Smooth Gait</strong><br />
      Wake-up stretch, bathroom &amp; glass shower enclosure, drip coffee / moka pot &amp; stove breakfast with radio, sofa TV lounge, wardrobe outfit swaps, evening bedtime, and Day 2 dawn wakeup—paired with critically-damped harmonic character gait, 20 procedural foley/ambience cues, and multi-cohort annual aging rollover.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-transit-cutaways.gif" alt="Walkable vehicle cutaways: New Flyer Xcelsior XD40 bus, CTA 5000 metro subway, Boeing 737-800 airliner, and Incat 26 m harbor ferry" width="100%" />
      <br />
      <strong>Walkable Multi-Modal Transit Cutaways</strong><br />
      Inspectable live interiors across local shuttle buses (XD40), underground metro stations &amp; subway cars (CTA 5000), commercial airliners (Boeing 737-800), and harbor commuter ferries (Incat 26 m), plus surface rail, sedans, vans, and camper RVs.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-venues-industry.gif" alt="Active venues and regional workplaces: neighborhood restaurant, community fitness gym, hospital reception, and working textile mill" width="100%" />
      <br />
      <strong>Civic Venues, Leisure &amp; Working Industry</strong><br />
      Seated neighborhood restaurant dining, community fitness gyms, karaoke lounges, 2-storey party halls, inpatient hospitals with lifts, hotels with check-in &amp; escalators, supermarkets, and textile mills executing conserved stock transfers.
    </td>
  </tr>
</table>

<details>
<summary><strong>More showcase loops &amp; screenshots:</strong> Crowd scaling GIF, <code>v30</code> Rue de Seine &amp; Konbini sheet, <code>v24</code> Castle Hotel sheet, 20-panel gameplay sheet, and studio cutaway</summary>

<br />

<p align="center">
  <img src="docs/media/showcase-biomes-crowd.gif" alt="1,050 active residents overview, riverbank and wetland shoreline patrol, and woodland understory with translucent fading canopy" width="760" />
</p>

![v30 12-panel overview covering 14 Rue de Seine Forward WGSL parallax facades, live F7 Trajectory Observatory HUD, single-draw 1,100-SKU walk-in Konbini, isometric street cutaway, and Guild Atelier Forma/Sculta SKUs](docs/media/showcase-v30-sheet.jpg)

![v24 12-panel overview covering de-Lego Alpine Peak Castle Hotel arrival, Great Hall, Undercroft Thermal Spa, Keep Tower Suite, procedural PBR interiors, alpine peaks, and 4-way street-fronted mansion](docs/media/showcase-v24-sheet.jpg)

![20-panel in-engine contact sheet spanning 24-hour routines, 7 vehicle cutaways, 1,050-resident crowds, evening venues, and natural biomes](docs/media/showcase-contact-sheet.jpg)

![Warm daylight studio cutaway showing architectural micro-interior furniture, rugs, cabinetry, glazing, HUD vitals, and commonsense status](docs/media/showcase-studio-interior.jpg)

![Woodland edge, working textile mill, Art Deco shopfront, and private hospital patient ward from the playable region](docs/evidence/inhabited-region.jpg)

</details>

---

## Highlights

- **Live *14 Rue de Seine*, `Forward` WGSL Parallax Facades, 1-Draw `1,100+`-SKU Virtual Atlas & XPBD Cloth (`v30`):**
  - Playable Vertical Slice 1 city block (`--visit rue-de-seine` / `--visit konbini-interior`) uniting Haussmann Parisian storey heights (`[4.2, 2.5, 3.6, 3.2] m`), a stepped Japanese *Shasen Seigen* cedar Machiya wing, NFPA 130 `METRO LINE 2` escalator portal, and custom `Forward` WGSL ray-box parallax window interiors (`parallax_city_facade.wesl`) with wrought-iron mullions, Shoji lattice, pleated drapes, and Schlick Fresnel glazing.
  - Tier-2 `SkuAtlasBatch` (`2048×2048` BC7-sRGB + metallic gold-foil ARM) packs **`1,100+` stocked 3D retail boxes, tins, and backlit `+4°C` chilled bottles into `1` GPU draw call**, masked bit-for-bit by `RegionalSupplyEngine`.
  - Deterministic Verlet/XPBD soft-body cloth pilot (`cloth_sim.rs`, **`0` penetrations**, **`< 4%` strain**) driving café awnings and wearable Konbini chef aprons, plus `BuildingGenomeId` (`38` civil programs, `>900M` canonical tiered buildings, NERC `TPL-001` N-1 Grid Gate) and `CityBlockIndirectPlugin`.
- **Axiomatic Ontology (`A01–A08`), `2,000 × 365d` Trajectory Observatory (`F7`), Literary Archetypes & Ambient VFX (`v27–v29`):**
  - Zero-heap Rayon `CoupledCohortEngine` (`304 B/resident`) simulates **`2,000` residents × `365` days (`730,000` resident-days in `< 60 ms`)** under macroeconomic port shocks, audited by formal BFO 2020 / DOLCE + 4-standard UN (`ISIC × ICATUS × COICOP × WCO HS`) axioms (`0/4,380` violations, `8/8` `R1–R8` rationality gates) and surfaced live via the interactive **`F7` Trajectory Observatory HUD**.
  - Bergson–Spinoza biopic narrative engine generalized into 5 literary domains (`15` `LiteraryAtomicUnit`s), `6` watertight `Forma/Sculta` SKU archetypes (`118 KB` total; `48` live products in `--visit atelier-press`), critically-damped harmonic character gait, and deterministic `AmbientVfxPlugin` steam/geothermal plumes/firelight flicker.
- **Photoreal PBR Breakthrough (`M8 = 81.4 / 100`), `99.5%` 1K–2K Surfaces & Extreme-Biome Setpieces (`v25–v28`):**
  - Wave 1–3 PBR upgrades raised `M1` PBR coverage from `36.6%` → **`59.2% (98.7)`** (`1,360` PBR draw calls) and upgraded **`199 / 200` (`99.5%`)** world `surfaces/` KTX2s to 1K–2K BC7/BC5 (`ASSET_AUDIT ok=True`), lifting CS2 composite **`M8` to `81.4 / 100`** (`M3` Micro-Detail `98.3`, `M5` Dynamic Range `84.3`, `M6` Void Cleanliness `91.0`).
  - Added three extreme-biome 3D PBR playable setpieces (`--visit glacier-cellar`, `--visit basalt-hearth`, `--visit viceroy-vault`), daylight-calibrated diegetic street signage (`signage.rs`), `67M`-SKU supply chain + survey IPF calibration, zero-stutter `--capture-fixed` recording, and the modular `world_gastronomy` pack (`+3` tiers, `+7` global culinary themes, `+6` modules).
- **De-Lego Alpine Peak Castle Hotel, Real Geology & 10 Whittaker Biomes (`v13–v24`):**
  - Stormveil-inspired 3D `SpatialGraph` Alpine Citadel transformed via double-pincer adaptive reuse into a themed Castle Heritage Hotel (12-sided tapered drum towers, conical slate spires, Porte-Cochère motor court, candlelit Great Hall, turquoise Undercroft Thermal Spa `L-2`, hollow Keep Tower Suite `L+3`) passing `14/14` vacation journey rules, paired with `0–2,400 m` real-geology terrain, 10 Whittaker biomes, Rayleigh sky dome + clouds, two-point ArchViz camera, editorial glassmorphism HUD, 20 procedural foley cues, and 10-FACS hero character rig.
- **Full 24-hour life-cycle simulation, walkable transit cutaways & conserved supply chains:**
  - Unbroken multi-day resident routines (hygiene, coffee/breakfast, wardrobe changes, sheltered bus waits, commutes, work shifts, paid retail custody, leisure venues, sleep), live cutaway buses/metros/trains/ferries/airliners, finite conserved farm-to-shelf stock, compiled commonsense axioms (`SHADOW_GATE_OK=True`), and AVX2 / AVX-512BW vectorized needs ticks.

---

## How It Differs from Similar Projects

| Dimension | **Living Town** | Commercial Life Sims *(e.g. The Sims, inZOI)* | City Builders *(e.g. Cities: Skylines, SimCity)* | Colony & Survival Sims *(e.g. RimWorld, Dwarf Fortress, Project Zomboid)* | LLM-Agent Town Demos *(e.g. Generative Agents prototypes)* |
| --- | --- | --- | --- | --- | --- |
| **World Scale & Generation** | **144,000 km²** single-seed procedural region with grid **and** organic non-grid towns + `>900M` `BuildingGenomeId` typologies | Single lot or compact hand-authored neighborhood districts | Multi-tile regional map, macro zoning shells only | Small player-built colony map or fixed hand-crafted region | Single tiny 2D/3D village map |
| **Enterable Interiors & Retail** | **Procedural multi-storey cutaways**, `Forward` WGSL parallax facades, and **1-draw `1,100+`-SKU stocked retail aisles** tied to live supply chains | Rich interiors, focused on small active lot counts | Exterior shells only; no interior floorplans or room actions | Enterable interiors, typically player-constructed or static | Minimal scripted rooms |
| **Transit & Vehicles** | **Live cutaway interiors** across bus, rail, metro, ferry, sedan, RV, and commercial airliner + airport terminals | Mostly off-map teleporting / rabbithole commutes | Macro vehicle agents; no interior passenger simulation | Rare or single-vehicle abstraction | Walking only or teleport transitions |
| **Economy, Stock & Axioms** | **Finite conserved physical custody** (`67M`-SKU supply chain) + executable **BFO/DOLCE/UN `A01–A08` axiom verifier** & `NERC N-1` grid gate | Abstract household money; instant infinite item purchases | Aggregate statistical freight/demand flows | Strong local stockpile custody | Usually absent or unconstrained text state |
| **Autonomy & Scale** | **Deterministic `2,000 × 365d` cohort in `< 60 ms` (`304 B/res`)**, live `F7` observatory, compiled commonsense & SIMD needs ticks (`1,050` live crowd) | Deep focus on ~8–30 active residents | Thousands of simplified statistical commuters | ~10–200 pawns/colonists with priority queues | Typically 15–25 slow, cloud-LLM-driven agents |
| **Runtime, Cost & Source** | **Open showcase source, 100% local native Rust + Bevy binary, zero API keys** | Proprietary closed-source commercial games | Proprietary closed-source commercial games | Proprietary (mostly C#/C++ single-game engines) | Recurring cloud LLM cost & high latency |

### What Makes the Architecture Distinct

1. **One continuous scale—from region atlas to stocked retail bottle.** Hydrology, parcel orientation, building floorplans, WGSL parallax facades, room furniture clearances, doors/stairs/lifts, and single-draw `1,100+`-SKU shelves all derive from the same signed generator contract.
2. **No transit rabbitholes.** Scheduled commutes preserve spatial continuity inside cutaway vehicles and stations—from walking to a sheltered bus stop in rain to boarding a bus, railcar, subway, ferry, or airport gate.
3. **Verifiable socio-economic realism, not scripted dioramas.** Everyday plausibility and macro shocks are enforced locally via compiled commonsense axioms (`G3`/`G6`), BFO/DOLCE/UN `A01–A08` invariants, and `R1–R8` rationality gates inspected live via the `F7` Trajectory Observatory HUD.
4. **Conserved goods instead of decorative shelves.** Retail shelves, backlit Konbini coolers, warehouse racks, factory workcells, delivery vans, and resident bags transfer finite quantities with persistent custody across save and reload.

---

## Start Playing

On Windows, install [Rust with rustup](https://rustup.rs/) (pinned by `rust-toolchain.toml` to `1.97.1`) and the Visual Studio C++ Build Tools with a Windows SDK. Run from Windows PowerShell (`5.1` or newer). `tools/dev.ps1` automatically checks `..\.toolchains\cargo` and falls back to `%USERPROFILE%\.cargo\bin` if `cargo` is not already on `PATH`.

```powershell
# Launch playable v30 14 Rue de Seine (parallax facades + XPBD cloth + F7 Trajectory HUD)
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit rue-de-seine --trajectory-hud 0

# Walk inside the single-draw 1,100-SKU 72/28 Konbini or extreme-biome biopic setpieces
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit konbini-interior
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit basalt-hearth

# Or launch via tools/dev.ps1 into any seeded regional site
./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release
./tools/dev.ps1 -Action Sandbox -Seed 191 -Kit survey -Visit food-processing -Release
```

Select a specific graphics adapter on multi-GPU machines:

```powershell
./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release -Adapter 'NVIDIA GeForce RTX 4090'
```

| Action | Controls |
| --- | --- |
| Move or route to a nearby tile | **WASD** or right-click |
| Interact or inspect | **E** or **I** |
| Take or return supplies | **T** or **R** |
| Change floor at a landing | **PgUp** or **PgDn** |
| Rotate room camera (where supported) | **Q** |
| Zoom | Mouse wheel or **M** |
| Toggle `F7` Trajectory Observatory HUD / cycle spotlight | **F7** · **[** / **]** |
| Save, reload, or capture | **F5**, **F9**, or **F12** |

Regional saves go in `local/sandbox/region-<seed>.json`. Reopen a saved region with `./tools/dev.ps1 -Action Sandbox -Seed 7021 -Resume`.

---

## World Engine

| Component | Responsibility |
| --- | --- |
| `crates/worldgen` | Regional atlas, hydrology/climate, `BuildingGenomeId` (`38` programs / `>900M` buildings), non-grid compilers, literary archetypes, `67M`-SKU catalog, modular packs (`world_gastronomy`), and micro-interiors |
| `crates/sandbox_world` | Chunk residency, conserved stocks, `CoupledCohortEngine` (`2,000 × 365d`), BFO/DOLCE/UN `axiomatic_ontology` (`A01–A08`), `trajectory_observatory` (`R1–R8`), compiled commonsense, SIMD needs tick, and versioned saves |
| `crates/bevy_client` | Cutaway Bevy `0.20.1` renderer, *14 Rue de Seine* & `konbini-interior`, 1-draw `sku_atlas.rs`, XPBD `cloth_sim.rs`, `trajectory_hud.rs`, `ambient_vfx.rs`, `biopic_setpieces.rs`, audio, and `--capture-fixed` recorder |
| `crates/art_baker` | Procedural 1K–2K BC7/BC5 KTX2 texture, virtual SKU atlas, and asset baking utilities |
| `assets/kits` | `coastal` and `survey` visual kits (`99.5%` 1K–2K world surfaces), `sku_label_atlas_120`, `Forma/Sculta` SKU GLBs, cutaway vehicles, LODs, and shared fixture dimensions |
| `assets/shaders` | WESL shaders including `parallax_city_facade.wesl`, `facade_glass.wesl`, `crowd_vat.wesl`, terrain soil blending, cutaway visibility, and PBR materials |
| `crates/compat_core`, `java_compat`, `pz_formats`, `diff_runner` | Historical R0–R3 compatibility and differential format crates (archived notes in [CHANGELOG.md](docs/CHANGELOG.md)) |

Further architecture & milestone docs: [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Building implementation plan](docs/building-implementation-plan.md) · [Terrain and climate plan](docs/terrain-climate-plan.md) · [Asset kits](assets/kits/) · [Inhabited-world survey](docs/evidence/inhabited-worlds.md) · [River street ends](docs/evidence/river-street-ends-v215.md) · [Working neighborhoods](docs/evidence/working-neighborhoods.md) · [Coach-subway interchanges](docs/evidence/coach-subway-interchanges-v183.md) · [Ordinary shop sales](docs/evidence/ordinary-shop-sales-v203.md)

---

## Development & Verification

```powershell
# Format check, warning-denying Clippy, and workspace tests
./tools/dev.ps1 -Action Verify

# Release-mode workspace tests
cargo test --workspace --release --locked

# Asset, extension-pack, fixture-socket, and commonsense shadow-gate audits
python tools/art_pipeline/check_fixture_catalog.py
python tools/audit_extension_packs.py
python tools/audit_fixture_sockets.py
```

`Verify` runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` (pass `-Release` to run workspace tests in release mode).

---

## License

Copyright © 2026 Yang Peng (ForTe13X) — **All rights reserved** (source-available public showcase for personal evaluation and study). See [LICENSE](LICENSE) for full terms and third-party asset exceptions.
