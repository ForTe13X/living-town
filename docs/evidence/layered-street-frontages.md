# Layered planting for ordinary street frontages

The Metro apartment from the residential-walk replay used six matching block-shaped shrubs and two solid green planter tops. The ordinary house used the same block profile. The print room's old window boxes could appear anywhere along a qualifying wall, even without confirming a window.

The new fit starts at the original grade entrance and checks for an exterior wall against a room and a connection to the street sidewalk. It builds short planting groups in the adjoining private grass cells. Each cell is checked against doors, the front walk, parked vehicles, driveways, planted beds and other site-owned surfaces. A clipped shrub, a rounded flowering shrub and low foliage make a stepped group. An entrance container may mark the strongest position on one side. The combined widths, depths and heights of the model and its container fit the allotted cell. Existing storefront apertures determine where a narrow window trough belongs, with brackets behind the box and foliage below the actual sill.

The Chicago Bungalow Association describes low foundation planting that frames the facade, with small repeated groups and higher accents. The coordinated evergreen and flowering profiles follow that scale. The purchased Botaniq and Geo-Scatter studies informed the shared ground pivots, separate crown layers, and the ordering of tall plants before low growth. The six delivered meshes are original. Each pair of detail levels has the same soil pivot and a measured width and height. [Chicago Bungalow Association landscape guidance](https://www.chicagobungalow.org/landscaping) · [Local garden and plant pipeline study](../blender-pcg-study.md)

[Placement rules](../../crates/bevy_client/src/assembly_view/frontage/planting_fit.rs) · [Bed and container assembly](../../crates/bevy_client/src/assembly_view/frontage/planting_view.rs) · [Original mesh build](../../tools/art_pipeline/build_frontage_plants.py) · [Bounds, triangles and deterministic-bake report](../../local/verification/frontage-plants-v199/art/asset-audit.json)

## Measured fit

The seed 42 metro and seed 20261117 village surveys tested 102 ordinary frontages. The fitter placed 429 plants at 75 addresses, including 48 apartments, 24 houses and three shops. Each result reproduced exactly under reversed traversal. The featured Metro apartment has a single clay entrance pot, two clipped shrubs, one rounded flowering shrub and four lower plants. The featured house has five plants, including one in a container. All sampled placements had an owning wall, compatible grass and clear circulation. [Placement census and controls](../../local/verification/layered-frontages/placement-census.json)

The six foliage meshes share the same ground-pivot convention and fit their measured envelopes at both detail levels. The largest near mesh has 1,944 triangles. The corresponding mid mesh has 456. All six files rebuilt byte for byte and passed glTF validation. Seven focused placement, clearance and window-sill tests, workspace formatting and strict Clippy passed.

## Native gameplay

The Metro apartment and detached house in seed 42 used their v198 layouts. The seed 731 print room used its original v191 replay. All three players approached from the existing sidewalk, opened the door once and walked through it. The shop's new boxes sit beneath visible display-window sills. In the apartment and house, the high and low plant groups sit in mulched beds with the terracotta entrance pot on one side.

The matched runs have identical starts, observed routes, final saves, timed cues and decoded game audio. Every captured frame had a GPU readback. The updated replays contain 241, 117 and 312 frames at 1440 × 900 and 15 fps. The RTX 4090 used DX12 throughout, with no new display or hardware events. [Matched gameplay stills](../../local/verification/layered-frontages/frontage-planting-before-after.png) · [45-second gameplay reel](../../local/verification/layered-frontages/layered-frontages-gameplay.mp4) · [Native comparison](../../local/verification/layered-frontages/native-match.json)
