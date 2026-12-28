# Fitted town equipment

Houdini is an offline workshop. The game uses the checked-in
[`town-fittings-v1.bin`](../../assets/kits/geometry/town-fittings-v1.bin)
on every platform. Starting a game, opening a save and compiling the Rust
workspace do not launch a Houdini process or read a scene.

## Rebuild

From the repository root in PowerShell, point `$hython` at the installed
executable. The following commands were exercised with Houdini Indie 22.0.508.
Keep personal scenes and exports in the ignored `local/` tree.

```powershell
$hython = 'D:\Program Files\Side Effects Software\Houdini 22.0.508\bin\hython.exe'
$tool = 'tools/houdini/workshop.py'
& $hython $tool --verify
& $hython $tool --scene local/art/town-fittings.hiplc --out local/art/draft.bin
& $hython $tool --from-scene local/art/town-fittings.hiplc --out local/art/draft.bin --verify
```

`--verify` compares every byte and leaves the named binary unchanged. Without
`--out` the command targets the checked-in asset. Omitting `--verify` replaces
the output atomically after validation. Use a fresh scene path when generating
a new catalogue. The generator writes the scene named by `--scene`.

## Edit a fitting

1. Choose a model in `/obj/fit_*`. The object transforms arrange the catalogue
   for viewing only. Each local frame has Y up, the floor at zero and positive
   Z towards the customer. Houdini units are metres. The drawings and the
   packed vertices use millimetres.
2. The amber `stock_*mm` stashes contain closed, named parts grouped by
   bevel width. Insert edits before the corresponding PolyBevel or between
   `assembled` and `triangle_list`. Preserve the primitive `finish` and `name`
   attributes. The preview colour is `Cd`. The downstream nodes triangulate,
   split normals at 49 degrees and bake contact shade with 32 deterministic
   rays per corner. The exporter reads `OUT_FITTING`.
3. For racks, adjust the points upstream of `OUT_SHELVES` as well. Each
   point marks the centre of the front edge at the finished surface height.
   The integer `clear_mm` tuple gives width, depth towards negative Z and
   headroom. Public displays have five rows of six positions. Bulk racks have
   four rows of six positions, three packs deep. The exporter checks actual
   triangles for obstructions and samples contact across the full deck.
4. For beds and chairs, move the point upstream of `OUT_CONTACT` with the
   mattress or cushion. Keep the purpose and quarter-turn heading. The
   point must lie within 1 mm of an upward horizontal triangle. A 90 mm
   square extending 180 mm above it must be clear. The seated or resting
   actor uses that surface and heading in the installed fitting's frame.
   The walking graph retains the approach beside it.
5. For the projection case, `OUT_PICTURE` marks opposite corners of the
   visible image. Keep the opening centred on X with a 2:1 aspect ratio.
   Its depth is the front of the 64 mm case. The exporter checks an 8 mm
   recess and verifies that the opening fits the sightlines used to sell seats.
6. Export the edited scene with `--from-scene`. Carry permanent changes back
   to [fittings.py](fittings.py) and [joinery.py](joinery.py) so a clean
   source export also passes `--verify`. Save the scene locally. Commit the
   original drawings, the exporter and the packed result together.

The header is `SLFIT001`, a little-endian u32 JSON byte count and the UTF-8
manifest. Each entry describes its footprint, shelf volumes, any seat or bed
contact, any picture aperture, vertex count and triangle count. In manifest order, each mesh stores 11-byte corners
(position i16 × 3, normal i8 × 3, finish u8, exposure u8), then triangle
indices (u16 × 3). Winding is converted at the Houdini boundary.
[gauges.py](gauges.py) tests the final quantized geometry.

## Where the equipment goes

The floor planner reserves an oriented service footprint. Bevy uses its
bounds and the room's department to choose a model. The site's architectural
style changes the timber, upholstery and painted finishes. The game applies
the inverse scale to the normals of compact fittings. No placement consumes
a random number or changes a room's route or capacity.

A separate mesh draws actual sale and reserve units in the authored shelf
volumes. The shop's ledger supplies the item, quantity and price. The display
does not create items. A sale, delivery or lost stock replaces the merchandise
under the existing floor root. A render-origin shift moves the whole root.

A cinema uses one moving picture for all screens on the active storey.
The case and the picture share a single placement transform, including at
ceiling hangers. The local power supply and venue closure control playback.
The game draws the animation locally without an external movie or decoder.

```powershell
python -m unittest discover -s tools/houdini -p test_workshop.py
cargo test --locked -p bevy_client --lib -- non_grid::interior:: sync_active_non_grid_interior
cargo test --locked -p sandbox_world --lib -- town_business::
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 573114 --visit town-grocery --kit survey --hour 14 --camera-mode archviz
```
