# Signed HighStreet façades

Generator v79 compiles the three buildings on each eligible HighStreet compound from their accepted frontage and floor plans. The published elevation owns each opening's signed tile, floor, inside and outside positions, and outward normal. Party faces use the real occupancy of the adjacent plan on the same floor. A compound with an unrepresentable required doorway, installed display, or existing curtain retains its earlier elevation.

## Fit and assets

- The fit starts at the recorded street and source parcels. The public door keeps its own signed address. Grade glass fits a contiguous run with a sales square behind it and a reachable public square in front. The separate receiving door keeps its connection to the actual apron.
- A shop's fitted stock pane carries the real display depth. The renderer, shop floor preview and lamp use that pane. The four-light upper sash takes its position from the owning wall and room. Curtain sight, reach, lighting and save validation use the same signed latch. Solid bays remain available for shelving and other wall fittings.
- Two original 468-triangle modules add subdivided glazing frames, stepped jambs, brass edging, timber, and weathered limestone. The shop model keeps 0.792 m of clear display width under its transom. The exterior mouth of its jamb projects 0.6425 m from the tile center. The street visibility check uses that depth. Both GLBs rebuild byte for byte from the art tool. [Authoring tool](../../tools/art_pipeline/build_highstreet79_facade.py) · [Geometry and frontage fit](../../crates/worldgen/src/regional/tract/compound/highstreet/facade.rs)

The approach follows the local iCity study of parcel, structural bay and kit assembly stages. Procedural Interiors supplied the corresponding distinction between an editable wall span and the persistent opening attached to it. [Source study](../blender-pcg-study.md#from-authored-scenes-to-generated-districts)

## Coverage and controls

The census fitted 209 of 209 ordinary compounds across seeds 42, 731, 99173 and 20261117. It found 627 building plans, 627 public entries, 418 receiving entries, 1,733 ordinary grade panes, 365 stock-facing panes, 1,199 upper curtain bays, and 9,260 oriented solid party faces. Seed 99173 kept all 58 compound layouts and all 174 member building plans equal to their v78 records. The compact stationery control retains ordinary panes in a shop with no fitted display at the glass. [Four-seed census](../../local/reports/highstreet79/worldgen/report.md)

The signed floor and ownership checks include opposite receiving corners, a held-out midblock compound and a boundary across streamed chunks. The existing receiving and compound suites pass with the new façade fits.

The observer played three ordinary sites under v78 and v79. It checked both signed pane endpoints and the exact curtain payloads. The three-metre produce display on the seed 99173 holdout and the two one-metre displays in the main pair exercise different stock sightlines. The tests cover taking and returning stock, a storey transition, a curtain shut from inside, and a cold restart at that curtain. [Headless route proofs and inputs](../../local/reports/highstreet79/evidence.md)

## Native visits

| Compound | Interaction | Native evidence |
| --- | --- | --- |
| Seed 42 at `(63109, −212306)` | Take and return bread at the produce display, climb to +1 and draw the street-facing curtain | 94 signed positions, 46 events and 1,138 frames. [Walk](../../local/evidence/highstreet79/north/v79/visit.mp4) · [Matched crop](../../local/evidence/highstreet79/highstreet-north-matched.png) · [Rear-wall control](../../local/evidence/highstreet79/north/v79-blank/frames/stop-opaque-rear-control.png) |
| Seed 731 at `(54080, −206321)` | Approach the store from the other side of the street, take and return bread, and draw the side-facing curtain upstairs | 97 signed positions, 38 events and 943 frames. [Walk](../../local/evidence/highstreet79/south/v79/visit.mp4) |
| Seed 99173 at `(118236, 92358)` | View the produce fixture three metres behind the glass | [Held-out native pane](../../local/evidence/highstreet79/holdout/v79-pane/visit.mp4) |

The main pairs use the same signed positions and events in v78 and v79. Their 3,329,600 total decoded PCM samples match exactly across the two generators. The route and cold-load saves match byte for byte after normalizing the generator number. Each cold load restores its closed curtain on +1. Loading the same archived v78 save with both clients matches all 47 raw RGBA frames and the exact save bytes in the held-out pane check. Adapter receipts identify the RTX 4090 and DirectX 12 at 1440 × 900. [Native comparison records](../../local/reports/highstreet79/native-comparison.json)

Seven façade and tract integration tests passed, alongside 159 workspace library tests and 172 Bevy sandbox tests. The existing lodging timing probe and a sandbox test remained ignored. Workspace formatting and strict all-target Clippy passed. [Workspace and client test receipts](../../local/reports/highstreet79/)
