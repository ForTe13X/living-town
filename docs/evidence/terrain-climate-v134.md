# Climate-fitted natural ground in v134

The first climate pass gives dry pasture, forest litter, and damp sediment separate material assemblies. The original terrain and land use determine eligibility. A shared 2 km regional grid derives long-run warmth and moisture from latitude, elevation, the existing moisture field, and bounded west-to-east uplift and rain shadow. Across the four sampled seeds, the climate query covers moisture indices 77–871 and temperature indices 390–748 on the unitless 0–1000 scales. The generator builds the climate grid on first use. [Research and baseline](../terrain-climate-plan.md) · [Climate lattice](../../crates/worldgen/src/region/climate.rs) · [Regional checks](..\..\crates\worldgen\tests\ecology\regional_climate.rs)

Bevy blends the original loam, litter, and alluvial silt with the existing grass scan at shared metre vertices. The finished ground, climate, and fine seed-keyed patches set the dry texture weights. Near water, the mesh matches the half-metre samples used by the signed shore field. The shader shades that transition with the shallow-water and sediment palette, then blends into the full material on exposed ground. An absolute UV phase keeps the texture and its low-frequency warp aligned as chunks enter the view or the render origin moves. A four-layer material uses separate albedo, normal, and packed occlusion and roughness channels. The original asset bake reproduced all nine KTX2s byte for byte. [Projection](../../crates/bevy_client/src/assembly_view/substrate.rs) · [Material shader](../../assets/shaders/natural_soil.wesl) · [Original texture builder](../../tools/art_pipeline/build_natural_substrates.py)

The renderer applies the ground finish after fitted frontage, courts, drives, and paved surfaces have been resolved. Existing furrows, cultivated beds, shore geometry, and bridge decks retain their material assignments. The material is selected from the current world version after startup and after a save replaces the world. [Chunk assembly](..\..\crates\bevy_client\src\assembly_view\mod.rs) · [Shared shoreline samples](../../crates/bevy_client/src/assembly_view/landscape.rs)

## Region and habitat comparisons

The v133 and v134 comparison across seeds 42, 731, 20261117, and 0 matched the atlas roads, rivers, lake, and settlements. It matched 62 complete 24 × 24 terrain chunks with their ground cover, canopy, and animal track signatures, 67 park layouts, eight curves, and 9,298 survey route points. The 64 sampled addresses included 32 region-edge samples and four signed bridge witnesses. Renderer checks compare the exact weights across both signed chunk axes and compare all three samples of a bank edge to the adjoining water. [Local point samples](../../local/verification/terrain-climate-v134/cpu-witnesses.tsv) · [Local comparison log](../../local/verification/terrain-climate-v134/cpu-witnesses.log) · [Three-seed climate map](../../local/verification/terrain-climate-v134/climate-atlas/climate-atlas.png)

| Seed and site | Signed start | Ground | Temperature | Moisture |
| --- | --- | --- | ---: | ---: |
| 20261117 dry pasture | `(94984, 133000)` | Grass at 145 m | 653 | 88 |
| 42 mesic woodland | `(−10518, −260500)` | Forest at 247 m | 459 | 510–511 |
| 731 damp bank | `(−39366, 129694)` | Sand at 121 m | 613 | 848 |
| 42 damp woodland | `(51668, −229694)` | Forest at 235 m | 487 | 765–766 |

## Native comparisons

The final Bevy client ran four matched walks through normal terrain. The pasture and woodland walks observe signed chunk seams. The bank walk visits the wet margin, its continuous road, and the bridge deck. Comparing v133 with v134 matched 143 signed movement states, their timed actions and sound cues, and all 1,148,800 decoded PCM samples. Initial and terminal save bytes matched after normalizing the generator version. Thirteen framed views show the new ground finishes. [Comparison gallery](../../local/verification/terrain-climate-v134/capture/native-terrain-shoreline-comparison.png) · [Native comparison receipt](../../local/verification/terrain-climate-v134/capture/native-terrain-shoreline-verification.json)

The first bank capture showed hard tile edges where the new silt met the old water shading. The shared shore samples reduced the median adjacent-pixel RGB step from 31.953 to 6.083 across 145 fixed image transects. The archived v133 value is 4.899. The final close view shows the new sediment blending through the bank while the bridge deck, rail, and lower road area retain their appearance. [Three-way shoreline crop](../../local/verification/terrain-climate-v134/capture/shoreline-transition.png) · [Measured transects](../../local/verification/terrain-climate-v134/capture/shoreline-transition.json)

The final client also loaded the original v133 woodland save and reproduced its complete route, exact input and output saves, and all 337,600 decoded PCM samples. Its historical replay matched 168 of 211 raw frame hashes and three of four stop PNGs. The fourth PNG differed at one pixel by up to nine channel levels. A repeat using the archived executable matched all 211 archived frames and all four PNGs. The cause of the final executable’s small historical raster difference remains unverified. [Historical comparison](../../local/verification/terrain-climate-v134/capture/native-historical-shoreline-verification.json) · [Pixel detail](../../local/verification/terrain-climate-v134/capture/woodland-42/v133/shoreline/one-pixel-detail.png)

Six final runs used DX12 on the docked RTX 4090. Across all 16 serial runs the maximum recorded GPU temperature was 36.19 °C, with no new hardware, driver, or display alerts. The final executable hash starts `DD5AE496D085B508`. The receipt records the complete executable, shader, and surface-map hashes. [Guard summary](../../local/verification/terrain-climate-v134/capture/guard-summary.json) · [Binary and asset receipt](../../local/verification/terrain-climate-v134/capture/native-terrain-shoreline-verification.json)

Ground cover remains sparse in the dry pasture camera. The climate fields and material exposures now give the next habitat pass inputs for fitting denser grasses, woodland litter cover, and bank plants to suitable ground. [Habitat sequence](../terrain-climate-plan.md#implementation-sequence)

## Reproduce the CPU checks

The three 2 km surveys produce 36,000 points per seed. The tracked survey command reproduced all 108,000 points of the independently generated climate atlas. Omitting the flag keeps the existing land-use and road survey output.

The 13 focused worldgen tests, 22 save tests, 203 client tests with one existing ignored test, and strict workspace Clippy passed.

```powershell
cargo run --locked -p worldgen --example region_survey -- 42 2000 --climate
cargo test --locked -p worldgen --test regional_climate --test region_atlas --test regional_lakes --test ecology
cargo test --locked -p bevy_client --bin sandbox assembly_view::landscape::tests
cargo test --locked -p bevy_client --bin sandbox assembly_view::substrate::tests
py tools/art_pipeline/build_natural_substrates.py local/verification/terrain-climate-v134/art-rebuild
```
