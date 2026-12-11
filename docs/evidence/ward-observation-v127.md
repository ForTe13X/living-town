# Fitted inpatient wards in v127

Upper-floor wards now identify the entry, central circulation, bedside contacts, supply shelf and observation position from their actual rooms. Private, shared and open layouts follow the signed beds. A new observation stand fits only where the doorway still reaches every other previously reachable floor cell at the same distance and the old working sides stay clear. The fitter can use an existing ward table when there is insufficient clear floor for a new station. [Fitting rules](../../crates/worldgen/src/regional/hospital/observation.rs)

![Plans for a one-bed private ward, a two-bed shared ward and a nine-bed open ward](../media/ward-observation-plans-v127.png)

| Ward | Area and floor | Observation fit |
| --- | --- | --- |
| Seed 42 private | 54 m² on level 1, one bed | New stand with a signed approach beside the existing bed. |
| Seed 42 shared | 56 m² on level 2, two beds | New stand and independent work sides for both beds. |
| Seed 13781 open | 126 m² on level 2, nine beds | Existing table address reused next to the entry. |

Across 61 generated wards on seeds 42 and 13781, the fit added 54 stations, reused six tables and left one room unassigned. The focused test checks original room boundaries and fixture addresses, unchanged patient rooms, clear approaches and path distances, and the added stand's collision. [Measured plan exporter](../../crates/worldgen/examples/ward_observation_plan.rs) · [Fitting regression](..\..\crates\worldgen\tests\buildings\ward_observation.rs)

## Details fitted to the room

Ivory rails serve private and shared rooms. Open wards use green rails. The fitter finds the headwall from the two-tile bed axis and checks for opaque backing; the renderer mounts it on the actual wall face. Both models project 110 mm, with their mounting point 1.48 m above the floor. The observation stand measures 0.840 × 0.614 m in plan. A water-and-linen tray fits a spare existing table on its measured 0.881 m top. All four GLBs rebuilt byte for byte. [Art recipe](../../tools/art_pipeline/build_clinical127_ward.py) · [Wall placement](../../crates/bevy_client/src/assembly_view/clinical/enclosure.rs) · [Floor and equipment](../../crates/bevy_client/src/assembly_view/clinical/ward.rs)

The installed-game ward audit measured 64 rooms with complete two-tile clinical beds, from one-bed rooms to open wards with as many as 15 beds. The shipped object grid retrieves sections by their signed offset. Following the bed axis similarly gives the original Bevy asset a consistent mount when the room turns. [Installed reference measurements and compiled offset handling](clinical-equipment-v47.md)

## Matched in-game deliveries

Each route takes one actual bandage from a nursing reserve and deposits it in the existing ward cabinet before visiting the observation position and an assigned patient. The private case uses a common aisle waypoint beside the new stand. In CPU preflight, the new stand blocked one previous equal-length alternative while the route distance stayed the same.

| Ward | Nursing reserve | Ward cabinet | v126 | v127 |
| --- | --- | --- | --- | --- |
| Private, L1 | 2 → 1 | 1 → 2 | ![Private ward with patient resting in the original room](../media/ward-observation-private-42-v126.jpg) | ![The same patient beside the fitted observation stand](../media/ward-observation-private-42-v127.jpg) |
| Shared, L2 | 1 → 0 | 1 → 2 | ![Original aisle and furniture in the shared ward](../media/ward-observation-shared-42-v126.jpg) | ![New solid observation stand near the signed shared bed contacts](../media/ward-observation-shared-42-v127.jpg) |
| Open, L2 | 3 → 2 | 2 → 3 | ![The original nine-bed ward on the same floor](../media/ward-observation-open-13781-v126.jpg) | ![Bedside finishes and headwalls in the same open ward](../media/ward-observation-open-13781-v127.jpg) |

All three pairs matched 333 signed positions, route events, observed patient states and 2,449,600 decoded audio samples per version. Terminal saves matched byte for byte after replacing the generator version. The six completed guards report the RTX 4090 on DX12, a peak of 38.56 °C, and zero new hardware or display alerts. Strict workspace Clippy and the focused Worldgen test passed.
