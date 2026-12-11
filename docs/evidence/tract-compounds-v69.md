# Walk-in shops, receiving and flats in one tract parcel

A produce cooperative and a stationery and repair shop share a tract service parcel. Their public doors sit at different setbacks and the latter has a covered landing. The grade lobby serves two independent flats above the cooperative. Both shops have rear doors onto the same service lane and receiving apron. The generator fits the doors, outdoor routes, structure and two owned parking bays before issuing the final raster.

![The street, working shops, private stair and two occupied flats at the in-game camera](tract-compounds-v69.jpg)

## How the parcel is generated

- The same road-relative frame places the shops, lobby and outdoor uses when the frontage rotates or mirrors. Width and depth vary within the measured parcel. The generator rejects an undersized or already claimed envelope and preserves existing worlds at their original version. [Fit and admission](../../crates/worldgen/src/regional/tract/compound.rs)
- Each shop has a separate signed building and fixture inventory. Above grade, the lobby owner resolves by actual floor cell. A save in a flat above the produce shop resumes in that flat. The exterior removes the lower roof where the housing occupies the span. [Floor programs](../../crates/worldgen/src/regional/tract/compound/plans.rs) · [Save position resolution](../../crates/sandbox_world/src/storey.rs)
- Fittings share the simulated fixture footprint and working side. The cooperative has a scale and open display racks for goods. The repair shop has a darker counter, task lamp and tool board. The original signs, bench and rack shelves have textured surfaces. Every removable apple, book or notebook comes from its fixture inventory. [Model authoring](../../tools/art_pipeline/build_tract_shops.py) · [Anchoring and surfaces](../../crates/bevy_client/src/assembly_view/tract_trade.rs)
- The two businesses have finite staff provisions in the receiving-side alcoves. A staff meal draws from its own counter. Restocking can move inventory from storage to an empty sales worktop. The lobby mailbox sits beyond the first stair so its working side leaves the entrance free. [Stock recipes](../../crates/sandbox_world/src/stock.rs) · [Shop shifts](../../crates/sandbox_world/src/inhabitants/simulation.rs)

## Geometry witnesses

| Seed and original service parcel | Produce door | Private lobby | Stationery door | Covered landing | Receiving apron |
| --- | --- | --- | --- | ---: | ---: |
| 42 at (31212, 293550) | (31220, 293553) | (31215, 293555) | (31209, 293551) | 24 squares | 100 squares |
| 99173 at (115558, −26235) | (115565, −26231) | (115560, −26230) | (115554, −26235) | 21 squares | 95 squares |

The structural check covers four compounds across those two seeds, including opposite inward directions, 60-square service lanes, grade and upper ownership, reachable fixture sides and parking. A former shop linked to a park can be replaced only when the park can reach a new public door. Tests retained the park layouts and verified 128 frontage links across 45 parks. The two filmed sites exported byte-identical plans, itineraries and snapshots after the park fix. [Park and compound tests](../../local/reports/district69/park-compound-verified.log) · [Development export hashes](../../local/reports/district69/export-matched-park.log) · [Held-out export hashes](../../local/reports/district69/export-holdout-park.log) The design so far applies to special tract service pads. Ordinary HighStreet and Civic frontage still need their own tested admission rules. [Derived terrain and site constraints](../../local/reports/activity68/district-next.md) · [World generation and occupied landing checks](../../local/reports/district69/lobby-clearance-layout.log)

## What the walk exposed

The first native run reached the cooperative counter at tick 15. An employee had eaten its only apple. The next run walked through both sets of goods doors and returned to find the produce display unchanged after delivering a notebook next door. It reached the private lobby door and then met the caretaker using the mail shelf. Her working square was directly behind the entrance. The final layout separates meal stock from sales stock and moves the mail shelf outside the entrance and stair route. [Initial produce observation](../../local/evidence/district69/matched-a/frames/observed-route.json) · [Initial lobby obstruction](../../local/evidence/district69/matched-b/frames/blocked-route.json)

## Native results

Each development and held-out walk completed 39 stops, seven exact grade doorway crossings and both flights. On seed 42, the receiving shelf lost one notebook and the sales counter gained it. Both visits to the produce counter showed the same stacks. The held-out shop underwent the same transfer with its own signed fixtures. A cold game launch at the second flat restored the signed player position, the two notebook fixture deltas and the independent produce inventory. The full recordings rendered 1,335 and 1,333 frames on the RTX 4090 through DirectX 12. [Development visit and cold proof](../../local/evidence/district69/matched-park/compound-proof.json) · [Held-out visit and cold proof](../../local/evidence/district69/holdout-c/compound-proof.json)

The final version of the renderer gave the produce shop terrazzo and the stationery shop timber, both under the working inventory. On the development route, all saved checkpoints and the 2,136,000 decoded audio samples matched the earlier run byte for byte. The different floor finishes changed the rendered frame stream. [Final repeatability measurement](../../local/reports/district69/release-replay.json) The grass-side exterior, shop counters, lobby and furnished upper rooms in the plate are signed native checkpoints. The same client also replayed a v68 dining save. Its route, seven saves and 374,400 decoded audio samples matched byte for byte. Its checkpoint stills changed by 2–5 pixels each. [In-game frame manifest](../../local/reports/district69/compound-native-frames.json) · [Archived v68 replay](../../local/reports/district69/v68-replay.json)

A focused clock test witnessed a staff member eating from the break alcove while every stack at the produce counter stayed in place. The workspace run passed 532 tests with eight ignored and exposed the park link regression described above. The corrected park and staff checks passed on the final revision, along with formatting, strict workspace Clippy and the documentation build. [Workspace run](../../local/reports/district69/suite/e28f897/report.json) · [Final park check](../../local/reports/district69/neighborhood-parks-final-2.log) · [Final staff stock check](../../local/reports/district69/provisions-test-final.log) · [Strict Clippy](../../local/reports/district69/clippy-integrated.log)

## Reproduce a visit

Run from the repository root in PowerShell. The exporter discovers the site and walks the accepted floor plan. The observer uses ordinary door, inventory and stair controls.

```powershell
cargo run --release -p sandbox_world --example tract_compound_visit -- local/visits/tract69 42 31212,293550
$env:WGPU_ADAPTER_NAME = 'RTX 4090'
$env:WGPU_BACKEND = 'dx12'
$env:RUST_LOG = 'warn,bevy_render::renderer=info'
cargo run --release -p bevy_client --bin sandbox -- --region --resume --kit survey --save local/visits/tract69/curb-start.json --observe-route local/visits/tract69/route.json --capture local/visits/tract69/frames
```
