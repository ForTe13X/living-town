# Fitted town equipment

Houdini is an offline workshop. The game uses the checked-in
[`town-fittings-v1.bin`](../../assets/kits/geometry/town-fittings-v1.bin)
on every platform. Starting a game, opening a save and compiling the Rust
workspace do not launch a Houdini process or read a scene.

## Rebuild

Start in ordinary Python at the repository root. An unchanged catalogue can
be checked and written without starting Houdini. The launcher looks for
`hython` through `HFS`, then `PATH`, then installed Windows builds. Use
`--hython` to pin the version. These commands use Houdini Indie 22.0.508.

```powershell
$tool = 'tools/houdini/workshop.py'
$hython = 'D:\Program Files\Side Effects Software\Houdini 22.0.508\bin\hython.exe'
python -B $tool --hython $hython --dry-run
python -B $tool --hython $hython --out local/art/draft.bin
python -B $tool --hython $hython --verify --out local/art/draft.bin
```

The first command lists drawings that need a cook. The second builds a
validated draft. The last recooks all drawings and compares every byte
without writing to the output. Omitting `--out` targets the checked-in kit.
A normal build replaces the output atomically only when its bytes change.

The single disposable file `local/cache/houdini/town-fittings.cache` holds
the last validated kit and the fingerprints of its drawings. An edit to
one drawing recooks that fitting. Changes to shared operators, finishes,
gauges or the selected Houdini build invalidate the whole catalogue.
`--full` forces a fresh cook. Keep shared Houdini environment changes in
mind when comparing installations, and use `--verify` before publishing.

Keep personal scenes and exports under ignored `local/`. Choose an unused
scene filename when exporting. Both commands below process the entire
catalogue. Loading an edited scene leaves the drawing cache intact.

```powershell
python -B $tool --scene local/art/town-fittings.hiplc --out local/art/draft.bin
python -B $tool --from-scene local/art/town-fittings.hiplc --out local/art/draft.bin --verify
```

To work on a small set of fittings, pass the same names to `--only`
when exporting and importing. For example, this scene contains just the
basin and the drawer, arranged together near the origin.

```powershell
$edit = @('--only', 'basin', 'cold_drawer', '--out', 'local/art/pair.bin')
python -B $tool @edit --scene local/art/pair.hiplc
# Edit and save the two objects in Houdini.
python -B $tool @edit --from-scene local/art/pair.hiplc
python -B $tool @edit --from-scene local/art/pair.hiplc --verify
```

A new draft inherits the other fittings from the shipped kit. Further
edits preserve the other entries in the draft, including prior scene
edits. The workshop checks the complete assembled kit before writing.
With `--only`, verification recooks just the selected entries. Omit
`--only` to verify a complete scene or a full set of drawings. Subset
edits leave the drawing cache intact.

The launcher runs one supervised process with a private temporary directory
under `local/tmp/` and defaults to eight Houdini threads. Set
`HOUDINI_MAXTHREADS` to adjust the limit. You can still run the workshop
directly with `hython` when working inside a configured Houdini session.

## Export without restarting Houdini

Open a workshop scene. Select one or more `/obj/fit_*` objects or nodes
inside them. Run this from a Python shelf tool or the Python shell, with
the root set to your working copy.

```python
import sys
from pathlib import Path

root = Path(r"E:\Dev\survival-lab")
tools = str(root / "tools/houdini")
if tools not in sys.path:
    sys.path.insert(0, tools)
import workshop

draft = root / "local/art/draft.bin"
print(workshop.export_selected(draft))
```

The command reads the current nodes, including unsaved edits. It returns
the fitting names in catalogue order, even if several selected nodes
belong to the same object. It leaves the scene, selection and playhead
in place. Empty, unrelated or unknown selections fail before publication.
Use `workshop.export_selected(draft, verify=True)` to compare without writing.

The live session keeps the loaded catalogue and the last fully checked
kit in memory. It reads the current selection and draft on every export.
Changes to the measurement plan, light assignments or finishes invalidate
all checks. A change to the metadata or mesh of any pull-out bed component
rechecks the complete three-part sweep. Edits elsewhere skip that sweep.
If you edit the Python recipes, reload the edited modules and `workshop`
to pick up the new drawings. Run command-line verification before
publishing a complete scene or kit.

## Play the draft

Export a complete kit once and launch the client from your working copy.
Use the same draft path in Houdini and in the client.

```powershell
& "$env:CARGO_TARGET_DIR\release\sandbox.exe" --seed 42 --fittings-draft local/art/draft.bin --watch-fittings
```

Leave the room open. Select the changed fittings in Houdini and run
`workshop.export_selected(draft)` again. Check the game log for the new
BLAKE3 digest and revision. The client checks the file about three times
per second and rechecks its contents every four seconds even when the
size and modification time match. Identical exports keep the current room.

The first file must be valid to start play. A later missing, partial or
incompatible export leaves the last good kit visible. Fix the reported
problem and export again. If an older scene is missing a node, use the
reported object name with `--only` and `--scene` to build a comparison
scene in a new file before bringing over your edits.

Omit `--watch-fittings` for a reproducible single export. Omit both
options to use the embedded kit. A draft has no effect on the save path
or the published asset. The client logs the path, model count, triangle
count and digest on load.

Each file must be a complete kit of at most 64 MiB with the same catalogue,
finish slots and floor reservations as the executable. The client checks
envelopes, exposure, winding and closed edges before rendering. Keep using
the workshop checks for shelf guides and assembly fit.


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
   four rows of six positions, three packs deep. The scale and
   packing table in [handling.py](handling.py) each have one row of six
   positions, also three deep. The exporter checks actual triangles
   for obstructions and samples contact across the full deck.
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
6. For rotating machinery, keep the fixed casing upstream of `OUT_FITTING`
   and the entire rotating assembly upstream of `OUT_SPINDLE`. The point
   in `OUT_DRIVE` locates the axle. Set its integer `axis` to 0, 1 or 2
   for X, Y or Z and its signed `rpm` to a nonzero value between −180 and
   180. Play the timeline on `MACHINE_PREVIEW`. The exporter reads both
   solids upstream of that preview, so any current frame is safe to export.
   The gauge checks that the shaft touches a bearing and the box enclosing
   its full revolution clears the casing and the reserved work bay.
7. Each staffed machine has two `panel_marks` points in ascending X order.
   Place these above the button faces in a front elevation. The
   `project_onto_controls` wrangle casts from positive Z onto the finished
   casing and writes both contacts to `OUT_HANDS`. A miss, contact on a
   moving part or approach through the shaft sweep fails the build. Leave
   room for the palms in front of the panel.
8. Put each `streams` point in the clear gap between a nozzle and the
   surface that catches its water. Set `radius_mm` on that point.
   The `measure_drop` wrangle intersects the finished geometry above
   and below the point. `OUT_WATER` supplies the nozzle position, impact
   height and radius. The exporter checks both faces and tests the whole
   stream for obstructions after rounding to millimetres.
   For a shower or bath, add a `stand` point at the heel line on the tray
   and face it toward local +Z. Houdini casts down across a 468 mm lane
   from there to the front of the fitting. `OUT_ENTRY` records the
   limits and maximum height of a rim. For an open tray, it records the
   last level tread and the far edge of the bevel at the tray height.
   The exporter checks 32 support points for the soles and 144 points on
   three circles up to 284 mm radius. This leaves room to pivot in the
   widest shoes on the tallest resident rig. Keep the plug
   and drain outside the turn. Move the head and controls to the
   reachable end of a bath as a unit. The packed rim supplies the
   approach distance and lift for each step. Record both directions
   with a resident and check `rim_crossing` in `world-observation.json`.
   The report projects a sole polygon through each foot joint and
   samples the limb axes. It cannot prove clearance of a skinned mesh.

   A rinse rail shares the washstand's approach. Centre its footprint
   between the washstand and the drain. Keep the plate above the mirror,
   the chase behind the cabinet and the drain on the approach. The
   standing mark rests on the floor panel. When the approach starts
   inside the measured edge, the character turns in place. Use
   `--visit grid-rinse` to try the tap and the overhead supply in turn.

9. Use `OUT_PADS` for a round support on a hob, plate, pan or tool.
   Place the point over the contact and set its radius in millimetres.
   The vertical ray measures the finished surface. Validation samples
   the disk and checks the clearance above it. The roles are `hob`,
   `food` and `grip`. Keep the handle and blade clear of the food.
10. Build the moving assembly as `OUT_PANEL` in the closed position.
    Use one travel axis on `slide_handle`. Set `rise_mm` for a shutter
    in front of a fixed shelf or `extension_mm` for a drawer. For a
    drawer include the shelf in the moving assembly and mark its usable
    area at rest. The front ray finds the finished grip in `OUT_SLIDE`.
    The exporter checks the full sweep, support and pickup clearance
    from the front or above. Scrub `PANEL_PREVIEW` from zero to two
    seconds. Export checks five samples against game travel and verifies
    that animation leaves the packed mesh unchanged.
11. A pad named for another fitting carries that model. Both cupboard
    variants accept `cooktop` and `refreshments` on the slab. The exporter
    reads the receiving model's footprint, samples 117 bearing points,
    checks for collisions in 580 mm of clear space and rejects overlapping
    placements. Keep each module's origin at the base of the case.
12. Give each glass part a unique name. Use `opal` for a reading lamp,
    `frost` for a task light and `etched` for a landing light.
    The `measure_shades` wrangle finds its finished
    faces by primitive name and writes their bounds to `OUT_LIGHTS`.
    Leave space between shades of the same finish. After rounding, each
    glass triangle must belong to exactly one shade and fill its measured
    bounds together with the other triangles of that shade. The game uses
    those faces for the glow and fits the light with the furniture.
    Check the circuit in play. Occupying the bed or using the work surface
    should turn it on when the site has electricity. Landing lights work
    on the same district circuit while a person uses the stairwell.
13. For a vanity, keep the low splash, bowl, tap and controls upstream
    of `OUT_FITTING`. Call `wall_mount()` before drawing the tall liner,
    mirror and task light. They share `OUT_WALL` and the assembled preview.
    Check the two outputs separately. The outlet must work with either
    installation and no glowing glass may remain on the low unit. An older
    scene without this split needs the new drawing before re-export.
14. Export the edited scene with `--from-scene`. Carry permanent changes back
   to [fittings.py](fittings.py), [machines.py](machines.py),
   [handling.py](handling.py), [household.py](household.py), [cookware.py](cookware.py),
   [breakfast.py](breakfast.py), [trundle.py](trundle.py), [bedroll.py](bedroll.py)
   or [joinery.py](joinery.py) so a clean source
   export also passes `--verify`. Save the scene locally. Commit the
   original drawings, the exporter and the packed result together.

The header is `SLFIT001`, a little-endian u32 JSON byte count and the UTF-8
manifest. Each entry describes its footprint, shelf volumes, any seat, standing or bed
contact, any picture aperture and both machine control coordinates in
millimetres where present. Each optional `jets` row holds five signed
millimetre measurements in the order X, outlet Y, Z, impact Y and radius.
A standing contact includes a `sill` triple with the inner and outer Z
limits of the raised rim and its height above the floor in millimetres.
An open tray uses the last full-width tread and the outer limit of
the bevel for the two Z coordinates, followed by the tray height.
Each optional `pads` row gives a role, X, Y, Z and radius in millimetres.
Each optional `lights` row gives a mode (`reading`, `task` or `landing`) and the
lower and upper XYZ corners of a shade in millimetres.
The entry also gives vertex and triangle counts.
In manifest order, each mesh stores 11-byte corners
(position i16 × 3, normal i8 × 3, finish u8, exposure u8), then triangle
indices (u16 × 3). At most one of `drive`, `slide` and `wall` may split a mesh.
Its zero-based `vertex` and `triangle` indices start the spindle, panel or
wall attachment. The two parts share no indices. Houdini winding is
converted during export.
[gauges.py](gauges.py) tests the final quantized geometry.

## Where the equipment goes

The floor planner reserves an oriented service footprint. Bevy uses its
bounds and the room's department to choose a model. The site's architectural
style changes the timber, upholstery and painted finishes. The game applies
the inverse scale to the normals of compact fittings. No placement consumes
a random number or changes a room's route or capacity.

The same installed pieces feed both the room mesh and the live controls.
A window, doorway or freestanding placement leaves the low cabinet in use
without its upper liner, mirror or light. Town interiors check the full
back of the cabinet against partitions and the façade's actual openings.
Grid interiors share the glazing check with kitchen wall accessories.

A water outlet follows the fixture's transform and the room's water
supply. The live claim identifies the occupant, address, level and service.
The stream begins at the outlet and accelerates until it hits the measured
surface. Inspect a generated fitting with `--visit town-clinic-basin`,
`--visit town-apartment-shower-1` or another matching role, fitting and
storey. The visitor walks through the door and takes the stairs. A missing
fitting cannot be created by a visit.

A tall fridge lifts a hatch to uncover the selected item. An under-counter
fridge pulls out the shelf with the item on it. Each hand follows its own
target. The food clears the opening before the return stroke. Ending a
collection, including a loss of power, closes the assembly.

For a kitchen, the burner supports a skillet or saucepan. The runtime
measures the bottom ring on the rounded mesh and fits that ring to the
burner. The pan and turner each have a grip. Both the visible utensils and
the person's hands use the same transforms and elapsed time. At a dining
place, the plate's surface supports the current serving. Use
`--visit town-breakfast --hour 7` or `--visit grid-breakfast-1 --hour 7`
to follow a resident from their fridge to a place at the table.

For a separate seat, model the front toward local −Z, with the chair
origin at floor level. `side_chair` and `breakfast_table` share the seat
in [fittings.py](fittings.py). Keep `OUT_CONTACT` on the cushion.
The front points toward the diner's plate even when entry is from the side.
`place_setting` stands on the 750 mm high round or trestle top. The setting
centre sits 295 mm from the centre of its table cell toward the chair.
Its entire mesh must stay within one quarter of the round top and clear
both ends of the trestle. The plate uses that chair's meal, so the other
settings can remain empty. The compact table carries its own setting.
In the combined models, finish the table before calling `place_chair`.
Houdini keeps the fixed faces in `OUT_FITTING` and the chair in
`OUT_CHAIR`. For a standalone chair, the entire fitting moves. Scrub
`CHAIR_PREVIEW` to check the pull along local +Z. `OUT_REST` holds the two
contact points projected onto the backrest. Each grip must touch the
finished wood with clearance behind it. The cook checks the full stroke,
the fixed tableware and the cushion independently. The preview and the
game read the same travel distance in millimetres.


The padded board in `lap_tray` takes a detachable `place_setting`. Keep
the 318 × 262 mm footprint supported by the inset and clear of the rim,
posts and pulls. A tray is visible only during a meal on a usable lounge
seat. Leave the television stand, side cabinet and coffee table in place.

The spoon carries two projected pads. `bite` locates the small level
surface inside the bowl. `grip` locates the finger contact on the handle.
Keep both clear along their vertical projections. The eating motion
follows those points from the serving to the seated diner.

The three moving and fixed parts of the bed in [trundle.py](trundle.py)
share one centreline.
The `daybed` and `bed_leaf` sleep contacts set the raised leaf height.
Keep the two `pillow` probes on the centreline, rear first. Houdini
intersects them with the finished mesh. The game uses their midpoint
and slope to position the back of the head. The export checks both
sides of the skull against the quantized triangles to within 2 mm.
Keep the `bed_sled` lift pad at the height of both rails. The carriage
rests 10 mm inside the cell and slides until its back edge clears the
bed by 7 mm. Its folded leaf clears the pull by 4 mm. The export check
sweeps the carriage through the bay and tests both rails under the lift.

For a single bed, double bed or hospital trolley, call
`Drawing.sleep_surface(x, y, z, pillow_z)`. In millimetres, the first
three values locate the pelvis. Put `pillow_z` under the back of the
skull on that same sleeping line. The two probes lie 50 mm either side
of it along the bed. The double bed has two cushions and a cabinet.
Moving the probes to the other cushion without moving the pelvis
fails the check even if both probes hit fabric.

In play the accepted approach determines the entry side. The solver
reads the finished top along the sleeping line, including the runner,
piping and the rise at the foot rail. The resident turns the shoes away,
sits on the open edge, lifts both feet, then pivots and reclines. Check
the feet, knees and head through the turn as well as at rest. Run
`cargo test -p bevy_client --lib explorer_figure::operator::tests::rest`
after changing any of those surfaces.

The [bedroll](bedroll.py) lies with its long axis between two adjacent
walkable cells. Its 754 × 1954 mm footprint fits inside the 760 × 1960 mm
envelope tested by the room survey. Keep the embroidery and closure tabs
outside the central weight-bearing strip. The quilt takes the pelvis at
96 mm. Use the same paired probes for the pillow as on the daybed.
The gauge checks their height and fore-aft distance relative to the pelvis
on each model. A change in mattress thickness moves these contacts together.

The `stair_light` has a 96 mm deep case. Place its flat back against
the stair lining and face local +Z into the opening. The same placement
drives the visible case and the measured glass. A through view includes
the turn above the half-landing and the next landing. The plan keeps
the whole housing inside the open shaft on either type of stair.

A `linen_bridge` above the head of a bed keeps the original shelf's
facing. Its opening looks towards local −Z. Its two stocking volumes
are 730 mm wide, 420 mm deep and 130 mm high. The decks sit 20 mm and
186 mm above the bottom of the case. The top remains at the 2020 mm
height specified by `BedroomStorage::CROWN_MM`, so a change in case
height moves the decks. Check both sides of the bed when the cabinet
and bed have different approaches.

The renderer places one row of goods along the front of each raised
deck. It fits each unit by all three measured dimensions. Only a
transfer needs a hand contact. The hand uses the closest triangle
to the middle of the unit's front, on the arrangement before removal
or after return. Test both directions and an empty shelf.

Inspect a failed export in the named object. The coordinates of a collapsed
triangle in the diagnostic are the quantized corners in millimetres.
Leave enough material between two bevels for distinct corners to survive
rounding.

A separate mesh draws actual sale and reserve units in the authored shelf
volumes. The shop's ledger supplies the item, quantity and price. The display
does not create items. A sale, delivery or lost stock replaces the merchandise
under the existing floor root. A render-origin shift moves the whole root.

A cinema uses one moving picture for all screens on the active storey.
The case and the picture share a single placement transform, including at
ceiling hangers. The local power supply and venue closure control playback.
The game draws the animation locally without an external movie or decoder.

An industrial workshop gets the equipment of the tenant operating at
its address. A single mesh serves all the matching spindles on a floor.
The game advances each spindle from the claimed job's elapsed simulation
time. It accelerates from rest and brakes to a whole number of turns.
No active job means the machine is still. The workshop consumes inputs
and issues products through the same ledger that supplies the racks.

The planner checks the operator's approach before assigning processing
stations. It assigns the other benches to receiving or dispatch using
walking distances to stores and the exit. The available space on the
scales, packing tables and bulk racks limits each material independently.
An empty column stays assigned to its product. Opening stock and freight
orders aim to cover eight hours per installed machine within those limits.
A consignment that can only partly fit is billed for the accepted units.

The visits below select an existing workshop by trade and floor. A suffix
such as `-1` asks for the first floor above ground. Use the fixture key
to start a working hour. Leaving the post cancels the job.

| Visit | Equipment |
| --- | --- |
| `town-bakery` | Double oven with a planetary mixer |
| `town-mill` | Feed hopper with a fluted roller |
| `town-textile` | Loom with a cloth take-up beam |
| `town-machine` | Lathe with a three-jaw chuck |
| `town-dairy` | Cream separator |
| `town-soap` | Kettle with a paddle mixer |
| `town-power` | Relay switchboard |
| `town-sanitation` | Service basin and cart |

```powershell
python -B -m unittest discover -s tools/houdini -p "test_*.py"
cargo test --locked -p bevy_client --lib -- assembly_view::fittings:: non_grid::interior:: sync_active_non_grid_interior
cargo test --locked -p sandbox_world --lib -- town_business::
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 573114 --visit town-grocery --kit survey --hour 14 --camera-mode archviz
```
