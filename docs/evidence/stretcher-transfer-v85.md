# Fitted stretcher transfer

Generator v85 adds an optional ground-level equipment route to a fitted emergency court. It chooses an occupied berth, a clear staging position, the existing clinical side entrance and a docking position beside a real examination cot. It checks both the stretcher and the operator. A campus with insufficient space retains its previous building and emergency court.

The route fits a 1.95 × 0.64 m rectangle. A straight translation checks the full signed line of occupied cells. A quarter-turn checks its swept diagonal cells in addition to both resting poses. The handler needs an independent contact outside the moving equipment and a legal walk to the next handle if the direction changes. The planner retains the original examination and entrance doors. The fit can extend local paving where the checked stretcher or operator route actually needs it. [Route fitter and sweep](../../crates/worldgen/src/regional/medical_district/transfer.rs) · [Signed worldgen evidence](../../local/reports/transfer85/worldgen/fit.md)

## Ordinary operation

Stand at a handle and press G. W advances along the fitted route, S reverses along the same links, and G parks the stretcher. Use the normal door control and walk to the next handle when the route needs a regrip. A closed door, resident or otherwise occupied sweep refuses the move. A door stays open while the stretcher spans it. The player moves by the checked cardinal operator step when rolling. The stretcher can be paused, saved, cold-loaded and reversed. The save stores only changed equipment state at the site and signed step. Older worlds keep their original save format and collision. [Sandbox operation and persistence](../../crates/sandbox_world/src/stretcher.rs)

The original gurney measures 0.628 × 1.946 m and uses a grade-centered pivot and a stainless chassis, vinyl pad, push bar and four casters. Its mattress top is 0.823 m above its wheel contacts. Bevy interpolates the checked translation or yaw and selects the caster sound from the current floor material. At a settled rear contact, the explorer reaches the measured bar while both boots stay inside the assigned operator tile. [Art builder](../../tools/art_pipeline/build_transfer85_gurney.py) · [Bevy inputs and projection](../../crates/bevy_client/src/stretcher.rs) · [Handler pose](../../crates/bevy_client/src/explorer_figure.rs)

## Checked routes

| Seed | Original arrival berth | Signed links | Quarter-turns | Examination cot |
| --- | --- | ---: | ---: | --- |
| 42 | Bay 2 at `(55685,−192177)` | 51 | 5 | `(55661,−192166)` |
| 13781 | Bay 3 at `(38236,−220392)` | 47 | 5 | `(38230,−220417)` |

The sandbox replays use both existing doors and preserve the original cot. Seed 42 rolls the full route in both directions. The tests exercise door closure, occupant blocking, regrip, a stopped turn, mid-transfer cold restore and archived saves. The v84 emergency comparisons still hold. The stretcher is empty. Patient boarding, lifting and treatment remain subsequent simulation work. [Ordinary play and save tests](../../crates/sandbox_world/src/stretcher/tests.rs) · [Native input receipts](../../local/reports/transfer85/routes)

## Native verification

The RTX 4090 rendered complete transfers in both orientations. Each playthrough grips, rolls, opens the original doors, and includes a deliberate retreat and re-advance. The seed 42 run produced 518 frames with 53 accepted roll or pivot actions and two real door openings. A fresh process loaded the native doorway checkpoint and matched all 17 remaining accepted moves, including their signed operator positions. Both runs end with the same player position, open doors and parked stretcher state. The independent CPU cold replay also matches the full terminal save. Strict Clippy, 165 workspace library tests and the focused Bevy grip test passed. One workspace library test remains ignored. [Full transfer](../../local/evidence/transfer85/final/seed-42/full/visit.mp4) · [Cold continuation](../../local/evidence/transfer85/final/seed-42/cold/visit.mp4) · [Rotated transfer](../../local/evidence/transfer85/final/seed-13781/full/visit.mp4) · [Native comparison receipt](../../local/evidence/transfer85/final/native-comparison.json)
