# Prairie Post branches, v185

## Illinois reference and room plan

The 1933 Chicago World's Fair post-office blueprint records clerk windows, sorting units, and a dispatching section. The Illinois record of the Des Plaines post office documents a terrazzo lobby, a separate workroom, and a loading dock. Prairie Post adapts those relationships into an original single-storey layout with a public lobby, an intake counter, and a signed staff route to sorting and dispatch. The numbered parcel lockers use the modern public-service role described by USPS. [Smithsonian post-office blueprint](https://www.si.edu/es/object/united-states-post-office-blueprint-chicago-worlds-fair%3Anpm_0.052985.513.22) · [Illinois record for Des Plaines](https://dnrhistoric.illinois.gov/content/dam/soi/en/web/dnrhistoric/preserve/recordation/il-habs-ck-2024-1.pdf#page=9) · [USPS service descriptions](https://www.usps.com/locator/glossary.htm)

The generator can fit an available civic shell or search existing subdivisions for qualifying, road-served frontage. The infill recipes use 11 × 9 m for Local and 14 × 12 m for District. They search parcels with an existing roadside sidewalk, test dry and level occupancy under the shell and walk, and keep established parcels, roads, and tree envelopes clear. A three-metre public walk can narrow to one metre through a retained planted verge. A side access is fitted only where a separate staff route reaches the sidewalk. The lobby and staff floor have distinct material finishes. [Parcel fitting](../../crates/worldgen/src/regional/postal/sites.rs) · [Room and fixture geometry](../../crates/worldgen/src/regional/postal/program.rs)

## Fixture kit and parcel state

Six original modular models cover the intake counter and scale, numbered lockers, the sorting bench and pigeonholes, the dispatch rack, the addressed parcel, and the entrance plaque. The asset script creates the cabinets, sheet metal, wood grain, paper and print. Fixtures face real interaction cells, with measured contact surfaces for the parcel on the counter, bench and rack. The counter shows one representative parcel when intake has stock. The remaining count is available at the counter. [Asset builder](../../tools/art_pipeline/build_postal185.py) · [Native fixtures and state projection](../../crates/bevy_client/src/assembly_view/postal.rs)

From a generated branch, use the service counter to take a numbered parcel, leave it on the sorting bench, collect it after three simulation ticks, and put it on the dispatch rack. The save records the branch, the parcel's serial, and the current custody. The public lockers have an inspection interaction. This implements player-operated handling within a branch. Deliveries between branches and an NPC postal schedule are future work. [Simulation and save rules](../../crates/sandbox_world/src/postal.rs)

Start a playable visit with `sandbox --region --visit postal --seed 42`. Walk from the sidewalk to the entrance and use E at each signed fixture contact.

## Generated-site checks

| Seed | Branch | Door (world x, y) | Shell (m) | Public walk (m) | Staff walk (m) |
| ---: | --- | --- | --- | ---: | ---: |
| 42 | Local | 76560, -232380 | 11 × 9 | 9 | 17 |
| 42 | District | -67804, -160123 | 14 × 12 | 9 | 17 |
| 731 | Local | 113007, -290248 | 11 × 9 | 9 | 16 |
| 731 | District | 65646, -223788 | 14 × 12 | 9 | 17 |

The four positive sites have one distinct and reachable approach for each fixture. The public routes remain on their side of the internal staff threshold. Each new shell and walk fits its reserved parcel, and the previous parcels match their v184 plans. Seed 13781 generated no branch. Its only clear Local footprint in the surveyed districts had a blocked straight approach at the retained verge. The fit currently leaves that frontage alone.

## Native gameplay

The District visit on seed 42 and Local visit on seed 731 walk from the public sidewalk to the lockers and through the complete intake, sort, collection, and dispatch sequence. Both leave by their fitted staff doors. The captures show the parcel on the counter, in the player's hands, on the bench, and on the outgoing rack. Each action checkpoint checks the exact serialized state after restoring it. The Local visit also exercises the staff route that originally stalled when the generic staffing system treated a postal fixture as a catering station.

The gameplay recorder captured 405 District frames and 387 Local frames at 1440 × 900 and 15 fps with in-game audio. Both runs used the RTX 4090 through DX12. The guarded runs completed on the same Windows boot and recorded no new hardware or display events. The workspace passed formatting and strict Clippy checks.

A third recording started a fresh game process from the exact District bench checkpoint at tick 21. The original checkpoint and the staged input had the same SHA-256. The parcel became ready at tick 24, and the player dispatched that same serial at tick 25, matching the uninterrupted branch visit. The cold chapter contains 70 native frames with audio, using the same executable and renderer.
