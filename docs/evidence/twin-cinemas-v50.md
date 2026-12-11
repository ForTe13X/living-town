# Two-screen neighborhood cinemas, generator 50

The distribution stores placed tile stacks and named room rectangles. Those records describe the finished buildings and serve as measurements for an independently designed generator. The smallest of three measured public cinemas in the installed 42.22.2 map has two auditoriums at grade and two projection booths directly above their rear walls. Generator 50 fits this arrangement into ordinary town and metro service blocks. The six- and seven-screen properties supply separate targets for future multiplexes. The earlier compact single-screen venue remains available on smaller properties. [Installed cohort and inclusion criteria](../../local/reports/cinema-comparison/README.md) · [Regional site fitter](../../crates/worldgen/src/regional/venue/cinema_site.rs) · [Floor program](../../crates/worldgen/src/regional/venue/twin.rs)

![The two generated floor plans, showing each auditorium and its upstairs booth](twin-cinema-plans-v50.png)

## Street, rooms and storeys

| Measured feature | Installed small cinema | Generated twin |
| --- | --- | --- |
| Seated rooms | Two at grade, 165 named squares per room | Two at grade, 165 room squares each |
| Rows in one room | Ten consecutive rows, seven mapped chair fixtures per row | Ten rows, 70 fixtures, same bank and aisle widths |
| Cross-section, in squares | 1 seat, 2 aisle, 5 seats, 2 aisle, 1 seat | Same sequence, rotated with the property |
| Projection | Two upstairs booths, 44 named squares each, one window per 11-square front wall | Two 11 × 4 booths, one window each, separate work squares over double-height halls |
| Grade bounds and named area | 22 × 30, 660 named squares | 25 × 27 envelope, 495 room squares. The generated count excludes walls, boundaries, doors and stair openings |
| Immediate neighborhood | Six other outlines within 50 squares, 14 mapped parking spawn rectangles | Six other plans within 50 squares, two marked bays belonging to the cinema |
| Street connection | Secondary road five squares from the named floor. Confirmed paved paths from four ordinary thresholds took 5, 5, 8 and 38 steps | Nine steps from the local curb to one ordinary public door. The road classified in the regional atlas is farther away |

The generated program rotates to match the street. Concessions and washrooms can exchange sides, and entrances to the auditoriums and booths vary. The chair blocks, small booths and two auditorium dimensions stay fixed within this measured family. The fitter currently selects at most one twin per regional world. Nine of eleven sampled regions fit the property. Existing compact cinemas and banks survive in the sampled regions, including both seeds without a twin. A player walked 938 steps across all nine fitted approaches and crossed 40 chunk boundaries. Each entrance restored from a cold save. The measurements describe the sampled sites and two different types of parking evidence. [Installed thresholds](../../local/reports/cinema50/site/installed-approaches.json) · [Generated site sample](../../local/reports/cinema50/site/final-v50.csv) · [Nine connected walks](../../local/evidence/cinema50/site-walks/walks.json)

At street level the installed March Ridge visit reached a pair of dark-framed glazed door leaves and sidelights, with a projecting poster case near the entrance. Three exterior waypoints produced 119 native frames and 1,886,208 nonzero PCM sample values. The generated entrance takes the glazing and poster placement as cues. Its lettered marquee and program artwork are original additions. The generated door has one working leaf and two fixed sidelights. Opening it and returning to the same square leaves the center passage visibly open. The native one-step approach initially made the whole facade disappear. Shortening the projecting readerboard to 1.09 m restored the view of the entrance and player on the last sidewalk square. Other orientations can still place the facade on the far side of the building from the fixed camera. [Installed exterior visit](../../local/reference/runs/cinema50-front-a1e631b0/walk.mp4) · [Installed, previous and revised street views](../../local/evidence/cinema50/front/frontage-comparison.jpg) · [Door action](../../local/evidence/cinema50/front/door-open-check.jpg)

## Directional chair collision

An in-game driver called four methods on the installed runtime's loaded Java squares and its actual player, once per cardinal direction at each of 132 positions. All 70 chair squares had `isFree(false) == false` and `isSolidTrans() == true`. A player-shaped collision query still allowed movement along the row. A crossing of the forward chair edge in either direction reported a collision and a hoppable boundary. The installed sprite properties independently identify the same facing and boundary. Of the 482 directed edges with both endpoints in the observed rectangle, 342 allowed ordinary passage and 140 blocked it. Another 46 queries crossed the sampling perimeter. Twenty-four encountered actual side walls. [Compiled square methods, collision and hop responses](../../local/reports/cinema50/source/chair-edges.md) · [Directional chair routes](../../crates/sandbox_world/src/inhabitants/cinema.rs)

The player can enter a chair row, move sideways and save while in the middle. Standing navigation for other jobs keeps solid chair squares out of its ordinary paths. A patron with an assigned place can advance through the legroom from a physical aisle, one square per tick. In each hall 46 fixtures have an adjacent standing square and 24 require movement within the row under the solid-furniture route model. The directional test checks all 482 internal edges and 132 anchor classifications in each of four generated halls. It also drives the player from a clear square into a chair, tests the blocked forward edge and exits sideways. Executing a vault over that edge remains open. [Chair paths and seat reservations](../../crates/sandbox_world/src/inhabitants/cinema.rs) · [Directional movement & visit tests](../../crates/sandbox_world/tests/common/twin_visit.rs)

## Inhabitants and projection

Six patrons per hall receive distinct seats across the three banks. They enter during a showing and can leave for finite refreshments during intermission. Each upstairs projectionist has a generated work position at a particular machine. One film can occupies each projector. Taking it from one machine blanks that hall's screen while the other continues. Returning it restores the scheduled picture. Program selection, admission stock, staffing and show times are independent simulation designs. The two installed native walks established the equipment and circulation. The reference screen stayed blank in the observed walk. [Screen clock](../../crates/sandbox_world/src/cinema.rs) · [Ordinary visit and replay assertions](../../crates/sandbox_world/tests/common/twin_visit.rs)

The installed blue chair sprite depicts two neighboring cushions at each mapped fixture. The Bevy replacement uses two cushioned places, three armrests and two pedestal feet per fixture. The simulation assigns one bookable seat to each fixture. The illuminated pictures use two original reels. Increasing screen count also requires a larger foyer, suitable parking and staff routes to every booth. Expanding the queue of patrons requires a stronger test of congestion at the doors and concessions. [Generated fixtures](../../crates/bevy_client/src/assembly_view/public_venue/twin.rs) · [Reel and projector selection](../../crates/bevy_client/src/assembly_view/public_venue/twin_projection.rs)

![Native Bevy views of the entrance, second screen, empty first screen and upstairs booth](twin-cinema-player-v50.jpg)

## What the material changes look like

The chair kit uses original woven upholstery, a brighter roll at the top and a dark rear shell. The auditorium has mottled plaster, a low-contrast carpet and an aged cream idle screen. The booth has square tiles, a wooden bench and metal film reels. Cutaway visibility follows the occupied room, open doors and the booth aperture. The screen renders on the audience side. [Procedural material source](../../tools/art_pipeline/build_cinema_finishes.py) · [Room visibility](../../crates/bevy_client/src/assembly_view/public_venue/twin_sight.rs)

Small native image patches separate the carpet, screen and two surfaces of the chair. The table gives the ranges of median encoded RGB across the sampled patches, in red / green / blue order. Carpet and canvas use 9 × 9 pixels, with 5 × 5 on chair surfaces. Each frame keeps its native lighting, scale and camera. The blank generated screen still reads darker than the installed one.

| Surface | Installed game | Bevy, seed 21013 |
| --- | --- | --- |
| Carpet | 50–51 / 53–54 / 58 | 50–52 / 51–53 / 55–56 |
| Blue top roll | 58–59 / 85–86 / 129–131 | 60–65 / 83–88 / 131–136 |
| Shaded rear shell | 15 / 6 / 6 | 15–19 / 8–10 / 7–10 |
| Idle canvas | 202–208 / 184–189 / 169–173 | 193–194 / 178–179 / 164–166 |

Three more native booth captures checked the pale work tiles. In seed 97 the two exposed tiles measured 209–210 / 186–187 / 142–143, against 213 / 187–188 / 142 upstairs in the installed cinema. On seed 21013 the exposed samples ranged from 208–216 / 185–193 / 141–148. The generated wooden tabletop still reads lighter than the installed table. [Booth comparison and held-out view](../../local/evidence/cinema50/art/booth-calibration.jpg) · [Booth measurements](../../local/evidence/cinema50/art/booth-calibration.json)

The fixed crops above are separate from full-frame replay measurements. [Patch centers, sizes and screenshot hashes](../../local/evidence/cinema50/verification/materials.json)

## Native observations and verification

In three ordinary Bevy visits (town seed 97 and metro seeds 42 and 21013), all twelve patrons reached assigned seats, left during intermission and were seated again by the end of the 224-tick replay. Six patrons per visit traversed another chair square on the way to their own. Two or three patrons per visit ate from actual stock. The player opened both auditoriums, operated each booth, unloaded the first machine, returned to see its dark screen, reloaded the print and compared a full cycle across a cold save. [Town visit](../../local/evidence/cinema50/verification/97/visit.json) · [Metro visits](../../local/evidence/cinema50/verification/42/visit.json) · [West-facing comparison site](../../local/evidence/cinema50/verification/21013/visit.json)

The original audience walk followed four grade waypoints. Its capture contains 280 frames and 4,202,496 nonzero PCM sample values. The upstairs walk followed six waypoints through two controlled door unlocks and ordinary door actions. It contains 314 frames and 4,721,664 nonzero PCM values. On these walks the existing independent Rust comparisons matched 98 wall-distance, 49 interior-sound and 49 footstep-surface outputs on the recorded inputs. These are specific behavioral comparisons. Cross-engine framebuffer, waveform and original save-file identity remain open. [Installed audience film](../../local/reference/runs/cinema50-audience-9149732a/walk.mp4) · [Installed booth film](../../local/reference/runs/cinema50-booths-df16f0e1/walk.mp4) · [Audience comparison](../../local/reference/runs/cinema50-audience-9149732a/public-venue-diffs.json) · [Booth comparison](../../local/reference/runs/cinema50-booths-df16f0e1/public-venue-diffs.json)

The first generated walk exposed an audio mismatch. It played wood for every step, including the fifteen steps on the auditorium carpet. All 17 installed audience probes identified carpet, and all 32 upstairs probes identified ceramic. Both rooms returned an interior fraction of 1.0 from the installed Java. The shared Bevy audio path now reads the floor finish and geometry at each footfall. The matched generated walk plays fifteen carpet steps at full enclosure (bin 4) and five wood steps after leaving the hall. A separate upstairs walk plays fifteen ceramic steps at bin 4. On the release walkthrough these were four staff-room squares, one door and ten circulation squares. The live player and recorder use the same independently synthesized cues. All 20 footfalls kept their original Bevy sample timestamps. A v49 compact-cinema control replayed its twelve wood steps and two door cues with identical decoded PCM. [Per-destination surface comparison and archived control](../../local/evidence/cinema50/audio/surface-comparison.json) · [Installed surface queries](../../local/reference/runs/cinema50-audience-9149732a/footstep-surfaces.jsonl) · [Generated auditorium audio](../../local/evidence/cinema50/audio/audience/visit.mp4) · [Same route before and after the audio change](../../local/evidence/cinema50/verification/comparison-footsteps-before-after.mp4) · [Release booth audio](../../local/evidence/cinema50/verification/comparison-booth-final/visit.mp4)

Two independent eight-second runs of the same release executable started from the same front-aisle save on seed 21013. All 20 movement steps, the complete observations and all 387,200 decoded PCM bytes agreed. Of 121 GPU readback slots, 61 had identical raw RGBA frame hashes. The side-by-side movie preserves separate selectable soundtracks from the installed and generated games. [Side-by-side native film](../../local/evidence/cinema50/verification/comparison-cinema50.mp4) · [Clock, frame and PCM receipts](../../local/evidence/cinema50/verification/replay.json) · [Comparison method](../../local/evidence/cinema50/verification/comparison.md)

On the research machine the launcher opens a personal copy of the west-facing front-aisle save. [Play the cinema](../../local/evidence/cinema50/verification/play-cinema.cmd)

Reproduce the player checkpoints in a fresh output directory. The game and tests use the public Rust code and original assets. The private reference and comparison recordings stay local.

```powershell
cargo run --release --locked -p sandbox_world --example twin_cinema_visit -- local/evidence/cinema/21013 21013
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/evidence/cinema/21013/front-a.json --kit survey
cargo test --release --locked -p sandbox_world --test twin_chair_edges --test twin_visits
```
