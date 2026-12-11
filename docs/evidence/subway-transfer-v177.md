# Prairie Transfer forecourts, v177

## Illinois precedents

Belmont joins bus boarding and the subway entrance at a recognizable street gateway. Jefferson Park separates bay identifiers and walkways from waiting furniture and supports them with canopy lighting. Prairie Transfer adapts those relationships to the generated street. Its compact courts sit beside the retained bus-to-station walk, with a departure board facing the public approach. The [Pace infrastructure guide](https://www.pacebus.com/sites/default/files/2025-09/TransitSupportiveGuidelines_8-25.pdf#page=154) provides a reference for the vehicle-side boarding pad and clear shelter approach. [CTA Belmont and Jefferson Park improvements](https://www.transitchicago.com/yournewblue/) · [Jefferson Park terminal construction report](https://www.transitchicago.com/assets/1/6/Construction_Presentation_-_May_2019.pdf#page=24)

## Fitted plaza and station finish

The generator starts with an operating rail endpoint and its signed bus-to-headhouse walk. It tries a 6 × 3 m, 4 × 3 m, or 2 × 3 m court off the walk. The first two rows remain open for circulation and the rear row carries the fixtures. The fit checks the actual road, sidewalk, building parcels, grades, tree crowns, parks and existing fixtures. Short approaches and shared paths can use the same rule. Paving and marks follow the admitted geometry. At a shared fork the renderer omits a directional stripe if the two walks point in different directions. The road crossing keeps its existing markings. [Court fitter](../../crates/worldgen/src/regional/subway_transfer.rs) · [Geometry checks](..\..\crates\worldgen\tests\transport\subway_transfer.rs)

All eight operating rail endpoints on seeds 42 and 731 fitted a court. Their inherited bus-to-headhouse walks were 9–107 m long. Those sites exercised the bicycle, bench, and planter layouts. The dedicated geometry test checked fixture clearance and the retained v176 transit geometry on both seeds.

The original kit pairs enamel and bronze signage with an oak and aggregate bench, a planted concrete container, and a bicycle at a fixed rack. Prairie dropseed, coneflower, and black-eyed Susan informed the planter. Below grade, bronze inlays mark the boundary between paid and unpaid concourse cells. A green border follows the back edge of the platform. The new bench also fits the two existing bench cells on each admitted platform. [Original kit builder](../../tools/art_pipeline/build_transit177.py) · [Illinois Extension planting reference](https://extension.illinois.edu/dsac/pollinator-prairie)

| Asset | Width × depth × height | Geometry |
| --- | --- | ---: |
| Departure board | 0.930 × 0.491 × 2.159 m | 638 triangles |
| Bench | 1.870 × 0.577 × 0.887 m | 1,312 triangles |
| Planter | 0.874 × 0.874 × 0.950 m | 1,356 triangles |
| Bicycle and rack | 1.730 × 0.645 × 0.982 m | 2,350 triangles |

The four GLBs rebuilt byte for byte and passed the Khronos glTF Validator with zero errors and warnings. The builder checks the measured grade contact and asset envelopes.

## Departures and transfer

The board reads when the doors can open at the linked bus curb and the signed rail platform. Its two illuminated fields show seconds until boarding. The nearby HUD also identifies an open berth or a yielding bus. The forecasts use the existing clocks and save state. Walk from the bus stop past the board to the street entrance, then take either the lift or the stairs to the platform. [Live forecast](../../crates/sandbox_world/src/subway_transfer.rs) · [Board projection](../../crates/bevy_client/src/assembly_view/subway_transfer.rs)

Launch with `cargo run -p bevy_client --bin sandbox -- --region --seed 42 --visit subway-transfer`. The explorer starts at a fitted departure board. **Q** changes the nearby view. Use **E** at the open bus or train doorway and the station lift, and **Page Down** at a stair landing. In the lift, **0**, **1**, and **2** select street, concourse, and platform.

## Native gameplay

| Case | What the game recorded | Native capture |
| --- | --- | ---: |
| Seed 42 full transfer | Board the neighborhood bus, walk from the curb to the fitted board, descend by lift, and ride the subway to the next station | 1,242 frames, 82.8 s |
| Seed 731 planted court | Read an open rail berth, see the next opening after the doors close, and walk into the headhouse | 216 frames, 14.4 s |

At the seed 731 board, rail boarding gave way to a wait of 29 world ticks. The watched departure snapshots and their saves restored exactly. The first visual inspection caught horizontally mirrored digits on the public face. The corrected capture checked both changes of state on the fitted board. The nearby HUD gives a larger readout when the station roof crosses the sightline.

Both completed recordings used the docked RTX 4090 with Direct3D 12 and logged zero new hardware or display alerts. The full trip retained all 1,987,200 native audio samples at 24 kHz in the local lossless archive. The playback copy preserves all native video packets. `cargo test -p worldgen --test subway_transfer`, `cargo test -p sandbox_world --lib subway_transfer`, and workspace Clippy passed. The local `local/verification/subway-transfer-v177` directory contains the measured plan, captures, and verification receipts.
