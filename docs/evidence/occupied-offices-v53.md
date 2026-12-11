# Giving industrial offices a readable interior

In generator 52 a visitor could cross the small office and see desks against the outer walls. The entrance, waiting area and clerical work shared the same floor finish. Generator 53 gives the player a visible destination on entering, groups workstations behind reception, and locates files and shared equipment around the room perimeter. The same street addresses, door positions and building dimensions make it possible to compare the two interiors from the same player position.

## Reference rooms

![Matched native camera views of the small and large offices before and after fitting](occupied-offices-v53.jpg)

The compact office and departmental office each appear alongside footage from the installed game in a 34-second comparison. Each game has its own selectable mixer track. [Two-game native recording](../../local/evidence/office53/comparison/installed-and-bevy-offices.mp4) · [Native compact office visit](../../local/evidence/office53/native/170219-small-approach-walk/visit.mp4)

The supplied Build 42.22.2 contains both sparse and intensively fitted offices. In the busy property, office floors cover 60, 96, 52 and 104 named squares, with a 118-square ceramic hall. The 96-square workroom includes ten desk sprite cells, five gray chairs, twelve partition cells and four phones. The 104-square training room has three rows of student seating, an instructor position and three whiteboards. One smaller room groups filing cabinets, a refrigerator and countertop appliances. A 15-square janitor's room contains shelving and a sink. This provides several distinct arrangements for a generator to learn from within a single property. [Private room program](../../local/reports/office53/source/program.json) · [Installed rooms in the game camera](../../local/evidence/office53/source/native-office-rooms.jpg)

The installed walk visited all 16 waypoints. All 82 measured footstep classifications agreed with the portable evaluation, including gravel outside, ceramic in the hall, carpet in the office and concrete in the service room. The walk used five door interactions and three research unlocks. Two static measures illustrate why the furniture reads clearly. The source carpet patch measured L* 19.89 and the ceramic hall 80.69. Desktop and divider patches measured 34.57 and 36.19. The back wall and whiteboard were approximately 87. The compiled Java and portable Rust room queries also agreed on 19,062 observations for the busy office and its two controls. [Source material measurements](../../local/reports/office53/source/appearance.json) · [Room geometry differential](../../local/reports/office53/source/geometry/summary.json)

## What the player sees and can use

- **Arrival.** A joined reception counter and information sign face the entry. Waiting chairs sit across the public lobby. The larger floor has an open passage between the counter and the waiting seats.
- **Desk work.** Brown carpet identifies the clerical area. Groups of task chairs, monitors, keyboards, papers and gray privacy screens break up the previous uninterrupted floor. The brighter central aisle remains open from front to back.
- **Shared equipment.** Filing cabinets, a copier and a water dispenser distinguish the service areas. A clock and wall-mounted notice or marker board give the back wall a function. Each stock tray belongs to an actual usable fixture.
- **People.** A visitor waits in a fitted chair and walks to reception. The clerical staff work, retrieve office supplies and use the service areas. The same saved identities and item counts survive unloading and reloading the office. [Floor fitting](../../crates/worldgen/src/regional/works_tenant.rs) · [Office furnishings](../../crates/bevy_client/src/assembly_view/work_block/office.rs) · [Staff and visitor duties](../../crates/sandbox_world/src/inhabitants/plan.rs)

| Seed 170219 | Small office | Larger office |
| --- | ---: | ---: |
| Outer dimensions | 19 × 14 | 29 × 20 |
| Fitted clerk desks and task chairs | 7 pairs | 18 pairs |
| Reception counter squares | 2 | 2 |
| Visitor chairs | 2 | 2 |
| Filing fixtures | 6 | 10 |
| Copier, refreshments, break chair | 1 each | 1 each |

The floor fitter checks all four orientations, reachable fixture faces, a clear center aisle, and access through both entrances. Archived v52 plans have independent fingerprints. Ordinary visits at two seeds handled an item at each service point, observed a visitor seated and served, then replayed 24 ticks from a cold save with identical occupants and serialized world state. Both small offices and the large office returned to the classified road by the service entrance. [Fitting and archive tests](..\..\crates\worldgen\tests\buildings\office_fit.rs) · [Playable shift](../../crates/sandbox_world/tests/common/office_visit.rs) · [Small office](../../local/evidence/office53/checkpoints/170219-small/visit.json) · [Large office](../../local/evidence/office53/checkpoints/170219-large/visit.json) · [Second seed](../../local/evidence/office53/checkpoints/191-small/visit.json)

The installed training-room chairs directly adjoin the desks. Generated staff desks currently keep a working square between desk and task chair. The installed property also assigns distinct programs to its training and cubicle rooms. That distinction is a further target for mixed office buildings.

## Reproduce both rooms

Lit carpet in three new native views measured L* 19.05 to 19.62, against 19.89 in the installed building. The rear office can still be partially obscured by a neighboring industrial roof. The workspace suite passed 424 tests with eight ignored, plus doctests, formatting and strict Clippy. [Private verification](../../local/reports/office53/final-suite/91b56af/report.json)

```powershell
cargo run --release --locked -p sandbox_world --example office_visit -- local/office53/small 170219 small 53
cargo run --release --locked -p sandbox_world --example office_visit -- local/office53/large 170219 large 53
cargo run --release --locked -p sandbox_world --example office_visit -- local/office53/before 170219 small 52
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/office53/small/approach.json --kit survey --hide-hud --walkthrough 20 --capture-fixed --record-fps 15 --capture local/office53/film --record local/office53/film/office.mp4
```
