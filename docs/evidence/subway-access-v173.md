# Prairie Loop subway access in v173

## Illinois precedents

CTA's Belmont Blue Gateway puts a covered subway entrance beside bus service. Clark/Division uses a street entrance, an underground mezzanine, and a lower platform served by elevators. Prairie Loop uses a compact glazed entrance, a separate street lift, a divided concourse with ticket equipment, and a platform with a tactile edge and a recessed track trough. [Belmont gateway](https://www.transitchicago.com/mayor-emanuel-cta-announce-the-completion-of-the-belmont-blue-gateway-project-/) · [Clark/Division renovation](https://www.transitchicago.com/clarkdivision/)

## Fitted station geometry

![Measured plans with the existing bus transfer, street entrances, concourse, track and platform, and lift depths on two ordinary seeds](../media/subway-access-v173-plans.png)

The fitter uses existing Prairie Loop stops. It looks for clear street frontage, traces a walk along the retained sidewalk and marked crossing, then fits the headhouse and subsurface levels. Existing parcels and road tiles keep their grade ownership. Underground rooms use a position and a level, so a point in the concourse can be owned by a station while the same point at grade remains a road.

| Ordinary seed | Main entrance | Alternate exit | Bus to main entrance | Bus to alternate exit |
| --- | --- | --- | ---: | ---: |
| 42 | (−108643, 296203) | (−108653, 296203) | 28 m | 26 m |
| 731 | (−111485, 79741) | (−111485, 79751) | 28 m | 26 m |

Both samples have a mezzanine 4.0 m below grade, a platform 8.3 m below grade, and a 31 m track and platform edge. In each plan, 22 paid-mezzanine cells and 87 platform cells are below existing road tiles. The geometry test checked 14 stations across both seeds, including nine with a separate surface exit. [Station fit and spatial ownership](../../crates/worldgen/src/regional/subway.rs) · [Cross-seed geometry checks](..\..\crates\worldgen\tests\transport\subway_stations.rs)

## In-game access

After getting off Prairie Loop, follow the sidewalk to the covered entrance. **Page Down** descends from a signed landing, and **Page Up** climbs back. At the elevator call point, **E** calls or boards. **0** selects the street, **1** the mezzanine, and **2** the platform. **E** exits after the doors open at a clear landing. The elevator's position, queued calls, and rider state persist in a save. The station protects the tactile edge from entry onto the recessed track, and the ticket and validator positions are fitted for the future rail service. [Lift and saved position](../../crates/sandbox_world/src/subway_lift.rs) · [Original modular station kit](../../tools/art_pipeline/build_transit173.py)

## Native gameplay

| Street entrance | Mezzanine | Platform |
| --- | --- | --- |
| ![Glazed street entrance beside the retained marked crossing](../media/subway-access-v173-entrance.jpg) | ![Tiled mezzanine with ticket equipment, lift landing and two stairs](../media/subway-access-v173-mezzanine.jpg) | ![Cutaway of the platform edge, recessed rails and lift passage](../media/subway-access-v173-platform.jpg) |

The seed 42 bus carried the player and commuter, then dropped the player at the signed 28 m walking route to the station. The next Bevy process loaded that exact save at the street stair. It followed both stairs below grade and used the lift to return. A third process loaded the exact moving lift checkpoint and produced a byte-identical exit save at tick 138. On seed 731, native play descended on the primary stair chain and returned by the independent entrance. All four captures ran on the docked RTX 4090 with DX12.

The recorded sequence is 131.2 seconds. The master preserves all 1,968 captured frames and all 3,148,800 native audio samples. Seventeen archived v172 bus saves also round-tripped byte for byte under the v173 runtime.
