# Fitted clinical privacy screens in v120

## Examination and consultation layouts

The layout starts with the generated examination room and its existing cot, wash, preparation and records positions. It fits a partial-height screen on an unused crossing where it blocks a sampled view from the hall to the cot or records work area. A screen can use one or two contiguous metre-wide edge slots. Both floor cells remain usable from their other sides. The layout reserves the existing door landings, two bedside approaches, staff fixture contacts, and every signed stretcher sweep and operator path. It accepts the fit only when all previously reachable squares retain their shortest distance from each doorway.

The earlier Build 42.22.2 room audit found chair-led exam cubicles, bed-led rooms with curtains, and separate medical offices with desks and seating. Those different furniture programs inform the choice between screening the cot and screening part of a consult area's sightline. Both v120 assets are original, and the CPU authoring recipe reproduced both GLB files byte for byte. [Source room audit summary](exam-workgroups-v86.md#art-and-finite-supplies)

In the two-hospital survey, six of 30 workgroups took a screen. Sixteen had an existing chair within four clear walking steps of the records cabinet. The other consult positions use the existing standing approach. The two grade plans screen six of six sampled lines to the cot. The 21-square-metre upstairs compact consultation screens one of three sampled lines to the records position. The test verifies the signed crossing and both orientations, the original stretcher plan, and every old operating position. [Fitting rules](../../crates/worldgen/src/regional/medical_district/exam/privacy.rs) · [Geometry test](..\..\crates\worldgen\tests\buildings\medical_exam.rs)

![Signed before-and-after plans for two grade examination rooms and one upstairs compact consultation](../media/clinical-privacy-plans-v120.png)

The original screen uses coated sea-green fabric with a woven surface, sealed hems, plated frame and locking casters. It is 0.966 m wide and 1.684 m high, with 0.332 m from the ends of the feet to either cell center. The records cabinet gains an original pressure-and-pulse instrument and cuff on the 0.912 m worktop. Its mount leaves at least 26 mm behind the finite stock strip. The full and compact layouts use the same measured support. The screen leaves air open overhead for the room enclosure calculation and casts a shadow at its actual height. [Art recipe](../../tools/art_pipeline/build_exam120.py) · [Scene placement](../../crates/bevy_client/src/assembly_view/dressing/exam.rs) · [Enclosure sampling](../../crates/sandbox_world/src/clinical_sound.rs)

The blueprint exporter takes a seed, generator version, and optional signed campus entrance. It emits the original room boundaries, contact points, stretcher reserve, screen edges and visible or intercepted sight samples. The renderer checks both plans before plotting the pairs. [Exporter](../../crates/worldgen/examples/clinical_privacy_plan.rs) · [Blueprint renderer](../../tools/draw_clinical_privacy_plan.py)

## Native verification

| Ordinary generated room | v119 | v120 |
| --- | --- | --- |
| Seed 42 grade exam at door `(55632, -192127)`, with separate wash, prep, records and cot positions | ![Grade exam with the original clear central floor](../media/clinical-exam-v119.jpg) | ![The fitted sea-green screen between the grade examination cot and its doorway](../media/clinical-exam-v120.jpg) |
| Seed 13781 upstairs consultation at door `(38196, -220448)`, with combined wash and prep | ![Compact consult with the original chair and records surface](../media/clinical-consult-v119.jpg) | ![Compact consult with its screen, chair and instrument on the records worktop](../media/clinical-consult-v120.jpg) |

The grade visit opens the original public and exam doors, reaches the wash and cot, and uses the existing quarter-turn view. It matches all 24 signed positions and both public arrival frames pixel for pixel. The compact route changes one position to go around the screen and takes the same six steps from wash to records. A separate paired control completes the final stretcher grip, advance and release at the original grade dock, reaching transfer step 51. The rotated seed 13781 dock also reaches step 47 in both versions in the CPU replay.

All 13 native stops and their event sequences match. The three paired terminal saves match byte for byte after normalizing the generator field. All 761,600 decoded audio samples match. Six serial captures used the docked RTX 4090 with DX12 and reached 37.56 °C peak with no new hardware or display alerts. The pictures above use matched crops from native 1440 × 900 frames. The focused suite also checks that an ordinary step fails across the panel and both adjacent cells are reachable around it. [Runtime tests](..\..\crates\sandbox_world\tests\inhabitants\medical_exam_workgroups.rs)
