# Road-served livestock barns, v160

Retained feed mills can supply a compact or county grow–finish barn over existing county pavement. Each site fits a separate staff approach and one-way truck loop. Feed stops alongside a side receiving door and moves into an enclosed store. The middle aisle gives each pen its own gated access. At the rear, a separate gate and door lead through the handling area to the load-out apron.

## Facility and assets

The University of Illinois description of grown-pig housing pairs individual pen feeders and drinkers with partly solid and partly slatted floors. Midwest Plan Service sheet 72675 shows alternatives for a central working alley, pen-specific feed and water points and a loading chute. The filed Illinois Kingston plans put long, separately serviced finishing sheds along a real rural road. These precedents inform the zoning and finish choices. The generated families fit their own county sites. [Illinois pen equipment](https://origin.nutrition.ansci.illinois.edu/research-facilities) · [Midwest Plan Service, sheet 2](https://www.ag.ndsu.edu/aben-plans/mw72675.pdf#page=2) · [Illinois site and section, pp. 11–12](https://pcb.illinois.gov/documents/dsweb/Get/Document-71450/PCB%2011-46%2C021511%20AgncyRcmdAprvl%20aprnc%20VH.pdf#page=11)

| Family | Barn footprint | Eave | Pens | Hogs per pen | Hopper capacity |
| --- | --- | ---: | ---: | ---: | ---: |
| Compact | 17 × 32 m | 4 m | 4 | 4 | 64 |
| County | 19 × 52 m | 5 m | 8 | 6 | 112 |

Seven original GLBs provide the two hog coats, hopper, auger, trough, drinker, and repeating roof and siding finishes. The shell and cutaway share the signed building bounds. Individual gates and rails follow the actual collision cells. The cutaway shows the pens through the open rails, including when a gate is shut. The darker slatted strips use the wet side of each pen. The work lights mount to cross-trusses at wall-to-wall spans. The trough and cup align with the lowered head poses from their adjacent signed tiles.

## Finite feed and animal movement

A trailer withdraws feed from actual mill packout and reserves space at the barn. The mill keeps three units available for player pickup before automatic dispatch. The same trailer unloads and exits along the signed yard route. Barn storage uses the ordinary take and return controls. The pens consume one normalized unit per served interval, and the save retains actual deliveries, rations and hunger. A dry hopper stalls service. A hog follows its own signed track, interpolates a one-tile step, and changes among waiting, walking, feeding, drinking and rest. The current chain reaches pen consumption. The rear handling bay supports a walk-through to the apron.

The five-seed census fitted 40 barns, with 22 compact and 18 county sites. It verified 232 pens, 1,216 separate herd tracks, 29,752 projected and streamed floor cells, and 3,374 retained county-road cells. The authored truck cleared fixed geometry and staff routes at all 12,227 sampled positions and intermediate turning angles. Both geometry tests passed. The saved-feed integration test passed, including loaded and returning trailers, destination reservations, starvation and finite depletion, normal inventory transfers, and equality of batched and stepped saves. The version-pinned v159 stock test passed too. [Measured floor plans](../../local/verification/livestock-farms-v160/fitted-livestock-barn-plans.png) · [Geometry census](../../local/verification/livestock-farms-v160/geometry-census.log)

Run `sandbox --seed 83557 --visit livestock-farm`. Use `T` and `R` at the hopper's working side when feed is in stock.

## Native gameplay and replay

The 44.867-second, 1440 × 900 gameplay recording follows 19 stops across four visits on seed 83557. The county truck arrives with three units and leaves after the barn receives them. In the compact barn, three hogs feed and one drinks at the same observed stop. At the hopper on a separate visit, the player takes one of the three delivered units and the pens consume the other two. The final chapter walks through the rear gate and door onto the apron. A fresh seed-42 visit saves and reloads the barn arrival. The four recorded visits, fresh visit, and archive replay all used the docked RTX 4090 with DirectX 12, peaked at 39.93 °C and produced no new hardware or display alerts. [Native gameplay with audio](../../local/verification/livestock-farms-v160/gameplay-release/illinois-livestock-barns-gameplay.mp4) · [Custody receipt](../../local/verification/livestock-farms-v160/custody-receipt.json) · [Fresh visit receipt](../../local/verification/livestock-farms-v160/fresh-visit-42/receipt.json)

The archived seed-42 v159 feed-mill visit replayed on the v160 executable with all 18 positions, four events, both saved JSON files, and all 264,000 decoded PCM samples matching. Of 165 raw frames, 26 matched exactly. Four stop images differed by zero, two, one, and one pixels, respectively, with a maximum channel difference of 21. Workspace formatting and Clippy passed. [Archive replay receipt](../../local/verification/livestock-farms-v160/archive-receipt.json) · [Executable hashes](../../local/verification/livestock-farms-v160/release-sha256.txt)
