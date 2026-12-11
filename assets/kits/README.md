# Visual kits

The sandbox ships with Weathered Coast (`coastal`) and Survey Workshop (`survey`). They share fixture roles and have different palettes and assembly details. The project supplies both kit definitions, the survey lantern and the geometry of the courtyard props. The survey crates use scanned wood from Poly Haven.

To make a kit, copy either manifest, change its `name`, and edit the entries under `styles`. Keep all of the roles in the manifest. Pass the copy's path to `sandbox --kit`.

- `color` and `accent` are sRGB triples with each channel from 0 to 1.
- `size` gives the width, height, and depth of procedural parts in metres on the X, Y, and Z axes. The generator supplies terrain and structural footprints.
- `variant` selects `plain`, `planked`, or `ribbed`. Omitting it selects `plain`.
- `model` is an optional scene for `tree`, `relay`, `cot`, `table`, `chair`, `shelf`, `counter`, `lamp`, `courtyard_condenser`, `market_crates`, `wall_print` or `parlor_rug`. Kits can omit the courtyard, print and rug roles to use procedural furnishings.
- `apartment_floors` optionally overrides four sRGB colors for exposed upper apartment floors. Use `circulation` for halls and vestibules, `wet` for ceramic kitchen and bathroom tile, `living` for boards, and `sleeping` for a muted bedroom finish. Kits without this section derive the finishes from `styles.floor.color`.

Put a model under `assets/` and enter its path relative to that directory, using forward slashes. For example, the survey lamp uses `kits/models/survey-lamp.glb`. Author scene 0 with one unit per metre, +Y up, and the base centred at the origin. Keep furniture within its tile footprint to leave room for circulation. The same entry retains its procedural appearance for distant views and while a model loads. A model carries its own materials and dimensions.

The CC0 options evaluated for replacement roles include chairs and tables from [Kenney’s Furniture Kit](https://kenney.nl/assets/furniture-kit) and trees from [Quaternius’s Ultimate Stylized Nature Pack](https://quaternius.com/packs/ultimatestylizednature.html). Normalize an imported model’s pivot and scale before exporting its glTF scene. Original or generated imagery can supply the textures on that mesh.

## Field materials

The field linen, prairie understory and woodland bough are original generated textures. The linen is shared by clothing and folded goods. The understory atlas contains grass, bloom, reed and fern silhouettes. Regional ecology selects their placement. The bough supplies the close woodland canopy. At ordinary camera distance, reducing linen contrast keeps the folds legible. [Material trial and native comparisons](../../docs/evidence/inhabited-worlds.md)

## Measured fixture families

The prep and records stations select a Base or Detailed scene from the fixture catalogue. Local metres are Y-up with the floor at zero and the front toward −Z. Both tiers use one bounds envelope and the same named stock support. The prep family also has two checked seam strips to join the adjacent wash module. Choose a tier in the sandbox with `--fixture-tier base` or `--fixture-tier detailed`. The detailed tier is the default. [Catalogue](fixture_catalog.json) · [Fixture contracts and test procedure](../../docs/evidence/fixture-pool.md)

```powershell
py -3.12 -B tools/art_pipeline/check_fixture_catalog.py --receipt local/fixture-catalog.json
```

## The crane rug

The `parlor_rug` scene is 2.70 × 1.68 m including its fringe and 18 mm thick. It uses 174 triangles and one 1152 × 768 image-generated color texture. The short edges carry tapered linen tassels. The design brief called for two cranes facing over rust-colored cattails on a petrol-blue oval, in the hooked wool of a small-town apartment. Two builds produced identical GLB bytes, and the glTF validator reported zero errors or warnings. Run `py -3 tools/art_pipeline/build_marsh_rug.py --output local/art/rebuilt-rug` to reproduce it. [Production textile](../../tools/art_pipeline/inputs/marsh-cranes.jpg) · [Playable model](models/marsh-rug.glb) · [GPU comparison](../../docs/evidence/comfy-asset-pipeline.md)

## Art above the bed

The survey kit hangs a framed blue heron above the bed in the new shop flats. Its walnut frame, bevel and cut mat form a 1.14 × 0.78 × 0.035 m mesh with 110 triangles. The artwork is an original image-generated linocut design. The embedded production image is a 768 × 512 JPEG. A second build produced identical GLB bytes. Blender imported the scene, and the glTF validator reported zero errors and zero warnings. The art role affects the rendered scene alone. [Production image](../../tools/art_pipeline/inputs/river-heron.jpg) · [Framed model](models/river-print.glb) · [Builder](../../tools/art_pipeline/build_river_print.py) · [Native bedroom view](../../docs/evidence/gallery-bedroom-v38.jpg)

<details>
<summary>Image generation prompt</summary>

Use case: illustration-story. Create one original landscape-format art print to hang over a bed in a modest small-town apartment in an independently developed isometric game. A great blue heron stands among a few copper reeds on the quiet bank of a broad river; beyond are a low wooded ridge, warm ivory sky and muted teal water. Restrained hand-pulled linocut with three or four broad ink shapes, dark charcoal heron silhouette, ochre bank and visible carved marks. Large simple composition legible at postage-stamp scale with the heron as the focal point. A flat, front-facing scan of the illustration filling the entire 3:2 image, edge to edge. No wall, frame, type, letters, caption, border, or signature.

</details>

```powershell
py -3 tools/art_pipeline/build_river_print.py --output local/art/rebuilt-print
```

## Furnishings for occupied rooms

Five production GLBs preserve their source geometry in metres and embed the supplied 1K glTF textures. The packer centres each footprint, seats its lowest vertex on the floor and rotates the chair toward the fixture's working side. Room and fixture roles select the model. Portable goods use the resolved table height. Both asset kits can supply these roles. Repacking from the archived source glTF and relative dependencies reproduced the SHA-256 digests below. [Packaging script](../../tools/art_pipeline/package_neighborhood_furniture.py) · [Poly Haven CC0 terms](https://polyhaven.com/license)

| Playable asset | Artist and source | SHA-256 of GLB |
| --- | --- | --- |
| Walnut dining chair | James Ray Cock, [Dining Chair 02](https://polyhaven.com/a/dining_chair_02) | `9eb2186ac7c812aff40da181cec055c387d92b7da3fe4ec7fc9207a66eebcde6` |
| Painted spindle chair | Kirill Sannikov, [Painted Wooden Chair 02](https://polyhaven.com/a/painted_wooden_chair_02) | `eb8bd751824ac9ddcfae35c28d4a02d8eab372ec661817fafee8a5776f0f6289` |
| Carved nightstand | Kirill Sannikov, [Classic Nightstand 01](https://polyhaven.com/a/ClassicNightstand_01) | `27823ddcad53fd8c51efe90dddfe77c2bfa78cfeae2857eace5fada4bf264e30` |
| Oak side table | James Ray Cock, [Side Table 01](https://polyhaven.com/a/side_table_01) | `7924e19c76b599297007f9131ad82fa18c29a3bd45783bab45fa781d8e2882dd` |
| Leather and oak living-room armchair | Vibrant Nordic, [Modern Arm Chair 01](https://polyhaven.com/a/modern_arm_chair_01) | `96eafaef5e99c8dc9d521d21e264018fa1e05c6957f21f160dc56b1fe4c4f604` |

The armchair measures 0.8203 m wide, 0.9866 m deep and 1.0229 m high. Its two material groups and 8,916 triangles describe the frame, seat and back. A half turn puts the back toward local +Z so the seat faces the fixture's approach. Both kits assign it to individual living-room chair slots. Adjacent sofa sections retain their shared seat and back. The glTF and its seven source dependency files were verified against their publisher MD5s. [1K glTF and dependency checksums](https://api.polyhaven.com/files/modern_arm_chair_01)

Native observations at tick 14 show two fitted chairs in the seed 191 Survey Workshop house and one in the seed 42 Weathered Coast house. Each matched pair used a single executable and save. The simulation observations and save round-trips agreed in both kits. [Player views and native detail crops](../../docs/evidence/living-armchair.jpg)

```powershell
py -3 tools/art_pipeline/package_neighborhood_furniture.py local/art-pipeline/neighborhood-furniture local/art-pipeline/rebuilt-neighborhood
```

The picture house projects an original wetland walk recorded by this sandbox. The 16 × 8 contact sheet contains 128 frames sampled at eight per second. The active asset and module are [the film sheet](models/wetland-reel.jpg) and [the projector](../../crates/bevy_client/src/assembly_view/public_venue.rs).

## Courtyard prop ingredients

| Survey role | Playable scene | Geometry and material provenance |
| --- | --- | --- |
| `courtyard_condenser` | 0.91 × 0.84 × 0.47 m, 614 triangles | Independently modeled feet, casing, side vents and pipes. The front carries an original image-generated fan panel, resampled to 1,024 px. The side and rear are distinct modeled faces. [Condenser GLB](models/courtyard-condenser.glb) · [Production panel](../../tools/art_pipeline/inputs/condenser-front.jpg) |
| `market_crates` | 0.68 × 0.60 × 0.48 m, 792 triangles | Two original open-slat boxes with board-by-board UVs, nailheads and modeled openings. The 512 px diffuse, OpenGL normal and packed ambient-occlusion/roughness/metallic maps are derived from Amal Kumar's *Wood Planks*. [Crates GLB](models/market-crates.glb) · [Source texture](https://polyhaven.com/a/wood_planks) · [CC0 asset terms](https://polyhaven.com/license) |

Both scenes use metres, +Y up, +Z front and a floor-centred origin. Each rebuild from the production inputs reproduced the distributed GLB bytes. Blender imported both models, and the Khronos glTF validator found zero errors and warnings. The Rust generator owns collision, route and save identity. The Bevy client resolves the two fixture roles in the active kit. The fixed-camera visit exercises the modeled props under the same conditions as their procedural counterparts. [Model builder](../../tools/art_pipeline/build_court_props.py) · [Blender camera and render recipe](../../tools/art_pipeline/render_court_prop.py) · [In-game comparison](../../docs/evidence/court-fixtures-v35.jpg)

```powershell
py -3 tools/art_pipeline/build_court_props.py --output local/art/rebuilt-court
blender -b -noaudio -P tools/art_pipeline/render_court_prop.py -- local/art/rebuilt-court/courtyard-condenser.glb local/art/rebuilt-court/condenser.png
```

The texture refinement trial and the single-view mesh experiment used original inputs and were evaluated against known images and held-out angles. The retained assets use the original fan panel and the individually modeled slats. [Model comparison, measurements and GPU workflow](../../docs/evidence/comfy-asset-pipeline.md)
