# Living-room cabinet compositions in v137

Reading, catchall, and stoneware groupings fit the rear-left of the existing living-room side cabinet. They draw on arrangements documented by interiors magazines and housing agencies. The room's signed furniture and contacts decide which recipe belongs there. The building's regional design school sets the shape and material family, and a separate draw selects one of its two tones. [Interior reference library](../interior-reference-library.md) · [Original catalogue](../../assets/kits/models/living137-cabinet-compositions.glb)

## Fit and projection

The generator requires a reachable side cabinet associated with a reachable seat in that room. The cabinet and seating group must agree on the working side. Reading spaces receive books and a small vessel. The cabinet can also receive a reading set in a conversation or media room near reachable shelving. A tray groups stationery or small daily-use items. Dining and some conversation rooms receive a vessel and low bowl. Serviceable rooms use fewer groups. Plant and furniture-top reservations take priority, and wall prints and ledges keep their existing opaque-bay checks. [Worldgen selection](../../crates/worldgen/src/furnishing/living/composition.rs) · [Existing room fit](../../crates/worldgen/src/furnishing/living/decor.rs)

The 18 scenes contain nine shapes and nine original embedded textures. Each mounts on the 720 mm deck at local x = −205 mm and z = +120 mm. Against the exported cabinet and lamp meshes and the live tray dimensions, the smallest deck-edge inset was 64.4 mm, the nearest tray separation was 137.5 mm, and the nearest lamp separation was 150.5 mm. The same clearances apply to all signed cabinet turns. The two tones of a recipe share the shape and use distinct materials. Rebuilding the GLB twice produced identical bytes. [Art builder](../../tools/art_pipeline/build_living137_compositions.py) · [Bevy projection](../../crates/bevy_client/src/assembly_view/dressing/living.rs) · [Measured bounds](../../local/verification/living-compositions-v137/art/composition-geometry.json)

## Variation across homes

The focused regression tested eight properties across seeds 42, 731, and 99173. The detached houses, apartments, and private shop flat contained 19 fitted living rooms and eight cabinet compositions. The examples include all three recipes and design schools, both tones of one school and recipe, all four cabinet turns, and grade and upper placements. The v136 and v137 runs produced equal building plans, furniture addresses, working contacts, walk routes, room zones, and wall decorations. [Worldgen regression](..\..\crates\worldgen\tests\buildings\living_compositions.rs)

Both the archived v128 living-room check and the v137 cabinet regression passed with Cargo. The floor-lamp projection test and strict workspace Clippy passed. [Worldgen log](../../local/verification/living-compositions-v137/worldgen-tests.log) · [Client log](../../local/verification/living-compositions-v137/client-tests.log) · [Clippy log](../../local/verification/living-compositions-v137/clippy.log)

## Native captures

The seed 42 compact media room shows the Arts and Crafts catchall at the signed cabinet and the household's separate working bookshelf. The route and take/return replay matched all 16 signed states. Notebook stock went from three to two and back to three. [In-game catchall](../../local/verification/living-compositions-v137/capture/compact-42/v137/warm/frames/stop-fitted-display.png)

The seed 731 apartment on L2 shows Bauhaus stoneware at the same physical cabinet that supplies a piece of cloth. The route includes two actual stair flights. The player takes the cloth from the front tray, leaving it empty while the stoneware stays on the rear corner, then returns the cloth to the same tray. All 23 signed states and the three custody checkpoints matched. [Native cloth custody](../../local/verification/living-compositions-v137/capture/same-cabinet-cloth-custody.png)

The seed 42 premium reading room shows the Bauhaus book stack and cup. The capture from the live pencil shelf shows the cabinet past the cutaway wall. The walkthrough matched all 26 signed states. [In-game reading group](../../local/verification/living-compositions-v137/capture/premium-42/v137/warm/frames/stop-shelf-item-in-hand.png)

The three matched tours covered 65 signed states, 866 frames, and 1,385,600 decoded PCM samples per version. The movement, timed events, and stock transfers matched. The bytes of each initial, stock-checkpoint, and final save matched after normalizing the generator version. [Matched native screenshots](../../local/verification/living-compositions-v137/capture/native-living-composition-comparison.png) · [Native comparison data](../../local/verification/living-compositions-v137/capture/native-composition-verification.json)

The v136 compact home saved game retained its earlier cabinet decor in the v137 executable. Saves, states, notebook transfers, and 396,800 decoded PCM samples matched exactly. The archived replay matched 184 of 248 raw frame hashes and seven of nine held PNGs. Each of the two remaining held images differed by one pixel with a one-unit channel difference. [Archived replay](../../local/verification/living-compositions-v137/capture/historical-native-verification.json)

All eight serial launches selected DX12 on the docked RTX 4090 and recorded no hardware or renderer alerts. A scripted camera turn early in the upstairs tour was rejected. The successful repeat used the ordinary camera with the same stair, route, and stock interactions. Seven launches completed full captures. The peak measured GPU temperature was 36.28 °C across 704.06 seconds of launches. [Guard receipts](../../local/verification/living-compositions-v137/capture/guard-summary.json)

## Reproduce

```powershell
cargo test --locked -p worldgen --test living_compositions --test domestic_living_rooms
py tools/art_pipeline/build_living137_compositions.py --output local/verification/living-compositions-v137/art-rebuild
```
