# Road-served Illinois grain elevators, v158

Ordinary regional generation can pair a retained county-road farm with a crop strip and compact or county elevator. The farm retains its entrance. The compound gets separate inbound and outbound mouths, a scale on the incoming lane, a receiving station before the storage row, a tower over the bins, and a separate load-out fixture. The two walking approaches are signed through to their stands.

## Plans and equipment

The Chenoa permit exhibit establishes the sequence from road and scale to internal bins, transfer bridges and outbound circulation. The Seneca measured survey shows the relationship between dump shed, bins, headhouse, and overhead transfer. In the game, these become smaller road-served facilities. Dimensions and siting derive from the game’s existing county parcels and road grades. [Chenoa county drawings](https://mcleancountyil.gov/ArchiveCenter/ViewFile/Item/5966#page=4) · [Seneca measured survey](https://www.loc.gov/pictures/item/il0543/) · [Other Illinois facility plans](../illinois-facility-layouts.md)

| Fitted tier | Planted source strip | Silo group | Farm reserve | Silo buffer | Load-out |
| --- | --- | --- | ---: | ---: | ---: |
| Compact | 9 × 8 m | Two 6 m bins, 8 m eaves | 36 | 24 | 8 |
| County | 13 × 10 m | Three 8 m bins, 11 m eaves | 65 | 40 | 13 |

The fitter checks actual road contacts, grade, arable land, and competing land uses before placing equipment. The curved truck loop, staff approaches, equipment footprints, and source rows come from the same signed plan. Original modeled equipment includes corrugated bins, an elevator leg and headhouse, a receiving console, a load-out hopper and sample deck, a scale, and a short bulk truck. The load-out stock uses its measured deck. Six GLBs rebuild from the two scripts in `tools/art_pipeline`.

The five-seed survey ran on seeds 42, 83557, 731, 170219, and 20261117. Each fitted 12 sites and all four headings. Across 27 compact and 33 county sites, the survey checked 38,190 three-metre clearance samples, cardinal route continuity, at most 1 m of grade change per signed step, retained road contacts, and both work stands. The authored 2.335 × 5.798 m truck envelope was also checked at 14,201 positions and turn angles. It cleared the staff paths and solid fixtures, with body overhang over clear shoulders at some bends. The 2.96 × 6.96 m scale deck fits the three-by-seven signed road cells. The two native routes use the signed compact site on seed 42 and the signed county site on seed 83557.

## Saved material flow

The farm starts with a finite corn reserve. A truck carries up to four units, reaches the elevator through the retained road contact, advances along the signed route, and unloads against reserved capacity. It stays on that route until it exits. One unit moves from storage to load-out every four world ticks when there is room. The regular inventory takes and returns corn at that fixture. If storage and load-out are full, dispatch waits. After a player clears one slot, stock can move and free room for another shipment.

The silo buffer represents the combined bin group. The truck occupies a signed position while on site. Transit from the farm to the entrance uses the existing endpoint time estimate. The scale is part of the layout and the truck crosses it. The receiving model marks the operator station beside the lane. A separate drive-over pit, weighing controls, individual bin levels, seasonal harvest, and a feed-mill receiver remain to be modeled. [Illinois industrial sequence](../illinois-industrial-supply-chains.md#implementation-and-verification-sequence)

Run `sandbox --seed 42 --visit grain-elevator` to enter the nearest signed elevator on a fresh game. At the load-out’s signed stand, use the normal take and return controls (`T` and `R`) once grain is available.

## Native evidence and controls

The 57.9-second gameplay recording joins three continuous native clips with the captured audio. The county yard shows the truck entering onto the scale and depositing four units. The outbound clip starts from a saved empty return and shows that truck clearing the road mouth before the next dispatch. The compact clip follows the crop rows and staff route to an actual take action. The fixture goes from eight units to seven and the player carries one. [Gameplay recording](../../local/verification/grain-elevator-v158/gameplay/illinois-grain-elevators-gameplay.mp4) · [Fitted site plans](../../local/verification/grain-elevator-v158/fitted-grain-plans.png) · [Compact take checkpoint](../../local/verification/grain-elevator-v158/compact-42/v158/repeat/frames/stop-sample-deck.save.json)

The final binary ran the three gameplay clips, an archived v157 workshop walk, and a fresh `--seed 42 --visit grain-elevator` launch on the RTX 4090 with DX12. All five runs retained the same system boot and recorded no new hardware or display errors. The highest observed GPU temperature was 39.76 °C. Fresh entry reached the compact elevator entrance on seed 42 and round-tripped its save. [Fresh entry](../../local/verification/grain-elevator-v158/fresh-visit-42/receipt.json) · [County GPU receipt](../../local/verification/grain-elevator-v158/elevator-83557/v158/repeat/driver-receipt.json)

The v157 archive replay matched all 73 signed positions, 14 events, the input and terminal save bytes, and 731,200 decoded mono audio samples. Raw visuals matched on 213 of 457 frames. Each signed still had zero to two changed pixels. Both v158 routes also matched their initial recordings byte-for-byte in route events and terminal saves after the corn and conveyor renderer changes. [Archive comparison](../../local/verification/grain-elevator-v158/archive-receipt.json)

The focused worldgen tests cover loop corners in all four orientations, signed widths, intact farms and older road mouths. The stock test checks unit conservation, capacity stalls, inventory transfers, invalid saves, and equal batched and stepped advancement. Save bytes match on restoration during loaded inbound and empty outbound phases. Workspace Clippy passed with all targets and warnings denied.
