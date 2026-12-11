# A computer study, dining room and upright piano above a shop

Two flats reached from the same street have different routines. In the first, the player can sit at a computer, write a household document, and carry a notebook from the desk drawer to the filing cabinet. In the second, a resident or player can take food from the kitchen and eat at the table. The upright piano has a playable front, individually moving keys and audible notes. Its bookcases hold finite stock.

## What the installed apartments contribute

The map puts the activities on real supports. In the 72-square Rosewood room two desks share a corkboard wall. One supports a CRT, the other a lamp. The office chair and adjacent filing cabinet complete the working area. A separate rug groups the sofa, chairs, floor lamps and TV. On the next storey a smaller windowless room pairs TV seating with a round table, three cream chairs and an upright piano between bookshelves. Two of the piano shelves contained a total of three loot items even though the shelf art showed more volumes. [Measured floor plans and furniture](../../local/reports/frontage67/sibling-source/reading.md) · [Private native apartment views](../../local/reports/frontage67/sibling-source/private-sibling-rooms.jpg)

A native trial used the installed game's **Rest** action on the office chair and on each of the three dining chairs. The office chair reported one west-facing seat, and the player occupied it. All three dining chairs had a seat definition, but the player did not occupy them from the tested approaches. For the south chair we recorded the path failure callback and the player sitting on the ground beside it. The compiled seating manager resolves positions and facing for a sprite. The pathfinder evaluates candidate approaches and the Lua action provides the fallback. The trials used copied saves, with one or two private apartment doors unlocked to reach the furnishings. [Compiled Java and native behavior](../../local/reports/activity68/source/reading.md) · [Recorded trials and input hashes](../../local/reports/activity68/source/receipt.json)

Three kitchens in the same property contained six, seventeen and ten storage compartments. In the apartment with the piano the fridge and freezer were empty. A cabinet held a dishcloth and tinned pineapple. An adjoining stack of shelves held six pieces, including a bowl, spoon and teacup, above a counter with eight kitchen tools. In the computer flat, crackers and a granola bar shared a cabinet while tinned soup occupied another on its own. The packed room defines the kitchen footprint. The distribution's room and container definitions and the compiled item picker govern which supplies can appear there. Counts refer to one installed save. [In-game contents by item and support](../../local/reports/activity68/source/pantry.json)

![In-game study, pantry, dining and piano in two generated homes](household-activities-v68.jpg)

## How the rooms are generated

Generation first resolves the dwelling's private door, primary seating, TV sightline, kitchen, stairs and window handles. The secondary fitter tests rotated study, dining and piano arrangements against what remains. A desk can use the chair as its working position. Dining chairs face the table with space for the player to enter from outside the group. Music needs two contiguous squares against a wall and an accessible front. An available span can take bookcases at either end. A large room can support two distinct rug footprints. A smaller room can retain just its primary sitting group. [Fitter and rotation tests](../../crates/worldgen/src/furnishing/activity/fit.rs) · [Fixture templates](../../crates/worldgen/src/furnishing/activity/template.rs)

Seed 42, with the grade entrance at (63027, −212303), fits the twin desk, task chair, file cabinet and study rug in its 48-square flat on +1. The 42-square flat on +2 fits the three-chair dining group, piano and two bookcases. Seed 99173, at (63473, −209052), fits a dining table and piano in a 48-square room with one flanking bookcase. Across 111 sampled Bevy rooms, four had computer studies, thirty had dining groups and ten had pianos. The 38-room Rosewood sample had three, fourteen and four respectively. That sample covers five installed properties. The Bevy sample consists of upper flats over shops. [Signed rooms and cohort counts](../../local/reports/activity68/layout/README.md) · [Installed room census](../../local/reports/frontage67/sibling-source/program-counts.md)

The furniture shape changes with the usable approaches. Of thirty generated tables, twenty fit two seats, eight fit three and two fit four. The four-seat arrangements include a two-square trestle. A separate property outside the 111-room sample fits a round table with chairs on all four sides. Twenty-two of the thirty dining flats have a signed food cupboard. Seventeen use an existing kitchen shelf and five gain a new cabinet. The other eight retain their ordinary kitchen stock. The held-out seed contained no studies. Native controls also reached and used the full round table and the two-square trestle. [Round table visit](../../local/evidence/activity68/final/visits/round-4090/visit.mp4) · [Trestle visit](../../local/evidence/activity68/final/visits/trestle-4090/visit.mp4) [Room-by-room counts](../../local/reports/activity68/layout/counts.json) · [Additional round table](../../local/reports/activity68/layout/four-round-42.log)

The study pairs a patterned rug and warm desk lamp with the pale CRT and filing cabinet. Its pinboard holds household papers above the worktop. A second rug can tie the sofa and low furniture together. The piano has an original oak case, 52 white and 36 black keys, a sheet-music rest and shelves with dedicated bays for folios and removable goods. The kitchen places groceries on the dresser's open shelves and earthenware on the adjoining work counter. A cupboard can hold a single staple or several types of food. Its contents change as people take, consume or return them. The native comparison still shows taller bookcases and a pair of floor lamps in the installed study, as well as a different sofa and side-chair group in the music room. [Original model and texture verification](../../local/reports/activity68/art/asset-check.json)

## What the player can do

- Press **F** at a chair or piano to use it and **F** again to leave. **Ctrl + right click** selects a reachable fitting. **Q** turns the view a quarter turn inside an upper dwelling.
- At the computer, **Enter** opens that terminal's document. **Ctrl + Enter** saves it. **Esc** discards the draft. Committed text and revision belong to the terminal. The paper notebook in the drawer is a separate inventory item.
- Take food from a real kitchen container through **I**, then use a dining chair. A successful meal consumes a carried serving. The same kitchen can supply a resident. A player at an empty table needs to find food before eating.
- Stand on the working side of the piano. The sim selects notes as its clock advances. The client moves the corresponding key and plays an original synthesized sound from the instrument's signed position. The installed piano comparison establishes its two-cell construction, orientation and furnishings. The editable document, table meals and piano score are independent Bevy gameplay.

## In-game and replay checks

Native visits start from the common street and continue into each flat. The first room visit types and saves a document, then moves a notebook into the cabinet. The second visits the dry cupboard, moves one serving into inventory, consumes it at the dining chair and plays eight piano notes. Independent cold starts restore the committed revision and the occupied piano, then continue with ordinary controls. A held-out room supports a shared meal and piano with one bookcase. In a separate 4090 capture a resident took one of two servings from the signed cupboard at tick 18, ate in the signed chair at tick 26 and left by tick 31. The resident transferred the serving directly into her own custody. [Resident custody and timed checkpoints](../../local/reports/activity68/life/final-native.json) [Native visits and stock deltas](../../local/reports/activity68/native-visits.json) · [Cold study](../../local/evidence/activity68/final/visits/reload-study/visit.mp4) · [Cold piano](../../local/evidence/activity68/final/visits/reload-dining/visit.mp4)

Two DirectX 12 captures used the same RTX 4090. The signed route, all seven saved checkpoints including the exit save, and all 374,400 decoded audio samples matched byte for byte. Only one of 234 raw frame hashes matched, although each saved checkpoint differed in just 2–7 of 1,296,000 RGB pixels. The largest channel difference at a checkpoint was 18 on the 0–255 scale. The captures establish determinism for this tested simulation and audio route. [Same-adapter replay receipt](../../local/reports/activity68/dining-repeat-4090.json) · [GPU adapter and visit](../../local/evidence/activity68/final/visits/dining-4090/client.log)

The v68 client also opened an archived v67 save and repeated its 11-stop route. The same 25 signed positions, saves, cue timings and 307,200 decoded audio samples matched. The new GPU configuration produced a different frame stream. [Archived v67 replay](../../local/reports/activity68/life/recovered4090-v67-replay.json)

The full workspace suite at the native capture revision passed 531 tests across 104 executables with eight ignored. The final meal-guard refactor also passed the four focused activity regressions and strict workspace Clippy. [Workspace test counts](../../local/reports/activity68/suite/cb3690a/report.json) · [Focused activity tests](../../local/reports/activity68/household-guard-tests.log) · [Strict Clippy](../../local/reports/activity68/clippy-final.log)

## Reproduce the visit

The same generator and ordinary controls are available from the repository. This example walks from the street into the study and exports the complete itinerary.

```powershell
$env:BEVY_ASSET_ROOT = (Get-Location).Path
cargo run --release -p sandbox_world --example upper_home_visit -- local/visits/study 42 shop 63027,-212303 --activities +1
cargo run --release -p bevy_client --bin sandbox -- --region --resume --kit survey --save local/visits/study/street.json
```

With multiple GPUs, the PowerShell launcher accepts an adapter name substring. Bevy logs the selected adapter at startup.

```powershell
./tools/dev.ps1 -Action Sandbox -Adapter 'RTX 4090'
```
