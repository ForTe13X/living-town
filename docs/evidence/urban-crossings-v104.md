# Fitted pedestrian crossings between urban blocks

The occupied urban loops already had a shared road and two interior sidewalk networks. In v104 each end of that road can fit a two-metre crossing through the seven-metre carriageway. The fitter starts away from the turning corner and checks both sidewalk landings, the next row of approach cells, the carriageway, and the grade. It tries nearby offsets before rejecting a crossing. It also rejects parking aprons and driveways that would conflict with a landing. Existing roads and sidewalk tiles supply the terrain, while the crossing overlay records the signed public footway. [Crossing fit](../../crates/worldgen/src/regional/urban_link/crossings.rs)

The renderer places four weathered bands between the actual road lips. Each mouth slopes down 65 mm to the asphalt and has a tactile insert. Tile ownership keeps the bands continuous across signed chunk seams. Ordinary street dashes draw outside the crossing, and lamps stay out of the two ramp squares. [Markings and ramps](../../crates/bevy_client/src/assembly_view/tract/crossing.rs)

## Four-seed fit

| Seed | Cinema approach to park gate | Street cells on the signed route |
| --- | ---: | ---: |
| 42 | 101 steps | 7 |
| 97 | 101 steps | 7 |
| 13781 | 101 steps | 7 |
| 731 | 167 steps | 7 |

All four orientations and a chunk seam occur in the tested regions. In the four paired sites the parcels, parks, road approaches and street loops match v103. The footway graph can now span the carriageway. Its reachability test covers designated pedestrian surfaces. Manual movement and vehicle access follow their existing terrain rules. [Four-seed regression](..\..\crates\worldgen\tests\transport\urban_crossings.rs)

## Native walks

Both pairs ran on the AMD Radeon 8060S with DirectX 12. The player walked the same 101 steps from the cinema approach to the park gate on seeds 42 and 13781. The paths are perpendicular and include both curb ramps and the middle of the road. Each pair matched all 102 signed positions, ten arrival events, and 796,800 decoded mono audio samples. All four visits passed the native save round trip. The two terminal save pairs matched byte for byte after normalizing the generator field. The first three stills on each cinema approach also matched every pixel.

| Crossing | v103 | v104 |
| --- | --- | --- |
| Seed 42 | ![Unmarked crossing on the existing district street](../media/signed-crossing-42-v103.jpg) | ![Marked crossing with two tactile curb ramps](../media/signed-crossing-42-v104.jpg) |
| Seed 13781 | ![The perpendicular road before the crossing fit](../media/signed-crossing-13781-v103.jpg) | ![The same road with the fitted perpendicular crossing](../media/signed-crossing-13781-v104.jpg) |
