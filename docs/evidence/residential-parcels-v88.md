# Residential parcels fitted to the street in v88

The ordinary tract builder previously reserved two 23 × 40 m rectangles for compact houses on each residential block. It now fits both sides of a shared property line in the existing street frame. The same road mouth, block extent, public crossing, capacities, shell families and donor assignments supply the inputs. The two sides use a stable street address to rank eligible seams. The ranking balances the requested width split with threshold displacement. A one-metre open strip remains between the lots.

The fit measures every signed storey and reserves a three-metre-wide approach from the sidewalk to each door. The two-metre side setbacks apply to the whole fitted envelope. Each existing house can move along the street by up to three metres to fit. Rear depth follows the actual shell and a yard allowance based on settlement type. The pair commits after the full rooms and their stair landings remain reachable. The existing pair remains available when a candidate fails. The renderer projects one metre of concrete walking surface, aggregate shoulders and panel joints within the signed approach. It adds no solid objects to the route. [Parcel fitter](../../crates/worldgen/src/regional/tract/site/homes.rs) · [Street projection](../../crates/bevy_client/src/assembly_view/tract.rs)

## Installed reference observations

The installed distribution's 2,973 single-kitchen outlines have a median projected façade width and road-edge-to-outline distance of nine tiles. The 1,850 sampled disjoint pairs on the same side have a median center spacing of 18 and projected clear gap of nine. These are geometry and road distances. A smaller packed-map sample supplied 32 direct exterior doorway strips. Twenty-nine contain stone or tile and 23 have natural ground next to the mapped road edge. The independently authored Bevy walk uses the existing concrete and aggregate scans to express that change in surface from street to home. [Private source, sample definitions, and measurements](../../local/reports/residential-fit88/reference/README.md)

## Generated fit

The integration test compares 142 homes across three seeded worlds and all cardinal directions. Widths span 18–28 m and depths 21–40 m. Thirty-eight thresholds move while 104 retain their old address. Every emitted storey stays within its parcel, and the actual approach joins the sidewalk.

A separate five-seed census tests 36 tracts, 214 homes, 108 upper floors and 3,933 owned walk cells. Fifty-five doors move and all 154 donor links match. All 36 parks preserve their gates, ground surfaces, canopy and pavilion. Fifteen refresh at least one residential frontage, and the published doors stay connected. Published tract compounds and ordinary HighStreet addresses remain the same. The existing neighborhood selection uses house geometry and addresses downstream. Four neighborhood shop addresses are replaced and the residential parking count moves from 39 to 38. The reference census records those effects separately. [Private fit, downstream, and chunk index receipts](../../local/reports/residential-fit88/constraints)

The candidate shapes remain the existing compact house families. The next admission stage can choose mixed uses, service yards, and larger buildings on compatible parcels and explicitly reserve parking before fixing the door position. [District admission criteria](../blender-pcg-study.md#district-admission-and-parcel-fit)

## Native play and saves

The same Bevy executable ran both generators on the RTX 4090 using DX12. Each visit starts on public pavement, enters two ordinary houses, opens four doors and climbs the second home's stairs into its upper bedroom. A separate Sandbox replay verifies every signed player position and door event in the game captures. [Matched in-game frames](../../local/evidence/residential-fit88/matched-residential-parcels.jpg) · [Native comparison](../../local/evidence/residential-fit88/native-comparison.json)

| Seed | Fit | Native result |
| --- | --- | --- |
| 99173 | Frontages change from 23 + 23 m to 18 + 28 m. The two doors stay in place. | 77 movement links. The signed positions, terminal save bytes after generator-version normalization, and all 748,800 decoded PCM samples match. [Walk](../../local/evidence/residential-fit88/seed-99173/v88/visit.mp4) |
| 42 | The second door moves one metre along the street. | Both walks use 63 links. The new route reaches a different signed upper bedroom square and produces a different audio trace. A fresh Bevy process restores the actual captured v88 upstairs position and both grade and upper door states. Inhabitant state and tick phase differ during the fresh run. [Walk](../../local/evidence/residential-fit88/seed-42/v88/visit.mp4) · [Cold reload receipt](../../local/evidence/residential-fit88/seed-42/cold-native/comparison.json) |

Workspace formatting and strict all-target Clippy passed. The workspace library suite passed 167 tests with one ignored. The focused regional fit passed its all-storey and public access checks. [Private verification logs](../../local/reports/residential-fit88)
