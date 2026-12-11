# Furnished courts and working interiors

![Generated bedrooms, a furnished home and a clerk's desk at the Bevy player camera](furnished-courts-v60.jpg)

A motel bedroom, a home and a public office use different arrangements. The bedroom can have a short counter run opposite the beds, with a ceramic service piece and room for drinks. The living room mounts a framed print near the seats and puts a small tree on a cabinet. The office groups its screen, keyboard, forms and task light on a workstation a clerk can reach. The objects shown here are original assets placed by the regional generator. A change to shelf or counter stock also changes what the player sees. [Cabinet placement](../../crates/worldgen/src/furnishing/lodging/fit/counters.rs) · [Original models and prints](../../tools/art_pipeline/build_service_court.py)

## From the installed rooms to the Bevy fit

Eight installed motels had 48 upstairs bedrooms with a verified door onto an outdoor gallery and a private bath. Eight of the bedrooms had named counter tiles. Four used one tile, two used two tiles, one used three and one used four. The compact town property had a two-tile run in one of its eight bedrooms. The isolated writing court used writing tables in its eight rooms. The native street walks toured both properties. A separate native visit to the two adjacent counters found two independently addressable containers of capacity 50, both empty, each with support height 36 in the installed renderer's units. The compiled Java separately looks up the object's surface height and its indexed inventory. [Packed room census, class observations and native recordings](../../local/reports/court60/source/README.md)

The generator chooses a cabinet program across a property, then fits each run against a continuous solid wall. It reserves an operating side for each bay and the routes already needed by beds, doors and household furniture. It prefers the longest legal run separated from the beds. The cabinets have doors or drawers, a common top and a decorative display at the end. Other bays leave their front edge available for removable items. Bottled tea and stoneware mugs are the educational world's own stocking choice. [Fitting code](../../crates/worldgen/src/furnishing/lodging/fit/counters.rs) · [Stock and inventory](../../crates/sandbox_world/src/stock.rs) · [Renderer](../../crates/bevy_client/src/assembly_view/dressing/court.rs)

## Two different streets

Each fitted property sits on a registered collector. Selection measures the distance between the entire grade interior footprint and the nearest road, the parking bays and other buildings. A pair of four-room wings sits above a real grade building. In town, each bedroom has 20 tiles and its bath eight. On the isolated court, carving a 2 × 3 bathroom out of a 5 × 8 bay gives 34 bedroom tiles. Both plans have an exterior stair with two lanes and nine wall lights. The town walk has two chairs and two potted trees. The longer walk has one lidded bin. Each floor-standing fixture occupies a real tile. [Parcel selection](../../crates/worldgen/src/regional/motels/district.rs) · [Storeys and exterior furniture](../../crates/worldgen/src/motel/gallery.rs) · [Compass and circulation tests](../../crates/worldgen/src/motel/gallery/tests.rs)

| Setting | Road gap | Parking gap | Other buildings within 50 / 150 tiles | Gallery tiles | Bedrooms upstairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Installed town court | 3.598 | 2 | 15 / 65 | 66 | 8 |
| Bevy town court visited, seed 170219 | 8.485 | 2 | 13 / 62 | 66 | 8 |
| Installed isolated writing court | 30 | 3 | 1 / 1 | 118 | 8 |
| Bevy isolated court visited, seed 42 | 30 | 3 | 1 / 1 | 118 | 8 |

Across seeds 42, 191 and 170219, the two programs admitted 33 town courts and 24 isolated courts. Each town court has one two-bay counter among its eight bedrooms. Eighteen end displays used pottery, twelve used a water set and three used a miniature tree. All 192 isolated-court bedrooms used the writing program, including 96 pairs of beds sharing a desk. Seventeen of the 24 isolated courts had exactly one neighbor within both radii. Counting all earlier and new gallery types in the same regions, 106 of 1,148 bedrooms had one or more cabinet bays. [Three-seed census](../../local/reports/court60/generated/summary.json)

The closest town parcel in these three regions reached a five-tile road gap and 12 / 65 neighbors. Its cabinet suite was locked, so the ordinary stock visit used the property listed in the table. Across the town cohort the median neighborhood had 10 / 61 buildings. Other installed properties include one- and ten-tile parking gaps and a 308-square gallery. Those wider variations remain targets for parcel generation. [Town census, seed 191](../../local/reports/court60/generated/district-191.tsv) · [Eight installed sites](../../local/reports/gallery58/source/dressing.json)

The installed parking measurement ends at the mapped vehicle-spawn zone. The Bevy measurement ends at the nearest registered stall. Gallery area measures supported outdoor squares. The exposed guarded edge counts still differ at equal area. The installed town and writing walks have 33 and 53 guarded edges. The generated walks have 36 and 41. Each also has two stair arrivals. These differences change sightlines and how much of the building a player can see from the landing. [Installed edges](../../local/reports/gallery58/source/dressing.json) · [District measurements, seed 170219](../../local/reports/court60/generated/district-170219.tsv)

The installed town deck uses oak on all 66 squares, and the isolated deck uses pine on all 118. Both carry the wood footstep material. An initial generated visit reached the right sparse landing but reported concrete under the player. The final renderer gives these two programs different original stained boards, with staggered seams, grain and knots. The sparse walk recorded 42 wood footfalls, 21 of each alternating sound. [Installed surface properties](../../local/reports/court60/source/deck-materials.json) · [Player observations before and after the change](../../local/evidence/court60/films/materials.json) · [Recorded sound events](../../local/evidence/court60/films/sparse/frames/movie-clock.json)

## From an approach to the contents of a cabinet

The ordinary player starts in the street, walks into a stall, stops at reception, climbs the gallery stair, enters the guest room, visits the bath and returns to the street. In the town suite the player can take both stoneware mugs and both bottles of tea, load the empty cabinets, and put everything back. The office has usable books and mugs as well. Its clerk desks have screens, keyboards, forms and lamps. The home visit checks the actual generated wall and furniture sockets after walking in from the street. [Town stock and walking itinerary](../../local/evidence/court60/visits/town/report.json) · [Writing suite](../../local/evidence/court60/visits/sparse/report.json) · [Office inventory](../../local/evidence/court60/decoration/office/visit.json) · [Household fittings](../../local/evidence/court60/decoration/home/visit.json)

The camera visits cover 121 signed player positions in town and 173 at the writing court. Returning the mugs or the tea restores the entire canonical save byte for byte. At the office, borrowing and returning all 14 books or all three mugs also restores the original saves. The visible quantities can be checked against cold-loaded images from the same player position. [Cabinet frames and byte checks](../../local/evidence/court60/stills/verification.json) · [Office inventory and visual checks](../../local/evidence/court60/decoration/native/verification.json)

The living room pictured above belongs to a second house at seed 42. A picture light picks out the original spillway print above the sofa. A miniature tree sits on the drawer chest at its side. The regional approach reaches the home in 20 public steps. [House visit and generated furnishings](../../local/evidence/court60/art/home-42/visit.json)

A second launch of the town visit matched all 19 simulation, itinerary and save JSON files, all 121 signed player positions, the route events, and all 1,054,400 decoded 24 kHz mono samples. Of 659 raw framebuffer images, 319 matched exactly. Five of the 13 native stop images matched exactly. Across all 13, 16 of 16,848,000 pixels differed. The cabinet crops matched their restored images exactly after all mugs or tea were returned. These figures measure repeatability within this Bevy build. [Independent launch comparison](../../local/evidence/court60/repeat/comparison.json) · [Restored contents at the player camera](../../local/evidence/court60/stills/verification.json)

Opening the archived v59 seed-42 street save in the new client also reproduced its original 83 player positions, route events, ending save bytes and 856,000 PCM samples. The two releases produced identical raw images in 277 of 535 frames on that route. [Archived save replay](../../local/evidence/court60/legacy59/comparison.json)

The local side-by-side film pairs the two street walks at parking, gallery and bedroom. The original game's mixer plays on the left channel and the Bevy audio on the right. The installed harness unlocked each selected guest door in its private save. The Bevy visits selected unlocked rooms. Camera projection, wall lengths, character animation, soundscape and visual assets still differ between engines. [Side-by-side walks](../../local/evidence/court60/comparison/court-walks.mp4) · [Town Bevy walk](../../local/evidence/court60/films/town/visit.mp4) · [Sparse Bevy walk](../../local/evidence/court60/films/sparse/visit.mp4)

To discover another generated court and exercise it, run the following commands from the project root. All paths beginning with `local` hold private captures or generated research evidence.

```text
cargo run --release --locked -p worldgen --example court_district_census -- 42
cargo run --release --locked -p worldgen --example twin_guest_census -- 42 60
cargo run --release --locked -p sandbox_world --example court_room_visit -- local/court-visit 170219 town 26716 207089
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/court-visit/street.json --kit survey --hide-hud --observe-route local/court-visit/route.json --capture-fixed --record-fps 15 --capture local/court-film --record local/court-film/visit.mp4
```

The final workspace run passed 462 tests across 89 harnesses, with eight ignored. Doc tests, workspace formatting and Clippy with warnings denied also passed. [Test report](../../local/reports/court60/suite-final/3def8f0/report.json) · [Clippy log](../../local/reports/court60/wood-clippy.log)
