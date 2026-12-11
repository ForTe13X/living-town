# Continuous road and passage edges, v184

## Road geometry

Plain county roads now draw from the original survey segments. The three-metre distance on either side gives a continuous six-metre road through bends and junctions. An additional 24 cm gravel band meets the original pasture, woodland or cropland. The renderer samples the county grid near the chunk and uses the same coordinates at the shared edges. The asphalt and the aligned centreline paint are clipped to the local tile mesh. Bridges, authored streets and reserved facility approaches keep their own surfaces. [County road mesh](../../crates/bevy_client/src/assembly_view/county_edges.rs) · [Local survey query](../../crates/worldgen/src/region/county.rs) · [Rural backing](../../crates/worldgen/src/regional.rs)

At the airport turnouts, the fitted whole-vehicle reservation still supplies the road. The gravel contour can continue onto eligible natural verge beyond that reservation. Marked crossings, landings, occupied ground and other pavement remain under their existing roles. CPU checks on seeds 42 and 731 rechecked 230,795 body samples and found 86 formerly clipped tile joins per seed now sharing contour intervals. The county checks also exercised a two-arm road bend in each seed, a three-way junction and fractional seam vertices on both chunk axes. [Gateway surface](../../crates/bevy_client/src/assembly_view/airport_link/gateway_edges.rs)

## Sidewalks and passages

The exposed corners of qualifying sidewalks and paths now use a 36 cm rounding with a matching curb face. The corner takes its backing from the neighboring street or verge, and crossing ramps keep their fitted shape. Ordered rail wayfinding lines connect along a quarter-circle where the marked walk turns. The concrete edge finish at an industrial passage tapers into each signed landing. Ground ownership, wayfinding destinations, walkability and vehicle routes still use the original world geometry. [Curb finish](../../crates/bevy_client/src/assembly_view/tract/curbs.rs) · [Wayfinding joins](../../crates/bevy_client/src/assembly_view/subway_transfer.rs) · [Passage edging](../../crates/bevy_client/src/assembly_view/work_block/passage.rs)

## Camera and archival profile

The v184 gameplay camera adds medium FXAA and retains four-sample MSAA. The fixed movie recorder uses the same gameplay profile. Archived versions and studio reference views retain their prior camera settings. [Camera profile](../../crates/bevy_client/src/bin/sandbox.rs)

## Native comparison

Matched v183 and v184 captures show a seed 42 county bend, sidewalk corner and airport turnout, plus an industrial passage on seed 76423. The route events, checkpoints and end saves matched after accounting for the generator version. The road's curved outer edge, curb and route paint appear continuously joined in the matched views. All eight captures used the docked RTX 4090 through DX12 with no new hardware or display events.

The four v184 chapters contain 548 original video packets at 15 fps. The lossless reel preserves all 726,400 PCM samples from the two moving chapters and inserts silence for the stationary scenes that produced no audio stream.
