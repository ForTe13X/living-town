# Living Town

Public showcase repository for a deterministic, procedural living-world and life-simulation engine built from scratch in **Rust (`1.97.1`, edition `2024`)** and **Bevy (`0.20.1`, Vulkan)**.

Start anywhere in a single-seed **144,000 km²** region, drop smoothly from regional roads and rivers into organic non-grid or gridded towns, step inside furnished multi-storey homes, shops, supermarkets, civic halls, hospitals, hotels, and working factories, ride inside cutaway buses, metros, trains, ferries, and airliners, and follow citizens through continuous 24-hour routines backed by conserved physical supply chains.

<p align="center">
  <img src="docs/media/showcase-hero.gif" alt="Living Town in-engine highlight reel: cooking breakfast with radio, cutaway city bus commute, cutaway Boeing 737-800 airliner, and translucent-canopy woodland trail" width="820" />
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

All loops below are direct, in-engine Vulkan captures recorded from the playable Rust/Bevy client (no pre-rendered cinematics). **Full-length HD videos with audio** are attached to the latest release ([`10m 30s` 10-chapter showcase](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-10/living-town-showcase-10m30s.mp4) · [`5m 36s` continuous 24h day](https://github.com/ForTe13X/living-town/releases/download/showcase-2026-12-10/living-town-24h-full-day.mp4) · [release notes & chapters](https://github.com/ForTe13X/living-town/releases/tag/showcase-2026-12-10)):

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-daily-routine.gif" alt="Continuous 24-hour citizen routine: waking, showering, cooking breakfast, watching TV, and sleeping to Day 2" width="100%" />
      <br />
      <strong>Continuous 24-Hour Daily Routine</strong><br />
      Wake-up stretch, bathroom &amp; glass shower enclosure, drip coffee / moka pot &amp; stove breakfast with radio, sofa TV lounge, wardrobe outfit swaps, evening bedtime, and Day 2 dawn wakeup.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-transit-cutaways.gif" alt="Walkable vehicle cutaways: New Flyer Xcelsior XD40 bus, CTA 5000 metro subway, Boeing 737-800 airliner, and Incat 26 m harbor ferry" width="100%" />
      <br />
      <strong>Walkable Multi-Modal Transit Cutaways</strong><br />
      Inspectable live interiors across local shuttle buses (XD40), underground metro stations &amp; subway cars (CTA 5000), commercial airliners (Boeing 737-800), and harbor commuter ferries (Incat 26 m), plus surface rail, sedans, vans, and camper RVs.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-venues-industry.gif" alt="Active venues and regional workplaces: neighborhood restaurant, community fitness gym, hospital reception, and working textile mill" width="100%" />
      <br />
      <strong>Civic Venues, Leisure &amp; Working Industry</strong><br />
      Seated neighborhood restaurant dining, community fitness gyms, karaoke lounges, 2-storey party halls, inpatient hospitals with lifts, hotels with check-in &amp; escalators, supermarkets, and textile mills executing stock transfers.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/showcase-biomes-crowd.gif" alt="1,050 active residents overview, riverbank and wetland shoreline patrol, and woodland understory with translucent fading canopy" width="100%" />
      <br />
      <strong>Crowd Scaling &amp; Continuous Biomes</strong><br />
      High-count district crowds (<code>1,050</code> active agents captured live), continuous half-metre riverbank and wetland shorelines with reeds and cattails, and layered woodland understories with translucent fading oak/birch canopies.
    </td>
  </tr>
</table>

<details>
<summary><strong>More screenshots:</strong> 20-panel showcase sheet, architectural micro-interior, and regional sites</summary>

<br />

![20-panel in-engine contact sheet spanning 24-hour routines, 7 vehicle cutaways, 1,050-resident crowds, evening venues, and natural biomes](docs/media/showcase-contact-sheet.jpg)

![Warm daylight studio cutaway showing architectural micro-interior furniture, rugs, cabinetry, glazing, HUD vitals, and commonsense status](docs/media/showcase-studio-interior.jpg)

![Woodland edge, working textile mill, Art Deco shopfront, and private hospital patient ward from the playable region](docs/evidence/inhabited-region.jpg)

</details>

---

## Highlights

- **Full 24-hour life-cycle simulation:** Residents move autonomously through unbroken multi-day cycles—waking, toilet & shower hygiene, drip coffee or moka-pot espresso, frying breakfast, listening to radio / watching TV, walking to the wardrobe before changing outfits (including cold-weather coats in rain/winter), sheltered bus-stop waits (reading, headphones, handhelds), commuting, work shifts with coffee/lunch breaks, socializing, paid retail shopping (wallet balance & carried shopping bag custody), evening leisure venues, and nightlight sleep.
- **Walkable transit & commercial fleet:** Instead of fading agents out at street edges, transit operates with real cutaway bodies and interior layouts—city shuttle buses, surface railcars, subterranean metro stations and subway shuttles, regional commuter & airliner aircraft linked to double-height airport terminals, ATC towers, and jetbridges, harbor ferries and docks, plus street-mix sedans, crossover wagons, compact hatchbacks, cargo vans, and camper RVs.
- **Seed-generated 144,000 km² regions & organic non-grid towns:** Unified procedural generation covers climate, hydrology, continuous half-metre terrain relief, 24 m riparian setbacks, riverfront streets ending in rounded pedestrian aprons, dense woodland/meadow/wetland ecology, both gridded urban blocks and authoritative oriented non-grid buildings (`NonGridBuilding`), multiple architectural genres, supermarkets, megaprojects, and detailed micro-interiors.
- **End-to-end conserved supply chains:** Agricultural estates, livestock barns, grain elevators, feed mills, oilseed presses, corrugated boxworks, warehouses, public markets, and retail shops generate, haul, unpack, and sell **finite conserved stock** tied to signed fixture addresses, surviving save/reload cycles intact.
- **Compiled commonsense rules & SIMD performance:** Resident behavior is checked by a fast compiled commonsense layer (hard axioms + soft penalties using O(1) lookup tables, bitmask predicates, fixed-point scoring, and bounded deterministic micro-cliques) with a live `CS:` HUD readout, trace-replay regression gates, thin LTO, and AVX2 / AVX-512BW vectorized needs ticks.
- **Native Rust/Bevy PBR presentation & durable engineering:** Built on Bevy `0.20.1` (Vulkan) with BC7/BC5 KTX2 textures, glTF/GLB asset LODs, WESL terrain soil-blending / cutaway / resident shaders, cross-GPU graphics adapter selection (discrete & integrated GPUs), deterministic seeded world versions, and versioned JSON regional saves.

---

## How It Differs from Similar Projects

| Dimension | **Living Town** | Commercial Life Sims *(e.g. The Sims, inZOI)* | City Builders *(e.g. Cities: Skylines, SimCity)* | Colony & Survival Sims *(e.g. RimWorld, Dwarf Fortress, Project Zomboid)* | LLM-Agent Town Demos *(e.g. Generative Agents prototypes)* |
| --- | --- | --- | --- | --- | --- |
| **World Scale & Generation** | **144,000 km²** single-seed procedural region with grid **and** organic non-grid towns | Single lot or compact hand-authored neighborhood districts | Multi-tile regional map, macro zoning shells only | Small player-built colony map or fixed hand-crafted region | Single tiny 2D/3D village map |
| **Enterable Interiors** | **Procedural multi-storey cutaways** across homes, shops, supermarkets, hospitals (with lifts), hotels (with escalators), civic halls, and factories | Rich interiors, focused on small active lot counts | Exterior shells only; no interior floorplans or room actions | Enterable interiors, but typically player-constructed or static | Minimal scripted rooms |
| **Transit & Vehicles** | **Live cutaway interiors** across bus, rail, metro, ferry, sedan, RV, and commercial airliner + airport terminals | Mostly off-map teleporting / rabbithole commutes | Macro vehicle agents; no interior passenger simulation | Rare or single-vehicle abstraction (no multi-modal scheduled network) | Walking only or teleport transitions |
| **Economy & Stock** | **Finite conserved physical custody** from farm/elevator/mill/warehouse to shop shelf and carried bag | Abstract household money; instant infinite item purchases | Aggregate statistical freight/demand flows | Strong local stockpile custody (less regional multi-town freight) | Usually absent or unconstrained text state |
| **Autonomy & Scale** | **Local deterministic utility + compiled commonsense axioms + SIMD needs ticks** (`1,050` agents captured live) | Deep focus on ~8–30 active residents | Thousands of simplified statistical commuters | ~10–200 pawns/colonists with priority queues | Typically 15–25 slow, cloud-LLM-driven agents |
| **Determinism & QA** | **Signed seeds, versioned generators, deterministic trace-replay & commonsense gates** | Closed consumer runtime; non-deterministic saves | Largely non-deterministic frame-coupled traffic | Varies; limited headless structural replay | Non-deterministic API outputs |
| **Runtime, Cost & Source** | **Open showcase source, 100% local native Rust + Bevy binary, zero API keys** | Proprietary closed-source commercial games | Proprietary closed-source commercial games | Proprietary (mostly C#/C++ single-game engines) | Recurring cloud LLM cost & high latency |

### What Makes the Architecture Distinct

1. **One continuous scale—from region atlas to kitchen fixture.** There is no split between an abstract "world map screen" and fake interior boxes: hydrology, parcel orientation, building floorplans, room furniture clearances, doors/stairs/lifts, and actor interactions all derive from the same signed generator contract.
2. **No transit rabbitholes.** Scheduled commutes preserve spatial continuity inside cutaway vehicles and stations—from walking to a sheltered bus stop in rain to boarding a bus, railcar, subway, ferry, or airport gate.
3. **Room-and-fixture-driven gameplay (not scripted dioramas).** Routine stages bind dynamically to fixture roles, access clearances, and site capabilities rather than hardcoded set-piece coordinates, so the same systems execute across newly generated seeds and building families.
4. **Conserved goods instead of decorative shelves.** Retail shelves, warehouse racks, receiving docks, factory workcells, delivery vans, and resident bags transfer finite quantities with persistent custody across save and reload.
5. **Fast, verifiable local intelligence.** Rather than relying on expensive, flaky remote LLM calls for moment-to-moment behavior, everyday plausibility (weather-appropriate clothing, room privacy, posture/fixture coherence, meal and purchase flow) is enforced locally with compiled hard/soft rules and verified offline via deduplicated trace replays.

---

## Start Playing

On Windows, install [Rust with rustup](https://rustup.rs/) (pinned by `rust-toolchain.toml` to `1.97.1`) and the Visual Studio C++ Build Tools with a Windows SDK. Run from Windows PowerShell (`5.1` or newer). `tools/dev.ps1` automatically checks `..\.toolchains\cargo` and falls back to `%USERPROFILE%\.cargo\bin` if `cargo` is not already on `PATH`.

```powershell
# Launch in a seeded regional town and jump directly to a working site
./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment
./tools/dev.ps1 -Action Sandbox -Seed 191 -Kit survey -Visit food-processing -Release

# Or run the sandbox binary directly via Cargo
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 42 --kit survey --visit hotel
```

Select a specific graphics adapter on multi-GPU machines:

```powershell
./tools/dev.ps1 -Action Sandbox -Seed 7021 -Kit survey -Visit apartment -Release -Adapter 'NVIDIA GeForce RTX 4090'
```

Profile a saved route in the live window without video recording:

```powershell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/sandbox/region-42.json --kit survey --observe-route <itinerary.json> --profile-route --capture local/evidence/profile
```

| Action | Controls |
| --- | --- |
| Move or route to a nearby tile | **WASD** or right-click |
| Interact or inspect | **E** or **I** |
| Take or return supplies | **T** or **R** |
| Change floor at a landing | **PgUp** or **PgDn** |
| Rotate room camera (where supported) | **Q** |
| Zoom | Mouse wheel or **M** |
| Save, reload, or capture | **F5**, **F9**, or **F12** |

Regional saves go in `local/sandbox/region-<seed>.json`. Reopen a saved region with `./tools/dev.ps1 -Action Sandbox -Seed 7021 -Resume`.

---

## World Engine

| Component | Responsibility |
| --- | --- |
| `crates/worldgen` | Regional atlas, hydrology and climate, road/transit networks, grid and authoritative non-grid building compilers, megaprojects, furnishing, micro-interiors, and ecology |
| `crates/sandbox_world` | Chunk residency, conserved stocks, inhabitants, 24-hour routines, compiled commonsense evaluator, SIMD needs tick, freight/transit simulation, durable edits, and versioned saves |
| `crates/bevy_client` | Cutaway Bevy `0.20.1` renderer, camera/orbit and input, visual kit loading, audio, route observation/profiling, and offscreen capture |
| `crates/art_baker` | Procedural texture and asset baking utilities |
| `assets/kits` | `coastal` and `survey` visual kits, BC7/BC5 KTX2 and PNG textures, glTF/GLB props, cutaway vehicles, LODs, and shared fixture dimensions |
| `assets/shaders` | WESL shaders for terrain soil blending, cutaway interior visibility, residents, and PBR materials |
| `crates/compat_core`, `java_compat`, `pz_formats`, `diff_runner` | Historical R0–R3 compatibility and differential format crates (archived notes in [CHANGELOG.md](docs/CHANGELOG.md)) |

Further architecture & milestone docs: [Execution plan](docs/EXEC_PLAN.md) · [Changelog](docs/CHANGELOG.md) · [Building generation](docs/building-generation.md) · [Building implementation plan](docs/building-implementation-plan.md) · [Terrain and climate plan](docs/terrain-climate-plan.md) · [Asset kits](assets/kits/) · [Inhabited-world survey](docs/evidence/inhabited-worlds.md) · [River street ends](docs/evidence/river-street-ends-v215.md) · [Working neighborhoods](docs/evidence/working-neighborhoods.md) · [Coach-subway interchanges](docs/evidence/coach-subway-interchanges-v183.md) · [Ordinary shop sales](docs/evidence/ordinary-shop-sales-v203.md)

---

## Development & Verification

```powershell
# Format check, warning-denying Clippy, and debug workspace tests
./tools/dev.ps1 -Action Verify

# Release-mode workspace tests
cargo test --workspace --release --locked

# Asset fixture catalog validation
python tools/art_pipeline/check_fixture_catalog.py
```

`Verify` runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` (pass `-Release` to run workspace tests in release mode).

---

## License

Copyright © 2026 Yang Peng (ForTe13X) — **All rights reserved** (source-available public showcase for personal evaluation and study). See [LICENSE](LICENSE) for full terms and third-party asset exceptions.
