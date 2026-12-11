# Working hospital lifts in v131

Generated inpatient campuses can fit a 2 × 3 m lift shaft beside the rear public spine. The fitter checks the same footprint on every occupied plate, keeps two walkable lanes past the opening, and preserves the original stair and care routes. The shaft is physically open between stops and has a roof above the top storey. Each level records its own hall, gate and cabin contacts. [Shaft fitter](../../crates/worldgen/src/regional/hospital/lift.rs) · [Route regression](..\..\crates\worldgen\tests\buildings\hospital_lifts.rs)

![Measured hospital plans, signed lift landings and sections through four- and five-stop shafts](../media/hospital-lift-plans-v131.png)

| Generated hospital | Stops | Grade hall → gate → cabin |
| --- | --- | --- |
| Seed 42 at `(55635, -192124)` | 0–3, facing south | `(55634, -192168)` → `(55634, -192169)` → `(55634, -192170)` |
| Seed 13781 at `(38188, -220443)` | 0–3, facing west | `(38232, -220444)` → `(38233, -220444)` → `(38234, -220444)` |
| Seed 731 at `(33563, -198538)` | 0–4, facing west | `(33607, -198539)` → `(33608, -198539)` → `(33609, -198539)` |

The blueprints plot the actual walls, doors, slab openings, bedside fixtures, protected walking lanes, and retained stair contacts. The sections use 3.2 m between floors. The three examples give 13 independently drawn floor plans. [All 13 landings](../media/hospital-lift-all-storeys-v131.png)

Press **E** at the signed landing to call the car, then **E** again when the doors open to board. Select a served floor with its number key or move one floor using **Page Up** or **Page Down**. Press **E** to leave at the dock. The lift carries the player. A closed or empty landing blocks ordinary walking, and the car keeps its passenger while the exit is occupied. The engine saves the car, its pending calls and the exact progress of an occupied trip. The original brushed-steel gate and cabin use the same position as the simulation. [Runtime and save state](../../crates/sandbox_world/src/hospital_lift.rs) · [Original asset recipe](../../tools/art_pipeline/build_hospital131_lift.py)

## Installed layout context

The local survey found 568 room records with explicit elevator labels across 4,065 paired headers and 9,545 building records. The median was 12 m², the most common rectangle was 3 × 4 m, and 63 records measured 2 × 3 m. The two named hospital records in the survey had no explicit elevator or shaft room labels. The new shaft uses the clear footprint of the generated hospital. [Local measurement](../../local/verification/hospital-lift-v131/installed-lift-benchmark.json)

## In-game rides and stair controls

![Seed 42 native cutaways showing the closed landing, the open landing, and the occupied cabin rising through the shaft](../media/hospital-lift-seed42-v131.jpg)

In seed 42 the player called at grade, rode to level 1, reached the nursing station, then rode back down. The first cutaway exposed a moving cabin above the visible shaft. In the final capture the far shaft siding and guides extend beside the car during travel. The same camera shows the lift and retained stairs as separate routes.

![Rotated seed 13781 shows the locked empty landing, the car arriving on a hall call, and the player returning to level two](../media/hospital-lift-seed13781-v131.jpg)

In seed 13781 the player entered from the public apron, took the existing stairs to level 2, and called the empty cabin up from grade. The landing stayed locked as the car moved. After it docked, the player rode to grade and back to level 2. The foreground rail crosses part of the portal in this camera projection. The measured floor plan shows the separate door and stair approaches.

Two matched road-to-nursing stair walks across v130 and v131 agree on all 223 signed positions, 21 timed events and 1,430,400 decoded mono samples per version. The terminal saves match byte for byte after the generator version field is normalized. All four road and outside approach photographs match pixel for pixel. The two entrance pairs differ by one pixel each. Indoor frames around the fitted shaft show the changed floor and cutaway. [Native stair comparison](../../local/verification/hospital-lift-v131/capture/native-stairs-verification.json) · [Native lift trips](../../local/verification/hospital-lift-v131/capture/native-lift-verification.json)

Both cold trips launch a fresh game from the exact in-flight bytes and produce the same arrival save as the uninterrupted ride, byte for byte. The seed 42 arrival photographs differ in 30,435 of 1,296,000 pixels. The cabin and rider occupy the same signed positions, with differences visible in pose and shading between sessions. [Native cold trips](../../local/verification/hospital-lift-v131/capture/native-cold-verification.json)

The eight serial verification runs used DX12 on the docked RTX 4090, stayed on the same boot, peaked at 36.68 °C, and logged zero new hardware or display alerts. Four focused Rust checks and strict workspace Clippy passed. All four original GLBs rebuilt byte for byte.

## Reproduce the plans

```powershell
cargo run --release -p worldgen --example hospital_lift_plan -- 42 55635 -192124 > local/lift-42.tsv
cargo run --release -p worldgen --example hospital_lift_plan -- 13781 38188 -220443 > local/lift-13781.tsv
cargo run --release -p worldgen --example hospital_lift_plan -- 731 33563 -198538 > local/lift-731.tsv
py -3 tools/draw_hospital_lift_plan.py local/lift-42.tsv local/lift-13781.tsv local/lift-731.tsv --out local/hospital-lifts.png --stack local/hospital-lift-all-storeys.png
```
