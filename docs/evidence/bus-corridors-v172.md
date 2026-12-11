# Prairie Loop neighborhood shuttles in v172

## Illinois precedents

Pace and the Village of Niles operate local circulators. Pace's community vehicle program documents a 12-passenger vehicle tier. The Pulse Cermak study shows how different rights of way determine shelter, marker, sidewalk, and boarding platform dimensions. Prairie Loop uses these references for a small neighborhood service with a curb contact on the existing sidewalk and room behind it for a bench and shelter where the ground fits. [Niles local circulator](https://www.pacebus.com/route/410) · [Community vehicle program](https://pacebus.com/community-vehicle-programs) · [Pulse Cermak shelter study, PDF p. 62](https://www.pacebus.com/sites/default/files/2024-09/0011-MIS-CermakPDS_ProjectDefinitionReport_full_noappendices%20%281%29.pdf#page=62)

## Where a route fits

The fitter works from existing district streets after homes, parks and civic sites are in place. A route needs a signed walk to an inhabited home and another to a fieldhouse or community service door. At each stop a straight curbside berth aligns the shuttle's front passenger door with the boarding marker and preserves both sidewalk rows. A pole works on compact sites. Wider sites also get a six-square-metre concrete pad, a glazed shelter, a bench, and a route information panel.

The shuttle follows the same closed circuit on both trips. Its actual 8.00 × 2.35 m footprint is swept through eased turns and changes in lateral position before the generator admits the route. The road and public crossings keep their existing layout. [District fit](../../crates/worldgen/src/regional/bus.rs) · [Swept turning geometry](../../crates/worldgen/src/regional/bus/geometry.rs)

![Measured plans show both street circuits, the walks to homes and fieldhouses, and scaled curb details](../media/bus-corridors-v172-plans.png)

| Ordinary seed | Circuit | Signed street length | Outbound ride | Home to stop | Arrival curb to fieldhouse |
| --- | --- | ---: | ---: | ---: | ---: |
| 42 | (76473, -232379) | 346 m | 230 m | 43 m | 9 m |
| 731 | (113063, -290222) | 352 m | 73 m | 58 m | 21 m |

Both of these circuits fit two shelters. The art kit includes the original painted shuttle, its two sliding door leaves, the separate stop flag, and glazed shelter modules. The body includes visible seating, window frames, steps, and roof equipment. All four GLBs rebuilt byte for byte and passed Khronos validation. [Asset authoring script](../../tools/art_pipeline/build_transit172.py)

## How to ride

Walk onto the tactile boarding marker. The HUD displays the other stop and estimated seconds until the doors open. Press **E** when the doors are open. Ride with the district's generated passenger, then press **E** to exit onto the clear marked curb at the other stop. **F5** saves aboard, and **F9** resumes the ride. The same clock controls the scheduled stop, sliding doors, and associated sound. The shuttle stays stationary while the doors open and close, and it yields if the player's current crossing position obstructs its swept path. [Service clock and passenger state](../../crates/sandbox_world/src/transit.rs) · [Bevy controls and projection](../../crates/bevy_client/src/assembly_view/transit.rs)

## Native gameplay

| Boarding from the neighborhood | Fieldhouse stop on the other circuit |
| --- | --- |
| ![The shuttle's open front doorway meets the tactile boarding marker beside its shelter](../media/bus-corridors-v172-curb.jpg) | ![Shuttle at the formal garden circuit's fieldhouse stop beside the planted verge and glazed shelter](../media/bus-corridors-v172-destination.jpg) |

On both circuits, native Bevy play recorded the player boarding at the neighborhood stop, sharing the moving shuttle with the generated passenger, stepping off at the signed curb and walking to the fieldhouse door. A separate Bevy process loaded the exact moving checkpoint on seed 42. The uninterrupted and resumed visits both reached the destination at tick 56 and produced byte-identical alighting saves. A further 18 archived v171 saves also round-tripped byte for byte.

The three gameplay chapters contain 1,453 frames from the docked RTX 4090 using DX12. The 96.87-second lossless master preserves all 2,324,800 native audio samples. The generated-world test verified the route sweep, boarding alignment, sidewalk clearance, and both stop tiers on 14 circuits across seeds 42 and 731. [Cross-seed geometry checks](..\..\crates\worldgen\tests\transport\bus_corridors.rs) · [Transit runtime checks](../../crates/sandbox_world/src/transit/tests.rs)
