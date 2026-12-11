# Two beds and one reading light

![Compact and writing-table twin rooms in the Bevy player camera](twin-guest-rooms-v59.jpg)

A pair of narrow beds changes how a small motel room works. In a four-by-five bedroom, the lamp and drawers fit between the headboards, the two guests can reach different bed edges, and a visitor can still get to the bath. In the larger writing room the shared lamp sits on a table, with a separate drawer for personal goods and housekeeping. Both rooms appear in ordinary generated motor courts. [Fitting rules](../../crates/worldgen/src/furnishing/lodging/fit/twins.rs) · [Original beds, cabinets and fabrics](../../tools/art_pipeline/build_twin_rooms.py)

## From the installation to a room program

Among 48 upstairs bedrooms reached from outside in the installed game, 30 have one wide bed, 13 have two narrow beds, three have two wide beds and two mix widths. Six compact twins share the same 4 × 5 bedroom footprint as 17 rooms with one wide bed. All six put drawers and a lamp between the mattresses. A separate property has four pairs among eight 34-square bedrooms, with a lit table in the gap. The compact and writing programs in Bevy use these two furniture relationships. [Measurements from the packed rooms](../../local/reports/twin59/source/footprints.json)

Three native visits also tested what the objects do. The compact cabinet and the larger table reported surface heights of 34 and 28 in the installed renderer’s units. Both lamps reported that they are tabletop objects. Resting on either mattress in the compact room left the other one free. The compiled Java distinguishes selecting a piece of furniture, entering the sitting animation, and reporting that the player occupies it. These events appeared at different sampled ticks. [In-game recordings, timing and compiled Java](../../local/reports/twin59/source/README.md)

The Bevy generator makes the furniture choice at property scale, then searches eligible rooms for a legal arrangement. It fits two 1 × 2 mattresses in parallel, reserves a distinct usable edge for each and tests circulation to the shared support and bathroom before accepting the pair. The property’s wood, coverlet and lamp form a coherent set. Secondary details can include a painting, television, stocked shelf, ceramic vessel, water set or miniature tree. Which bed has been used determines which cover the renderer turns down. The four photographs above show rooms generated from seeds 191, 170219, 42 and 11282026 in reading order. [Registered floor census](../../crates/worldgen/examples/twin_guest_census.rs) · [Per-mattress projection](../../crates/bevy_client/src/assembly_view/dressing/twin_rooms.rs)

| Upstairs outdoor-access bedrooms | Installed | Bevy across seeds 42, 191 and 170219 |
| --- | ---: | ---: |
| Compact twin rooms among 4 × 5 bedrooms | 6 / 23 | 166 / 595 |
| Twin rooms in the larger writing cohort | 4 / 8, each bedroom 34 squares | 10 / 19, each bedroom 35 squares |
| All two-bed rooms | 18 / 48 | 181 / 692 |
| Narrow / wide mattresses | 28 / 38 | 352 / 521 |

All 176 requested parallel-pair fits succeeded in the three sampled regions. Five further rooms retained the earlier two-wide-bed arrangement. An obstructed compact-room regression exercises the single-wide-bed fallback. The 166 compact twins include 151 chairs, 66 televisions, 48 paintings and 45 bookshelves. They leave 10–15 bedroom tiles clear after furnishing, with a median of 13. All ten writing twins have a separate drawer, a chair and a television. [Seed 42](../../local/reports/twin59/generated/42.tsv) · [Seed 191](../../local/reports/twin59/generated/191.tsv) · [Seed 170219](../../local/reports/twin59/generated/170219.tsv)

## Overnight stay and ordinary player rest

Two guests can sleep simultaneously with different bed assignments. Each used mattress creates its own linen job. At the compact roadside property, the attendant delivered at ticks 68 and 151. At the larger property the stockroom ran out after the first delivery. A visitor carried a spare from the upper staging shelf down to the grade stockroom at tick 135. The attendant picked it up at 137 and delivered it at 197. At the town collector-road property the two handoffs occurred at ticks 65 and 141. The service checks replay 24 ticks from a save made while the linen is in transit. [Roadside stay](../../local/evidence/twin59/final/visits/42/report.json) · [Writing-room shortage](../../local/evidence/twin59/final/visits/170219/report.json) · [Town stay](../../local/evidence/twin59/final/visits/collector/report.json)

The player can press **J** beside a free guest bed or right-click an adjacent mattress tile to select it. The player sits on that edge facing the aisle. Press **J** again to stand, or step onto a clear adjacent square. While the player sits, resident and linen jobs respect the specific mattress reservation. A seated save retains the bed, floor, occupied tile and original approach. Cold loading reconstructs the pose. The Bevy simulation reserves a bed on accepting input; the installed Java reports occupancy after its idle animation begins. [Player interaction and save validation](../../crates/sandbox_world/src/player_bed.rs) · [Archived v58 save replay](../../local/evidence/twin59/service-probe/v58-replay.json)

The 16.2-second split-screen film pairs ordinary Rest actions on each compact mattress, then on one bed in the writing room. The default soundtrack puts the installed game on the left and Bevy on the right. Two alternate tracks preserve each game’s decoded audio separately. The comparison shows how the headboard on the second Bevy bed hides some of the player’s legs from the standard camera. The installed compact room also has a second lamp and a run of counters along the opposite wall. [Side-by-side film](../../local/evidence/twin59/comparison/twin-comparison.mp4) · [Matched stills](../../local/evidence/twin59/comparison/twin-comparison.jpg) · [Input cuts and audio checks](../../local/evidence/twin59/comparison/manifest.json)

Three Bevy street visits walked through a compact roadside property, a larger writing court and a town motel. They recorded 83, 161 and 139 signed player positions respectively. Separate daytime walks exercised both beds after service. In two independent seed-42 runs all 20 generated JSON files, both seated saves and all 403,200 decoded audio samples matched. Of 252 raw framebuffer images, 68 were byte-identical. Nineteen decoded movie frames and one of nine native stills matched exactly. Across the nine native stills, only 21 out of 11,664,000 pixel comparisons differed. Mean decoded full-frame SSIM was 0.993948. This measures repeatability within the Bevy client. [Compact roadside](../../local/evidence/twin59/final/films/42/visit.mp4) · [Writing court](../../local/evidence/twin59/final/films/170219/visit.mp4) · [Town collector road](../../local/evidence/twin59/final/films/collector/visit.mp4) · [Repeat and cold-load report](../../local/evidence/twin59/repeat/report.json)

## The street around the room

The closest measured town setting among the generated compact twins has a shop 13.342 tiles from the motel and ten other buildings within 50 tiles. The ordinary player route starts on its collector road and goes up the public exterior stair. The dense installed example has 15 nearby buildings and a 66-square gallery; the generated town example has a 34-square gallery. The sparse installed setting has one neighbor within both 50 and 150 tiles and a 118-square gallery. The closest generated sparse twin site has one and four neighbors at those distances and a 42-square walk. [Three-seed district census and distance conventions](../../local/reports/twin59/district/README.md)

| Measured setting | Road gap | Parking gap | Neighbor buildings within 50 / 150 tiles |
| --- | ---: | ---: | ---: |
| Installed dense compact court | 3.598 | 2 | 15 / 65 |
| Generated town twin court | 5 | 3 | 10 / 48 |
| Installed sparse writing court | 30 | 3 | 1 / 1 |
| Generated sparse twin court | 34.132 | 3 | 1 / 4 |

Every one of the 151 generated gallery sites places its nearest stall three tiles from the building. Across the eight installed gallery properties, mapped parking-zone clearances were 1, 2, 2, 2, 2, 3, 3 and 10 tiles. Next fit parking and the exterior walk together with the parcel’s road exposure and the neighboring grade footprints. Check sites with close parking and dense neighbors separately from the isolated extended court. The two measurements use actual stall tiles in Bevy and mapped parking polygons in the installation. [Installed road and parking observations](../../local/reports/gallery58/source/dressing.json)

## Play the rooms

Generate a room visit, then load a normal interactive checkpoint or film the daytime route with the in-game recorder. The writing-room comparison uses seed 170219 with the argument `writing`. To visit the measured collector-road property, append `87036 -265405` to the first command.

```powershell
cargo run --release --locked -p sandbox_world --example twin_room_visit -- local/twin59/court 42 drawers
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/twin59/court/daytime.json --kit survey
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/twin59/court/daytime.json --observe-route local/twin59/court/daytime-route.json --kit survey --hide-hud --capture-fixed --record-fps 15 --record local/twin59/rest.mp4 --capture local/twin59/rest-frames
```
