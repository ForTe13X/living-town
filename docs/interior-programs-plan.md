# Interior programs, room variants, and vertical circulation

## Measured hotel blueprints

![Generated ground plans and detailed assigned suites from both seed 42 hotel programs](media/hotel-blueprint-v117.png)

The sheet uses the v117 generated floors and the signed in-game routes from both hotels. Grade plans show public rooms, service rooms, working counter sides, and stairs. The upper-floor details show the actual allocated suites, bath divisions and furniture. A square in the plan covers one metre. The suite area counts its supported guest and bath cells. [Floor exporter](../crates/worldgen/examples/hotel_floor_plan.rs) · [Low-rise floor exporter](../crates/worldgen/examples/hall_hotel_floor_plan.rs) · [Blueprint renderer](../tools/draw_hotel_blueprint.py) · [In-game visit](evidence/hotel-check-in-v117.md)

| Suite | Measured area | Native view from the sleeping area |
| --- | --- | --- |
| Mixed-use, level 2 | 4 × 14 m in plan, with 48 m² of guest space and an 8 m² bathroom. Two beds share the long room. | ![Two bed assemblies and a writing area in the long mixed-use suite](media/hotel-suite-mixed-v117.jpg) |
| Dining hotel, level 1 | 6 × 8 m in plan, with 42 m² of guest space and a 6 m² bathroom. One bed leaves more width around the room. | ![The one-bed dining-hotel suite and its separate furniture positions](media/hotel-suite-dining-v117.jpg) |

Both photographs were taken after continuing from the tested suite-entry saves. The bedside routes contain 9 and 7 signed positions respectively. The two serial RTX 4090 captures each completed with a save round trip, on the same boot and with no new WHEA or display alerts.

## Segment rooms by use

1. Assign the room's actions before drawing walls. Identify who enters, where they stand, what they handle or see, and where they leave. Fit the required connections between those actions to the actual floor, windows, plumbing walls, and storey transitions.
2. Divide the available area into uses. Give a fixed fixture its operating sides and an accessible approach. Sign permanent partitions as actual edges. Define reading, seating, or assembly areas with attached furniture and finish boundaries where the room can stay open.
3. Select a compact, standard, or extended layout by measured clear floor and required adjacencies. Let finish and furnishing tier vary independently. A compact suite can have better joinery, fabrics and ceramics while keeping its small footprint. A large utility space can remain durable and economical while serving more people or stock.
4. Fit furniture and decorative groups after the room works. Reuse the slot's support plane and operating envelope. A furnished room gets a few coordinated arrangements, such as a console with a paper tray, a chair with a lamp and reading material, or a wall bench with adjacent planting. Mount freestanding art, books, earthenware, and bonsai only where the actual surface and clear path support them. Measure room-level variation across repeated rooms in the same property as well as across seeds. [Existing reservation rules](../crates/worldgen/src/furnishing/kitchen/room.rs) · [Guest room fitting](../crates/worldgen/src/furnishing/lodging/fit.rs) · [Current material pilot](evidence/storytold-pipeline.md)

| Room use | Keep clear in every layout | Independent variants to fit |
| --- | --- | --- |
| Domestic kitchen | Through-route, signed approach to the sink, pantry and worktop, and clearance for doors and glazing | Single cupboard, straight run, L-shaped return, opposed galley bank or attached prep peninsula. Use independent finish choices and supported wall groups. |
| Domestic living and dining | Private threshold, through-route to the rest of the home, usable side of each seat and cabinet | Reading with a seat and nearby storage, conversation with two seats, media with a clear sightline, or a dining table with reachable chairs. Fit within the clear width, then vary parquet or plank finishes, textiles, artwork and cabinet groups. |
| Private bedroom | Private threshold, original bedside approaches, window edges, and the working side of any storage | Bedside room, room with reachable storage, or room with a dressing bay. Size follows useful clear floor. Select finishes and compatible decor separately. |
| Guest suite | Hall threshold, bed approach, bath route, real window or partition edges | Compact sleep and storage, standard with writing bay, extended with separate seats or dressing. Vary bed arrangement, storage, upholstery, lighting and wall groups within the fitted bays. |
| Reception and waiting | Guest and clerk positions, entry sightline, stair approach | Desk and adjacent bench, separate lounge, or room for a queue and luggage. Vary accent tile, seating form, register supplies, display and lighting. |
| Clinic and inpatient ward | Exam and bedside contact, clear patient arrival, clean stock and dirty return | Exam with a single work bay, consult plus exam, one- and two-bed wards, and larger wards with a fitted observation point. Size beds, carts and screens from the same contacts used by the staff routine. |
| Retail and civic rooms | Public entry, service counter, any private or staff threshold, route to displayed stock or seating | Counter room, shop with islands, and larger floor with departments. Give cinema, bank and retail rooms different queue geometry, signs, furniture, acoustics and working equipment. |
| Factory or warehouse department | Receiving, handoff at the machine or rack, safe aisles and dispatch | One work cell, repeated cells sharing a service route, and separate processing, holding and packing rooms. Appearance follows the actual operations and stock, including safety markings, storage labels and directional lights. |

### Finish tiers for the same room

| Tier | Guest-room package on a compatible signed layout |
| --- | --- |
| Serviceable | Durable floor, painted casework, a plain bedside lamp, washable fabric and one wall or tabletop accent. |
| Refined | Layered textile and wood finishes, task lighting matched to the writing position, a framed print, and compatible ceramic or book groups. |
| Premium | Better joinery and surfaces, varied light at the bed and seating, tailored storage, and artwork or a small planting group on a verified support. An extended layout can use a separate seating bay. A compact layout chooses the smaller compatible objects from the same design. |

### Fitted guest suites in v119

Each generated suite records the open areas for sleeping, writing, seating, storage, media and entry where its fitted furniture supports those uses. Bath cells stay within their signed partition. The generator reserves an ordered route to the wet side of the bath door, then assigns the open bedroom floor around the fixture footprints and operating faces. A desk and its adjacent chair can form one work area. A detached chair can define a seating area. The layout tier follows measured floor and useful clear space. A separate draw selects the finish package.

A writing table can hold stationery or an open notebook. Premium rooms can fit ceramics and a miniature maple on a spare part of the desk, on a free nightstand, or on a middle counter bay. A lending bookcase can show a collection above the shelves. Supports already occupied by a lamp or tabletop display are skipped. Premium rooms also look for a signed solid wall that can hold a painting. Existing stock stays on its operating face. [Suite fit](../crates/worldgen/src/furnishing/lodging/suite.rs) · [Atlas and paired visits](evidence/guest-suite-variants-v119.md)

### Fitted clinical screens in v120

Full exam rooms can screen the cot from the corridor. A compact consult room can screen the records approach and use the combined wash and preparation station. The fitter checks the sightline and shortest operating walks at the same time. Signed stretcher approaches exclude the panel and its feet. A room with a usable chair within four walking steps of its records position has a seated consult area. The standing version uses the existing work position. [Clinical plans and native verification](evidence/clinical-privacy-v120.md)

A patient observation bay also needs room for equipment at the cot and a patient-facing seat. Establish each layout at two capacities and vary the fittings within one capacity. Reserve new permanent partitions and doors before admitting fixtures. Record a rejected arrangement when a door, operating position, or stock access would fail.

### Fitted inpatient wards in v127

Private, shared and open wards identify bedside, supply and observation zones from their original doors and beds. Surplus floor can admit a solid observation stand while preserving the original working routes. Headwall fittings use the bed axis and opaque backing. [Ward atlas and in-game visits](evidence/ward-observation-v127.md)

### Fitted warehouse receiving in v121

Two-dock warehouses can use physical mesh between the receiving area and bulk stock. Each dock keeps its own opening through that line. Smaller layouts can use an open receiving area and a short marked handling path while preserving existing access. [Warehouse fit and matched visits](evidence/warehouse-work-zones-v121.md)

### Fitted factory workcells in v122

Factory halls give each machine a signed operator approach and a marked workcell. The fitter admits rigid intake and discharge supports where the aisle, stock faces, and operator walks can keep their clearances. The two-machine relay carries actual input, intermediate goods and finished stock through the existing plant. Dry and washable sectors use different equipment and floor finishes. [Factory plans and matched relays](evidence/factory-workcells-v122.md)

### Fitted industrial storage in v123

Low receiving racks, taller bulk bays, and sector-specific stock shelves fit the existing working faces. The plan shows both the large separated warehouses and a smaller open handling hall. Stock changes appear directly on the measured decks. [Warehouse blueprints and native stock visits](evidence/industrial-stock-racks-v123.md)

### Fitted domestic bathrooms in v124

A washroom, shower room, and tub bathroom each admit more than one size and finish tier. The threshold and fixtures set distinct basin, WC, circulation, and wet zones. Wall and tabletop arrangements have their own measured supports. [Bathroom atlas and visits](evidence/domestic-bath-program-v124.md)

### Fitted domestic living rooms in v128

Use the private threshold and existing furniture to identify what this living room can actually support. A reading room needs a usable seat and reachable storage. A media group needs its fitted seat and TV. Dining requires a reachable seat in the household's existing dining group. The circulation routes and standing contacts remain legible in the blueprint. Size comes from usable space. The finish tier and decor draw give rooms of the same use different character. [Living-room atlas](evidence/domestic-living-v128.md)

Published interiors suggest useful pairings of small objects, while furnished plans describe the room and working routes around them. The v137 living-room recipes attach a set of books, a household catchall, or a stoneware display to a reachable side cabinet. The regional design school gives each group a different shape and material, including botanical stamping, stepped bands, and color blocking. The cabinet retains its lamp and stock access. [Interior reference library](interior-reference-library.md)

Extend the same checks to kitchens, bedrooms and public lounges. For a kitchen, reserve delivery and preparation routes before choosing a single wall, an L-shaped run or a peninsula. For a bedroom, fit storage access and an uninterrupted bedside route before admitting a work or dressing area. For a public lounge, keep the accessible through-route and sightline to reception clear when adding seating, displays, or a planted divider. In each family, draw two capacities on a common scale and compare two finish packages on the same layout type. Verify the live contacts and the view from the entry before adding another variant.

### Fitted domestic kitchens in v129

The existing cabinet run establishes where a player can stand to work. A room gains a peninsula or a galley bank when the actual floor can fit the additional occupied squares, working sides, and a continuous route to the rest of the home. Finishes vary independently of size. Washable floors and wall-mounted ceramic, utensils, and herbs mark the fitted work areas. [Kitchen atlas and evidence](evidence/domestic-kitchens-v129.md)

### Fitted retail reserves in v125

Compact, wall-run and cross-aisle stockrooms fit landings, stock surfaces and continuous handling routes around their existing doors. Produce, hardware and stationery use different fitted carriers with live goods on measured decks. [Retail reserve atlas and matched visits](evidence/retail-reserves-v125.md)

Each blueprint should show the use and net area, wall and opening edges, vertical links, fixture envelopes and operating positions, public and staff routes, and the finish or furniture set applied to the room. Verify a narrow rejected fit, a second orientation, and a repeated use with a different size or furnishing package. Walk the signed actions in-game and measure fixture contact, room accessibility, saved state, and the visible result at the ordinary camera. Preserve saved latch addresses through a compatible art upgrade.

### Fitted private-bedroom layouts in v132

![Three generated private bedrooms with dimensions, existing furniture, entry seams, bedside routes and proposed wardrobe contacts](media/private-bedroom-layout-baseline-v131.png)

The v131 survey drew three existing rooms with 16, 18 and 22 m² of floor. The 16 m² bedroom has three cot approaches, while the larger 22 m² room has one. The hatched one-bay studies preserve every measured original fixture approach and its shortest route in all three examples. The v132 generator uses the same clearance checks when ranking wardrobe positions and testing two-bay arrangements. [Generated layouts and in-game check](evidence/private-bedrooms-v132.md)

Use the signed private `Rest` room and its existing bedside contacts. Reserve the threshold and walks from it to every original cot and nightstand. Mark sleeping and circulation first. A storage layout can add a wardrobe on a solid wall with a reachable working side. A dressing layout needs a longer supported wardrobe run and a clear 2 × 2 m working area outside its door swing and the bedside path. Draw the furniture depth and standing cells on the plan. Admit a work corner as a separate layout only when a usable desk and seat can fit the same clearances. [Existing bedroom fit](../crates/worldgen/src/furnishing/domestic/bedroom.rs) · [Bed interaction](../crates/sandbox_world/src/player_bed.rs)

Classify compact, standard and generous rooms using net area and usable clear floor, then record the fitted use separately. Key the finish and decor draws separately from the layout using the stable room address. Test the same use and size with serviceable, refined and premium finishes. A practical room might pair an opaque wall print with a ceramic catchall. A writing corner might hold a lamp, an open notebook and a small pot. A dressing area might fit a signed mirror, a lidded basket or a display ledge with earthenware. Draw only combinations whose wall or tabletop supports are clear of windows, operating positions and live stock. Give each room a clear primary group in its ordinary camera view. Check the distribution of admitted uses, sizes, finish tiers and decor groups within a property as well as across seeds.

The atlas includes a 9 m² bedside-only room, a single wardrobe in an upstairs flat, and a 16 m² apartment with a two-bay dressing area. Three 12 m² rooms within the same apartment stack use different wood finishes and decor combinations on the same two-bay plan. [Census and signed room measurements](evidence/private-bedrooms-v132.md#installed-bedroom-measurements)

### Partitioned residential suites in v133

The 222 m² upstairs region in seed 20261117 can fit a 36 m² sleeping room behind a hinged door. The remaining space still serves dressing and storage. A 91 m² grade plan in seed 42 fits another partition around a windowed table and chair, with separate doors for the flexible room and the sleeping room. The floor graph, stock access and visible wall kit use the same signed edges. [Measured partitions and native routes](evidence/residential-subdivision-v133.md)

### Furniture and artwork families

The three measured v133 suites each contain five inherited shelves, five tables, and five chairs. The lamp counts are five, six, and five. The original room filler cycles through shelf, table, chair, and lamp as the area grows. `Rest` shelves and tables can also resolve to the same end-table model. Group the placements around actual uses first. Give sleeping a bedside light and stand, work a reachable chair and task light, and dressing a cabinet and a surface for small personal objects. A larger room may support a second group where daylight, working clearance, and circulation warrant it. [Current room filler](../crates/worldgen/src/furnishing/room_fit.rs) · [Furniture and stock projection](../crates/bevy_client/src/assembly_view/inhabited/stock.rs)

Use the existing regional design school for the dominant joinery and silhouette. Draw shape, size and finish independently within the fitted family's usable envelopes. Let the room program set the scale and number of pieces. Use a larger cabinet only where the door sweep and signed working side still fit. Choose a focal artwork and a smaller group of related objects from the room's wall and tabletop supports. Keep a coherent palette across them, with room for an inherited or reused piece to differ. [District design selection](../crates/worldgen/src/design.rs) · [Existing fixture geometry](../crates/bevy_client/src/assembly_view/design.rs)

| Design school | Original furniture and prop families | Original artwork direction |
| --- | --- | --- |
| Arts and Crafts | Pegged-oak stand, turned earthenware lamp base, woven linen shade. Honey, smoked, and painted timber finishes. | Botanical block prints, local landscapes, or patterned textiles. [V&A home design collection](https://www.vam.ac.uk/articles/arts-and-crafts-design-for-the-home) |
| Art Deco | Stepped shelf housing, curved or fluted fronts, opal globe with a dark or bronze base. Walnut, dark teal, and brass accents. | Geometric gouache, abstract fans, or a woven panel with a stepped border. [High Museum cabinetry collection](https://high.org/collection/skyscraper-bookcase/) |
| Bauhaus | Tubular frames, rectangular or cantilevered stands, adjustable enamel dome. Warm white, slate, and a limited accent color. | Original geometric color studies, grid prints, or a simple relief. [Bauhaus Dessau furniture study](https://bauhaus-dessau.de/en/events/out-of-the-display-case-september/) |

Start with the existing free-standing lamp and signed nightstand supports. A lamp fitting within the smaller current envelope can vary its shade, base, height and finish while using the same signed slot. The measured nightstand deck is 0.543 m above the floor. New stand bodies can share that height and its current footprint while carrying a book set, ceramic catchall, or paper tray in measured clear zones. For stock-bearing cabinets, use one set of declared shelf planes for the model, live goods, and hand contact. Verify variants in two rooms of the same use, across the three schools and from the ordinary camera. [Existing nightstand recipe](../tools/art_pipeline/build_domestic76_bedroom.py) · [Compatible fixture precedent](evidence/fixture-pool.md)

**Bedroom accents in v136.** The district draws two original lamp bodies and two stand bodies per school. The bedside variants share one deck and lamp socket. The same placement rules fit ground-level apartments, upstairs detached bedrooms, and larger rooms with bedside, writing, and ambient lighting. [Measured supports and native comparisons](evidence/domestic-accents-v136.md)

## Elevators and escalators

The installed dining hotel analysis recorded eight elevator-labeled squares per occupied floor. The mixed-hotel stair survey reached its suites with the elevator-labeled cells excluded. Those observations give useful shaft and landing context. A working elevator and its saves require independent simulation evidence. [Dining hotel reference](evidence/lowrise-hotels.md) · [Mixed-use reference](evidence/roadside-motels.md)

**Hospital elevator in v131.** The rear public spine reaches the shorter upper storeys. Its signed 2 × 3 m shaft fits at local `x=1..2, y=45..47` in the two measured rotated campuses. The seed 42 and seed 13781 stacks serve four floors. Seed 731 supplies a five-stop check. Every stop reserves the same shaft footprint and a public call position beside two retained walking lanes. The player can call, board, select a floor and leave at the dock. A bed or cart requires a separate swept-entry fit. [Plans and verification](evidence/hospital-lift-v131.md)

**Hotel escalator in v152.** The original pilot strip crossed the upper stairwell wall. The fitter reserves a 10 m center-to-center run beside the fixed flights with level treads at both ends. The signed concourse opening leaves a bypass on each side. The machine works in the seed 42 Grand hotel and the rotated seed 13781 CornerWings hotel, including a save made during motion. Paired escalators need a wider atrium with independent approaches for both directions. [Plans and ride verification](evidence/hotel-escalators-v152.md)

**Runtime acceptance.** Add typed vertical links to the floor graph. The elevator owns a shared car, signed landing contacts, assigned riders and ordered calls. World ticks drive boarding, movement and exit. A stopped cabin with a blocked exit holds its state until the landing clears. The escalator owns a directed link and a signed tread profile that drives rider position and animation together. Reuse ordinary interaction, the world clock, and the existing room and stock state for passengers and cargo. Persist a trip in progress. Test a closed or empty shaft, an occupied exit, independent stair routes, the signed player and resident positions, and a cold save while moving. Verify the same behaviour and rider alignment on the holdout property. [Stair interaction](../crates/sandbox_world/src/storey.rs) · [World clock](../crates/sandbox_world/src/world_time.rs) · [Cross-floor resident routing](../crates/sandbox_world/src/inhabitants/lodging/gallery.rs)
