# Fitted factory workcells in v122

## Solid fittings and clear work areas

The workcell fitter starts with the signed machine footprint, operator, receiving and personnel thresholds, stockroom, stairs, and every legal working side of the existing shelves. An intake and discharge support can fit beside the machine as a pair. The fit keeps all other previously reachable squares accessible and preserves the shortest routes from each entry and operator to the existing working sides. A machine with tight clearances gets floor markings and an open surround. The player's collision and the worker plan use the same solid support slots.

![Measured workcell plans for two wood halls, a textile mill and a food processing hall](../media/factory-workcells-v122.png)

Across seven generated halls, 34 solid supports fit while 4,896 checked shortest distances matched v121. The three sector types and all four inward headings are represented. Two textile plans have different equal-length shortest paths. The saw and short planer get supports in the three sampled wood orientations. The longer planer uses the clear floor variant. Every original fixture address and facing, machine envelope, shell and doorway matched the paired plan. [Fitting and collision](../../crates/worldgen/src/regional/industry_site/workcells.rs) · [Geometry tests](..\..\crates\worldgen\tests\regional\factories.rs) · [Signed plan exporter](../../crates/worldgen/examples/factory_workcell_plan.rs)

Wood uses painted steel roller trestles and worn concrete. Textiles use ash spool cradles and a dry working finish. Food uses a lipped stainless transfer table and a washable floor. The three original assemblies measure 0.785 × 0.741 m, 0.838 × 0.7195 m, and 0.864 × 0.755 m in plan. All three GLBs reproduced byte for byte from their CPU art recipe. The side supports are empty equipment. Actual intermediate goods travel in a worker's custody from one machine to the next, and the existing shelves hold the finished stock. [Art recipe](../../tools/art_pipeline/build_factory122_supports.py) · [Sector floor and fittings](../../crates/bevy_client/src/assembly_view/industry/workcells.rs) · [Material transitions](../../crates/sandbox_world/src/stock/production.rs)

## Native production relays

Each matched visit starts from an ordinary save with a worker carrying raw material. The observer checks the real custody, signed operating contact and production count at each step, ending on the extra finished item in the original bin. The worker and clock follow the normal simulation throughout. [Production observer](../../crates/bevy_client/src/site_observation/route/factory_work.rs)

| Site | First operation | Finishing operation | Finished stock |
| --- | --- | --- | --- |
| East-facing wood mill, seed 57241 | Head saw at tick 746 | Planer at tick 763 | A board at tick 793 |
| South-facing wood mill with gallery, seed 191 | Head saw at tick 1007 | Planer at tick 1025 | A board at tick 1053 |
| Textile mill, seed 21013 | Winder at tick 493 | Loom at tick 510 | Cloth at tick 524 |
| Food plant, seed 57241 | Kettle at tick 195 | Filling line at tick 220 | Preserves at tick 230 |

| Workcell at its real operating tick | v121 | v122 |
| --- | --- | --- |
| Head saw on the active wood floor | ![Working head saw on the original floor](../media/factory-wood-cell-v121.jpg) | ![Working head saw with side trestles and a marked footprint](../media/factory-wood-cell-v122.jpg) |
| Winder and nearby loom | ![Original winder and loom positions](../media/factory-textile-cell-v121.jpg) | ![Winder and loom with spool cradles and distinct work areas](../media/factory-textile-cell-v122.jpg) |
| Kettle and its original apple rack | ![Active kettle with the apple rack](../media/factory-food-cell-v121.jpg) | ![Kettle with stainless side tables and the washable working floor](../media/factory-food-cell-v122.jpg) |
| Rotated mill from the inspection gallery | ![Original view from the steel deck](../media/factory-wood-gallery-v121.jpg) | ![The same steel deck view over the fitted grade floor](../media/factory-wood-gallery-v122.jpg) |

All 16 production checkpoints and the observed operator, custody, and stock events matched. Three terminal saves matched byte for byte after normalizing the generator field. The textile save differs in the two coordinates of one bystander, from `(46304, -205271)` to `(46305, -205272)`. The gallery deck obscures part of the rotated mill's grade fittings. These fixed-camera captures were silent.

The eight serial native captures used the docked RTX 4090 on DX12. Peak reported temperature was 38.48 °C and no new hardware or display alerts appeared. The two focused factory tests and strict workspace Clippy passed. The broader factory test includes 246 factory sites across five seeds and checks the preserved road mouth, machine footprints and reachable departments.
