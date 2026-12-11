# Fitting apartments into a measured street block

On seed 42, one 6,138 m² face of metro district 156 contained three homes and one service building. Their ground footprints covered 586 m², or 9.55% of the land inside the road edges. The adjacent streets and the original entrances already worked. The v23 experiment uses the remaining frontage for two apartment buildings and a public path between sidewalks. In the first fit the six buildings covered 1,990 m², or 32.42%. The outer road circuit and the size of the block stayed fixed. [Earlier plate and native route](urban-blocks.md#walk-the-block-in-bevy) · [Site fitter](../../crates/worldgen/src/regional/urban_link/density.rs)

The measurement target comes from the installed Muldraugh map. Among 122 road faces with at least 25% grade coverage, the median was seven buildings. Of 527 uniquely matched residential buildings with a bedroom label, 432 had at least one upper level. In the 212 middle-coverage faces the median was ten buildings, with upstairs labels in 473 of 1,439 such homes. Simply adding more detached entrances misses this distinction. Our fitter chooses eligible medium blocks, fits more than one occupied storey behind a shared entrance, and gives each flat a persistent private door. The selection thresholds, programs and geometry are original. [Source cohort definitions and results](urban-blocks.md#what-the-shipped-streets-actually-enclose)

## What the first floor plan got wrong

The first fit reached the coverage target and each flat could be entered. Examining the plans revealed another problem. Most bedrooms and living rooms formed long strips. We measured each room's bounding aspect as its longer horizontal bounding-box side divided by its shorter side. Across three generated seeds, 34 of 35 bedrooms exceeded a 3:1 aspect. Only four of 11,373 labeled bedrooms did so in the shipped map. A bounding box is a rough measure for rooms with notches or alcoves, but this discrepancy is large enough to guide a change.

| Room | Shipped median area / bounding aspect | First generated apartment design | Revised apartment design |
| --- | ---: | ---: | ---: |
| Bedroom | 15 tiles² / 1.33 | 85 m² / 4.20 | 16 m² / 1.33 |
| Living | 29 tiles² / 1.20 | 95 m² / 4.00 | 20 m² / 1.33 |
| Kitchen | 21 tiles² / 1.25 | 10 m² / 2.50 | 16 m² / 1.25 |
| Bath | 6 tiles² / 1.33 | 10 m² / 2.50 | 6 m² / 1.50 |

The reference column includes all named rooms in the Muldraugh headers and pools building uses. The generated column measures connected same-use room components, excluding walls and doors, in the first eight new apartment buildings only. These measures allow a comparison of room proportions. Individual apartment boundaries cannot be recovered reliably from room labels alone. [Source room survey](../../tools/room_area_inventory.py) · [Room distributions by use](../../local/reports/room-area-with-aspect-v23.json) · [First generated plans](../../local/evidence/dense-frontage-first-v23.png) · [Generated room measurements](../../local/evidence/stack-room-areas-first-v23.csv)

## What changed inside the same buildings

**A worked partition.** Consider a flat 11 cells deep inside an accepted apartment shell. In local coordinates the fitter can put the cross-hall on row 4, 5 or 6. With the hall on row 5, the near and far banks each have four cells of usable room depth, with a separate wall and door row on each side of the hall. One bank starts with bedroom, bath and bedroom widths of 4, 2 and 4 cells. The other starts with living, kitchen and living widths of 6, 4 and 4. The address and floor influence which bank faces the entrance and how rooms are ordered. Shared walls cost one cell, and each room needs a usable approach from the hall. The same footprint can therefore produce different room areas, partitions and door positions while retaining the same public stair. These are rules of the Rust implementation. [Partition and door placement](../../crates/worldgen/src/district/housing/urban.rs)

The fitter handles a shallow flat differently. Below nine cells of depth, it lays out a two-cell-deep entry strip and a single row of rooms. Where a deeper room has enough depth for a dividing wall and at least two cells beyond it, the fitter can split off a second use. For example, a four-cell-wide sleeping bay with eight cells of available depth becomes a 4 × 4 bedroom, a one-cell wall with a door, and a 4 × 3 storage room. Room and door cells become the inputs to the collision, furnishing and save checks. This gives the generator a measurable response to a deeper site. [Compiled floor representation](../../crates/worldgen/src/storeys.rs) · [Behavioral checks](..\..\crates\worldgen\tests\regional\regional_urban_density.rs)

The revised fitter preserves the exterior approach, common stair, private entrances and unit budget. Within each flat it chooses a circulation layout, splits private space into bounded rooms, and distributes kitchen, bath, bedroom, living and supporting uses. Doors and furnishings are placed around the resulting paths. The room order varies by address and storey. Across the same 35 flats, this produces 64 bedroom components and 65 living components. None exceeds a 3:1 bounding aspect. For a remaining mismatch, the generated median living area is still 9 m² smaller than the shipped labeled-room median. [Private room fitter](../../crates/worldgen/src/district/housing/urban.rs) · [Per-room comparison](../../local/reports/stack-room-comparison-v23.json)

The flats contain 127–303 m² of private room cells, with a median of 158 m². Interior wall and door cells are excluded from those areas. The largest private circulation zone occupies 49 m². The present family covers spacious homes. Smaller affordable units and a distribution of household sizes remain distinct design targets.

Across the eight apartment buildings, the generator produced six distinct ground shells, eight distinct ground structural plans and ten distinct structural plans across ten upper floors. No building had identical ground and first-upper structural partitions. These counts compare exact occupied cells, walls, doors and floor openings after normalizing translation, quarter turns and reflection. They establish independent variation in these generated stacks. The higher-coverage group in the shipped study contains many repeated plans, so maximizing uniqueness across a whole neighborhood would be a poor calibration target. [Per-building signatures](../../local/reports/urban-stack-signatures-v23.txt) · [Canonical floor comparison](../../crates/worldgen/src/storeys.rs)

![Original metro block and two storeys of its new apartment building, including the marked independent unit entries](dense-frontage-v23.png)

Across seeds 42, 731 and 20261117, four of five medium districts activated an apartment frontage. Eight new apartment buildings moved 35 existing dwellings into independently entered flats. On the four upgraded faces, coverage reached 30.35–32.42%. Together with the existing lower-rise homes this yields 129 relocated dwellings across the study worlds. The three original holdouts stayed compact. Two additional seeds, 101 and 31459, produced four further medium faces with 27.41–33.24% coverage. These are intentional local changes in an Illinois-area world. Metropolitan land coverage remains a separate planning and implementation problem. [Metro land budget](urban-blocks.md#how-much-land-should-those-streets-occupy)

Of the 35 new flat doors, 16 are at grade, 16 on the first upper level and three on the second upper level. The eight new buildings occupy an additional 5,752 m² at grade across the four faces, with no change in street length or road-edge face dimensions. [Exact face and donor ledger](../../local/reports/urban-block-statistics-v23.csv)

| Seed | Additional area under buildings on receiving pixels | Net footprint after accounting for vacated homes | Net hard surface | Newly lost cropland or forest |
| --- | ---: | ---: | ---: | ---: |
| 42 | 2,729 m² | −680 m² | −464 m² | 0 m² |
| 731 | 1,512 m² | +253 m² | +358 m² | 0 m² |
| 20261117 | 1,511 m² | −248 m² | −136 m² | 0 m² |
| 101, held out | 1,403 m² | −71 m² | +38 m² | 0 m² |

In the matched survey, the v22 and v23 regional housing estimates and standard errors agree exactly within each of these four seeds. The exact accounting concerns the changed units and affected land. The regional totals remain stratified estimates. [Paired land census](../../local/evidence/dense-paired-land-final-v23.csv) · [Housing estimate and actual unit ledger](../../local/evidence/dense-paired-housing-final-v23.csv)

## Which building families should fill the region?

The 2020–2024 American Community Survey counts occupied and vacant Illinois housing units by the number of units in their structure. A six-flat building contributes six units to the 5–9 band. The generated comparison likewise counts declared dwelling entrances per building plan. Single attached and detached structures are combined for comparison. The statewide survey includes mobile homes and other units outside the generator's measured bands. It covers a different geography and period from the 2020 Illinois portion of the Chicago urban area. [Census table definitions](https://api.census.gov/data/2024/acs/acs5/groups/B25024.html) · [Official state estimates and replicates](https://www2.census.gov/programs-surveys/acs/replicate_estimates/2024/data/5-year/040/B25024.csv.zip)

| Number of units in a structure | Illinois housing units | Illinois share | v23 estimated share across three 144,000 km² worlds |
| --- | ---: | ---: | ---: |
| 1, attached or detached | 3,509,548 | 64.31% | 40.79–43.93% |
| 2 | 282,393 | 5.17% | 0% sampled or catalogued |
| 3–4 | 350,559 | 6.42% | 4.18–4.63% |
| 5–9 | 342,901 | 6.28% | **51.38–54.78%** |
| 10–19 | 216,797 | 3.97% | 0.25–0.34% |
| 20–49 | 201,311 | 3.69% | 0.007–0.035% |
| 50 or more | 428,553 | 7.85% | 0% sampled or catalogued |
| Mobile or other | 125,390 | 2.30% | Outside these generated building categories |

The statewide estimate totals 5,457,452 units with a published 90% margin of ±471. The 5–9-unit estimate has a margin of ±5,500. Generated ranges show seed variation across estimates from 144 sampled cells per settlement stratum plus exact catalogues. A zero observed count cannot exclude a rare structure outside the sample. About 80–82% of the generated 5–9-unit stock lies in the metro suburb and regional belt strata combined. The newly fitted stacks account for only a handful of units at that scale. The next regional change should assign a housing mix to those belts before choosing local buildings, check the implied budgets for single-unit buildings, duplexes and larger apartment buildings, and then reconcile the total. Increasing the frequency of this walk-up family across the whole region would worsen the measured imbalance. [Reproducible comparison](../../tools/housing_structure_stock.py) · [Counts and margins](../../local/reports/illinois-structure-stock-v23.json) · [Generated stratum estimates](../../local/evidence/urban-housing-stock-v23.csv)

At fixed generated housing totals, matching the statewide 5–9-unit share would reassign roughly **2.35–2.71 million dwellings per seed** to other structure sizes. This is a scale estimate for selecting engineering work. A duplex program needs two separately entered homes in one structure. A 50-unit building needs a floor plate and circulation core that can serve enough independently counted flats; increasing a roof's displayed height adds zero counted dwellings. Allow the region's urban centers, belts and countryside to realize different local mixes while reconciling them against the same regional budget.

## How to verify a fitted frontage

On seed 42 the Bevy player crosses 98 consecutive tile centers, covering 97 m between the two sidewalk endpoints. The full visit takes 415 walking steps across 20 chunk boundaries. The player opens six doors, visits a furnished living room in one four-flat building, climbs to a bedroom in the other, saves, reloads, then descends to the public sidewalk. Each selected flat blocks access until its own door opens. The other six flats stay closed throughout. Swapping the Survey kit for Coastal produced the same route, visited fixtures, door events and 637-byte upstairs checkpoint (SHA-256 `9bf1ce9f6e2a1ee24d0d852d3d2bf4ce3a4213a311cd51b9470d1684ab472697`). The 56.7-second silent recording contains 850 frames from Bevy's camera render target at 1440 × 900. All frames decoded successfully. [In-game walkthrough](../../local/evidence/dense-block-42-survey/walkthrough.mp4) · [Survey route report](../../local/evidence/dense-block-42-survey/dense-block-report.json) · [Coastal route report](../../local/evidence/dense-block-42-coastal/dense-block-report.json)

On the held-out seed 101, the player visits two flats in district 660, crosses 98 m between public sidewalks and walks 436 steps across 14 chunk boundaries. The 6,666 m² block has 1,919 m² of building footprint at grade. The report identifies each building, floor, fixture, door and returned sidewalk point. [Held-out route](../../local/evidence/dense-block-101-survey/dense-block-report.json) · [Upstairs after restoration](../../local/evidence/dense-block-101-survey/06-second-stack-restored-bedroom.png)

The first native run exposed a difference between floor geometry and dwelling membership. A flat's stored list contains room cells. Its internal doors occupy wall cells between two owned rooms. A route solver that accepts only members of the room list can reach the private entrance yet fail to enter a bedroom. The walkthrough now admits a door within a flat when the two opposite cells across its wall belong to that flat. Its test constructs the actual study district and checks both private routes. [Walkthrough and regression](../../crates/bevy_client/src/dense_block_demo.rs)

* Measure the whole face inside the public road edges, including sidewalks. Count the union of grade footprints, the homes with working doors, and their upper floors separately.
* At each building, walk the public entrance, shared hall and stair. Enter a ground-floor flat, then a private upper flat while the neighboring doors stay closed. Save inside, reload, and return through the public path. Repeat across a chunk boundary.
* Reconcile each new unit entrance (world x, y and storey) with one vacated existing home. In the housing estimate, include those old homes as an exact baseline catalogue, then measure the remaining stock with matched samples. For land cover, compare the union of the receiving sites and the newly vacated lots only. [Housing survey](../../crates/worldgen/examples/regional_density.rs) · [Land survey](../../crates/worldgen/examples/land_cover/tract.rs) · [Physical checks](..\..\crates\worldgen\tests\regional\regional_urban_density.rs)

## Path to a metropolitan district

1. **Choose a connected development area.** Begin with adjoining 1 km planning squares along an existing verified road. Persist their version, terrain masks, housing allocation and reserved open land. Record a traversable link between bank cells when a road crosses a river. Give those intervening water and wetland cells zero buildable area. The third study metro now has measured endpoints for this experiment. [Verified road connections](urban-blocks.md#revisiting-the-boundary-with-actual-road-crossings)
2. **Spend the housing budget on street faces.** Subdivide only where a local road can join an existing or neighboring district through a shared physical intersection. Enumerate street-enclosed faces, remove all road area, and reserve rights of way, greens and service lots. Choose a low, middle or high frontage-coverage program by district context. Estimate how many *independently entered dwellings* it can contain. If the capacity is insufficient, record the shortfall before admitting the site.
3. **Build addresses and floors together.** Use the street geometry to assign parcel frontage, then choose a compatible building use, shell, set of storeys and room program. Fit and validate usable floor cells, door clearances, stairs and furnishings in the same coordinate frame. Extend the present spacious apartment family with smaller flats and independently measured household-area distributions. Count both exact repeated plans and distinct partitions within the same shell.
4. **Make relocation independent of chunk loading order.** Reserve source dwelling IDs and destination unit IDs deterministically at district planning time. Resolve contested reservations by a stable order, reject a proposal that cannot pay for all its units, and publish the accepted ledger before projecting any chunk. The regional layer should retain compact site descriptions. Stream resolved interiors at the player, persist changes by stable IDs, and keep older generator versions available for old saves.
5. **Prove one continuous district before extrapolating.** Drive from an existing arterial through adjacent blocks, walk into at least two building families, return by another street, and recover the upstairs checkpoint under both kits. Census every face, dwelling, retained green and changed donor in that district. Repeat on the constrained seed and a held-out seed. Measure generation time, resident memory, chunk latency, and housing/land error as the district count grows. A cheap projected regional estimate and a physically connected full-scale metro are separate milestones.

## Reproduce the structural measurements

Run from the repository root with an existing `local/evidence` and `local/reports` directory. The walkthrough and Rust surveys run from the sandbox's own world data. The last two commands compare against the locally acquired map and the official B25024 state replicate file linked above.

```powershell
.\tools\dev.ps1 -Action DenseBlockDemo -Seed 42 -Kit survey -RecordVideo local/evidence/dense-block-42-survey/walkthrough.mp4
cargo run --release --locked -p worldgen --example urban_block_plate -- --dense 42 > local/evidence/urban-block-plate-v23.csv
py -3 tools/draw_urban_block.py local/evidence/urban-block-plate-v23.csv docs/evidence/dense-frontage-v23.png
cargo run --release --locked -p worldgen --example urban_block_plate -- --dense --room-areas > local/evidence/stack-room-areas-final-v23.csv
cargo run --release --locked -p worldgen --example regional_density -- --structure --dense-pair --cells 144 42 731 20261117 > local/evidence/urban-housing-stock-v23.csv
py -3 tools/room_area_inventory.py $map --generated-rooms local/evidence/stack-room-areas-final-v23.csv --output local/reports/stack-room-comparison-current.json
py -3 tools/housing_structure_stock.py local/reference/illinois-urban-2020/acs-2020-2024-b25024.zip local/evidence/urban-housing-stock-v23.csv --acs-end-year 2024 --version 23 --output local/reports/illinois-structure-stock-v23.json
```
