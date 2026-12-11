# Fitted residential front gardens in v151

The garden fitter starts with a completed compact house and its actual sidewalk, private walk, driveway and exterior exits. It tries a two-row bed along either side of the entrance, then a narrower one-row border on a shallower setback. Every accepted bed reserves one metre of clear private lawn around all four sides and corners. It checks ownership, the final tract surface, exact atlas elevation, water, parking and existing ground blockers. The entire bed must fit within one metre of grade. [Parcel and garden fit](../../crates/worldgen/src/regional/residential_front_gardens.rs)

Dry sites use gravel and low stone edging, with sedges and a lower concentration of flowering shrubs. Arts and Crafts fronts use loam and small clay edging around more flower heads. Art Deco and Bauhaus fronts use dark bark and a slim edge, with evergreen ends and more regular planting. The gardener fits each composition to the admitted bed. Edge pieces stop on the signed boundary, including across chunks. [Garden projection](../../crates/bevy_client/src/assembly_view/residential_front_gardens.rs)

The same bed addresses exclude legacy grass, wild plants and verge scatter from the visual projection. The garden keeps its chosen plants while surrounding lawn still uses the site's habitat. Ground covers and individual plants use the same exclusion at their source locations. [Outdoor projection](../../crates/bevy_client/src/assembly_view/outdoors.rs)

Three original detailed meshes use folded foliage and a 256 × 128 leaf, floret and stem atlas. Blender reimport measured radii of 0.242–0.299 m and heights of 0.480–0.551 m above the ground origin. The evergreen has 1,720 triangles, the flowering shrub has 3,444, and the sedge has 996. Simpler foliage geometry uses the same root and envelope farther from the camera. All three meshes rebuilt byte for byte. [Art recipe](../../tools/art_pipeline/build_residential151_plants.py) · [Mesh measurement](../../local/verification/residential-front-gardens-v151/plant-geometry.json) · [Rebuild hashes](../../local/verification/residential-front-gardens-v151/asset-hashes.json)

## Generated frontages

| Generated site | Bed | Evergreen | Flowering | Sedge |
| --- | ---: | ---: | ---: | ---: |
| Cottage tract, seed 42 | 6 × 2 m | 1 | 4 | 1 |
| Dry tract, seed 20261117 | 6 × 2 m | 0 | 1 | 3 |
| Formal tract, seed 99173 | 6 × 2 m | 2 | 4 | 2 |
| Dry urban loop, seed 42 | 5 × 1 m | 0 | 1 | 2 |

The paired regression checks 210 gardens in three seeds across all four headings and both tract and urban sites. It checks each complete lawn buffer, the visible bed and plant cells, and identical old and new lot and terrain records. The sample includes a bed crossing a chunk boundary, an extension house built on previously empty land, and a bed beside an occupied driveway. [Measured diagrams](../../local/verification/residential-front-gardens-v151/plans/signed-front-garden-plans.png) · [Point-level survey](../../local/verification/residential-front-gardens-v151/plans/signed-front-garden-cells.csv) · [Paired regression](..\..\crates\worldgen\tests\ecology\residential_front_gardens.rs)

## Native visits

The first in-game visits exposed volunteer plants growing through the signed beds. The corrected render shows the six fitted plants in the Cottage bed and four in the Dry bed, with open soil between them. At the same front-walk stops, manually outlined neighboring samples retain all 49,327 lawn pixels and all 10,066 driveway pixels from the first visits. [Fixed-camera samples](../../local/verification/residential-front-gardens-v151/native-cover-fit-regions.json)

The final v151 and v150 routes share six observation stops from street to living room in each house. Each pair matches its 15 or 12 signed movement states, two door openings, starting and terminal save bytes after normalizing the generator field, and 355,200 or 345,600 decoded PCM samples. The Cottage driveway remains empty and the Dry driveway retains its parked sedan.

The v150 Cottage save in the final v151 executable matches the original route, exact save bytes and decoded audio. It matches 199 of 222 raw motion frame hashes. Five of six held images match exactly, with one channel level of difference in one pixel in the remaining image. All final guarded runs selected RTX 4090 DX12 and exited without new hardware or display alerts. [Matched in-game views](../../local/verification/residential-front-gardens-v151/native-front-gardens-v151.png) · [Native route and archive evidence](../../local/verification/residential-front-gardens-v151/native-front-gardens-v151.json)

The final build, workspace formatting and strict Clippy passed. The earlier paired driveway test passed across its three seeds. [Build receipt](../../local/verification/residential-front-gardens-v151/build-placement-mask.log) · [Strict Clippy](../../local/verification/residential-front-gardens-v151/clippy-placement-mask.log) · [Driveway test](../../local/verification/residential-front-gardens-v151/drive-tests.log)
