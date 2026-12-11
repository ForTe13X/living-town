# Coach and subway interchanges, v183

The original street and platform drawings for Chicago's 95th/Dan Ryan terminal show the public bus bays, ticketing and paid space at grade, with the rail boarding area below. The accompanying photographs identify the pressure points where bus travel, passenger crossings and platform stairs meet. The rebuilt terminal connects its bus halls and rail platform with a protected concourse, stairs, escalators and a lift. Prairie Transfer uses this separation to fit the street entrance and platform against independent clearances. [CTA street and platform drawings](https://www.transitchicago.com/assets/1/6/CTA_95th_Open_House_Boards.pdf#page=3) · [CTA terminal improvements](https://www.transitchicago.com/95thTerminal/)

## Public frontage and a shared rail level

Seed 42's retained coach district had a dormant entrance and several legal alternative headhouses. The original full-width station template found no aligned pair. A narrower street enclosure and a compact platform gave the second headhouse enough room while keeping an original sidewalk lane. The slope and handrails of the stairs, lift shaft, and three signed landings follow the station plan. The landscaped shrub beside the lift touches two enclosed guard cells at its boundary and keeps its root and usable area. [Station-pair fit](../../crates/worldgen/src/regional/subway/rail/interchange.rs) · [Paved frontage and planting checks](../../crates/worldgen/src/regional/subway/rail/interchange/pavement.rs)

The new platform is 19 m long. The retained platform is 31 m long. The berths are 41 m apart and the rail reservation spans 58 m by 3 m below retained road. Surface cover differs by one metre at the entrances, and both berths and their tactile boarding edges share the same rail level. All 174 cells clear the track and the train body. [Generated station and access checks](..\..\crates\worldgen\tests\transport\coach_subway_interchange.rs)

## Passenger routes and live signs

The interchange connects the coach door with a public headhouse, a functioning lift, and an operating rail contact. The generator can use a continuous signed walk or join two separate curb walks through an existing scheduled local bus. In seed 42 the new headhouse has a 122 m signed walk from the coach's local curb. The retained headhouse serves the other local curb by a 31 m walk. A coach timetable sign reports the fitted route, and the station board reads existing bus and train clocks. The board uses the previous kit's one-cell mounting and live display positions. [Public-route fit](../../crates/worldgen/src/regional/subway_transfer/coach.rs) · [Wayfinding asset builder](../../tools/art_pipeline/build_transit183.py)

## Recorded interchange journey

On seed 42 the selected transfer took an 85 m public walk from the town coach bay to the retained headhouse. The player rode the lift to the platform, watched the first train depart, boarded at tick 4,256, and alighted at the compact station on tick 4,275. A cold reload of the exact moving checkpoint reached the same platform on the same tick. The long coach leg was advanced in the simulation with the rider from the native departure save. The reel shows the airport departure, town approach, street walk and lift, train boarding, and moving reload.

The four chapters contain 2,276 native 1440 × 900 frames at 15 fps over 151.7 seconds. Both reels preserve the source video packets. The lossless master also preserves all 3,641,600 native PCM samples. The docked RTX 4090 ran the DX12 captures without new hardware or display events.

## Gateway asphalt and planted edges

The airport gateway now renders its curved asphalt from the fitted shuttle's swept outline. The shader uses the original grass or sand beneath the remaining parts of each tile. CPU checks on seeds 42 and 731 covered 230,795 sampled body points. They also checked shared mesh edges across four chunks per gateway and kept triangles within the existing turnout reservation. [Gateway edge implementation](../../crates/bevy_client/src/assembly_view/airport_link/gateway_edges.rs)
