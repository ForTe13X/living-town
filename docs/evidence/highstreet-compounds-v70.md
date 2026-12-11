# HighStreet shops, receiving and flats

Generator 70 fits a produce cooperative, a stationery and repair shop and two private flats on an ordinary HighStreet block. The street keeps the original shop address. Each shop has a public door and a rear receiving door. The flats have their own entrance and stair. The fit reserves parking, outdoor walks and furniture access before placing the finishes and stock.

![In-game views of the HighStreet entrances, shops, stock and upstairs homes](highstreet-compounds-v70.jpg)

## Zoning and fit

- Admission starts with an operating shop and its adjacent court on the same HighStreet block. The planner checks the actual curb and sidewalk, height continuity, dry ground, the objective address, adopted facilities, neighboring footprint ownership and parking. The two addresses must fit inside the combined frontage and required rear depth. A sampled demand rule governs admission in smaller settlements. [HighStreet admission](../../crates/worldgen/src/regional/tract/compound/highstreet.rs) · [Parking](../../crates/worldgen/src/regional/parking.rs)
- The fitter signs each shop, the lobby, each flat level and their fixture positions. A deeper grade setback can shorten the +2 bath unless the inner partition moves with it. A regional test site at `(-112510, 296232)` exercises the deeper partition and reaches both bath and bed. [Compound storeys](../../crates/worldgen/src/regional/tract/compound/plans.rs) · [Geometry tests](..\..\crates\worldgen\tests\regional\tract_compound.rs)
- Sales furniture fits after the doors and baseline fixtures. Each display must retain two continuous sales lanes, an approach and access to every previously reachable open tile except the new footprint. The wall-backed stationery pier raises the focus in a deeper room. A low bench with a vise and visible tools keeps a different room open. The produce island keeps the sightline over its two stock decks. [Display fitter](../../crates/worldgen/src/regional/tract/compound/displays.rs)
- The three new fixtures have original Blender geometry. Green painted timber, birch and slate display faces, and a golden wood worktop with a bolted vise distinguish the shop programs. The render geometry and animation contacts share the seven declared stock supports. Apples, books, pencils and hand tools are rendered from finite stock on those supports. The covered landing uses a brick finish, the public approach follows the sidewalk in concrete, and the rear work apron uses a darker concrete finish. [Model authoring](../../tools/art_pipeline/build_highstreet_displays.py) · [Baking and support checks](../../local/reports/highstreet70/art/asset-receipt.json) · [In-game finish and contact placement](../../crates/bevy_client/src/assembly_view/tract_trade.rs)

## Sites and measured frontage

| Seed | Inward direction | Produce entrance | Private entrance | Stationery entrance | Covered ground | Receiving apron | Stationery display |
| --- | --- | --- | --- | --- | ---: | ---: | --- |
| 42 | North | (63109, −212306) | (63114, −212303) | (63120, −212307) | 21 tiles | 95 tiles | Tall pier with notebooks, pencils and papers |
| 99173 | South | (63581, −209142) | (63575, −209145) | (63569, −209140) | 21 tiles | 100 tiles | Low bench with cloth, nails and wrenches |

Across the two generated sites the road-edge tile is four rows from the lobby threshold, seven from produce and eight or nine from stationery. The rear lane is 60 tiles, and there are two addressed parking bays at each site. The row distance provides one comparison to the installed Rosewood street measurements, which read 5.5 tiles for its shallower thresholds and 12.5 for the café. The installed forecourt is 56 open-air tiles with four table groups. This program uses a smaller covered landing with a working side lane. [Seed 42 tile export](../../local/evidence/highstreet70/exports/matched/report.json) · [Seed 99173 tile export](../../local/evidence/highstreet70/exports/holdout/report.json) · [Installed forecourt and threshold measurements](../../local/reports/frontage67/forecourt/source-court.json)

## Native walks and cold loads

Both native visits completed 43 stops, seven grade doorway crossings and two stair flights. On each seed the player took an apple from the island and returned it. An independent notebook moved from stationery receiving to its sales counter. The entire produce inventory returned to its original counts. A new game process restored the +2 position and the signed fixture deltas on each seed. Bevy reported the RTX 4090 as its DirectX 12 adapter for both routes and cold loads. The films contain 1,425 and 1,388 frames at 1,440 × 900, with lossless ALAC sound. [Seed 42 film](../../local/evidence/highstreet70/matched-final/visit.mp4) · [Seed 42 proof](../../local/evidence/highstreet70/matched-final/compound-proof.json) · [Seed 99173 film](../../local/evidence/highstreet70/holdout-final/visit.mp4) · [Seed 99173 proof](../../local/evidence/highstreet70/holdout-final/compound-proof.json)

Both routes ran before and after the paving change. Signed walks, all checkpoint saves and 2,280,000 / 2,220,800 decoded audio samples matched byte for byte. The changed paving altered the rendered frames. [Seed 42 comparison](../../local/reports/highstreet70/matched-paving-replay.json) · [Seed 99173 comparison](../../local/reports/highstreet70/holdout-paving-replay.json)

The same build replayed the v69 development compound on the RTX 4090. Its signed route, every checkpoint save and all 2,136,000 decoded audio samples matched the archived recording. Of 1,335 raw frames, 765 matched exactly. Of 39 milestone stills, 19 matched exactly and the largest difference affected 10 pixels. The v69 development and holdout exports also reproduced all eight JSON files byte for byte. [Archived native replay](../../local/reports/highstreet70/v69-native-replay.json) · [Export hashes](../../local/reports/highstreet70/v69-post-stock-sha256.json)

The workspace sweep ran 106 harnesses on the first integrated revision. It recorded 532 passing tests, eight ignored and two failures. The park assertion still expected its pre-v69 door addresses. The storey assertion assumed upper floors always have a wall above the entrance and checked the second flight against ground-floor furniture. The corrected checks require reachable park doors, actual floor support and a clear run on the stair's own storey. All five pottery tests and eight storey tests passed on rerun. The final neighborhood park, regional parking and compound tests passed, along with formatting and strict workspace Clippy. [Workspace sweep](../../local/reports/highstreet70/workspace/95a6875/report.json) · [Pottery tests](../../local/reports/highstreet70/pottery-final.log) · [Storey tests](../../local/reports/highstreet70/storey-retest.log) · [Final geometry and parking checks](../../local/reports/highstreet70/layout-final.log) · [Strict Clippy](../../local/reports/highstreet70/clippy-final.log)

The camera shows the shelf heights, operating sides and clear central aisles. At the north-facing site the near-side building can hide parts of the storefront at normal zoom. The covered area also stays darker than the sidewalk. The next frontage comparison should measure pedestrian-facing detail, sightlines between street and storefront, and how much furnished floor the player can see from the door.

## Run a visit

From the repository root in PowerShell, generate a regional checkpoint and an ordinary input route. For a different qualifying frontage, supply its address after `--highstreet`, or omit the address to use the first eligible shop pair.

```powershell
cargo run --release -p sandbox_world --example tract_compound_visit -- local/visits/highstreet70 42 --highstreet 63109,-212306
$env:WGPU_ADAPTER_NAME = 'NVIDIA GeForce RTX 4090'
$env:WGPU_BACKEND = 'dx12'
$env:RUST_LOG = 'warn,bevy_render::renderer=info'
cargo run --release -p bevy_client --bin sandbox -- --region --resume --kit survey --hide-hud --save local/visits/highstreet70/curb-start.json --observe-route local/visits/highstreet70/route.json --capture-fixed --record-fps 15 --capture local/visits/highstreet70/frames --record local/visits/highstreet70/visit.mp4
```
