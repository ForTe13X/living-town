# Fitted hotel linen workrooms, v187

## Room fit

The Compact32 hotel has its laundry on grade and the Dining34 hotel has its laundry on the first upper floor. Both rooms already had staff thresholds and service space in the signed hotel plans. The fitter places the washer and dryer on a shared backing wall, keeps the soiled cart near the room door, and fits the clean folding table on the dryer side. Each fixture occupies one floor cell and has its own open front contact. The fitter checks the resulting room circulation before replacing the former appliance placeholders. Hotel floor boundaries, guest entrances, staff thresholds and stairs are taken from the existing plans. [Low-rise hotel research](lowrise-hotels.md) · [Laundry fitter](../../crates/worldgen/src/hall_hotel/laundry.rs)

The arrangement follows the progression from soiled sorting through washing, drying and folding documented by the Canadian Centre for Occupational Health and Safety in a hotel laundry case study. The stainless washer, enamel dryer, cart, table and linen pieces are original meshes. Their control panels, glazed drum openings and materials use a one-metre module. The wash and dry states drive the spinning linen view, amber activity lights and green unload lights. The finished linen model follows the actual clean stock on the table. [Hotel laundry case study](https://www.ccohs.ca/oshanswers/occup_workplace/laundry.html) · [Deterministic model builder](../../tools/art_pipeline/build_laundry187.py) · [Native assembly](../../crates/bevy_client/src/assembly_view/laundry.rs)

## Linen cycle

A workroom starts with two soiled loads. The player uses E at the signed contacts to collect a load, start the washer, transfer the same damp load to the dryer and fold the dry linen. Wash and dry take 12 and 9 simulation ticks respectively. A successful fold produces one unit of the existing folded-linen item in the table's stock, where normal inventory controls can take it. The save persists the current machine, cycle start and load serial. The collection and fold rules preserve custody if a machine, carrying position or table is full.

This implements a player-operated workroom with a finite initial batch. The hotel housekeeping system still has its existing linen routes. [Custody and restore](../../crates/sandbox_world/src/laundry.rs)

To visit either programme, run `sandbox --region --visit hotel-laundry --seed 42` or `sandbox --region --visit dining-laundry --seed 731`. The ground-floor Compact laundry opens off a cross gallery. The Dining laundry is upstairs beside the service hall.

## Verification

The fitter passed both hotel programmes on seeds 42 and 731. Each plan kept its existing stairs, walls, floor cells, thresholds and other furnishing placements. The native Compact visit walked 18 steps from the street toward its 24 m² workroom. The Dining visit approached its 26 m² room through the original grade-to-upper stair and signed service hall. Both trips used the machine contacts and added one usable folded linen to the table.

The three native recordings run 32.87, 43.27 and 15.47 seconds at 1440 × 900 and 15 fps with game audio. The RTX 4090 rendered all three through DX12. The capture guard recorded the same system boot with no new hardware or display events. The Compact restart loaded the exact wash-start save from tick 26. The subsequent wet collection, dryer start, dry collection and fold files all matched the uninterrupted run byte for byte. The wash and dry completed after 12 and 9 ticks in both hotel visits.

Workspace formatting and strict Clippy passed. Five focused tests covered the room fit, timed batch custody, exact reload, usable inventory and rejection of invalid saves.
