# Neighborhood cinemas on existing service parcels

Generator v101 fits a two-storey cinema to selected 17 × 13 m service parcels on ordinary urban loops. A 15 × 11 m shell leaves room for the existing street approach. The fitter checks slope, a clear sidewalk route and a connected regional road before admitting the plan. The tested entrances faced south, north and west across seeds 42, 97 and 13781. [Parcel fit and road trace](../../crates/worldgen/src/regional/venue/neighborhood.rs) · [Three-seed test](..\..\crates\worldgen\tests\regional\urban_cinemas.rs)

The installed cinema survey found 15 auditoriums across three properties. The smallest two were about 165 m² each, with 70 chair fixtures per hall. The new original layout has 78 clear hall squares and 28 seats on a smaller parcel. Four rows share two aisles. A foyer with concessions and a washroom sits behind the hall. A signed stair reaches the projection booth, with the projector, aperture and screen aligned across the two floors. The two-screen simulation also serves the new hall. Its six patrons use seats that fit its actual rows, and the projectionist begins work while the player is still downstairs. [Earlier installed measurements and twin fit](twin-cinemas-v50.md) · [Staff, seating and reel custody test](../../crates/sandbox_world/tests/common/neighborhood_cinema_visit.rs)

![Neighborhood cinema entrance on the public footway](../media/urban-cinema-front-v101.jpg)

## Native Radeon visits

On seeds 42 and 97 the AMD Radeon 8060S ran the route on DirectX 12. On both seeds the player moved a ticket from the foyer to their inventory, saw the projector running, and took the film can from its upstairs machine. The screen went dark while the show was still in its scheduled program. A new process loaded the dark checkpoint with the film still in the player's inventory. Returning the can upstairs restored the picture downstairs. All four visits passed the native save round trip.

| Seed | Signed positions, arrival and return | Tick with empty projector | Tick with picture restored |
| --- | ---: | ---: | ---: |
| 42 | 50 + 31 | 42 | 70 |
| 97 | 68 + 39 | 72 | 95 |

| Cold save with the film in inventory | Film back in the upstairs projector |
| --- | --- |
| ![Blank cinema screen after loading the checkpoint](../media/urban-cinema-dark-v101.jpg) | ![Picture restored in the same hall](../media/urban-cinema-playing-v101.jpg) |

![Upstairs booth with projection equipment and staff](../media/urban-cinema-booth-v101.jpg)

A separate seed-97 twin-cinema replay matched all 36 signed positions, both route events, the two captured stop PNGs and all 328,000 decoded mono audio samples on v100 and v101. Terminal saves matched byte for byte after normalizing the generator field. That comparison covers the archived twin replay. The fitted cinema is an original design using the measured building arrangement.

```powershell
cargo run --release --locked -p bevy_client --bin sandbox -- --visit neighborhood-cinema --seed 42 --kit survey
```
