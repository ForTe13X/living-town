# Hospital receiving and hotel service landings

A shared fit signs two clear landing cells beyond the real door swing and reserves a step of clearance past each. One sits on the way to the finite stock fixture and the other provides turning space. The hospital routes through its receiving room to its medical reserve. The hotel routes from its rear door through the existing kitchen service threshold to its prep counter. The signed work positions drive the inlaid floor surfaces, with cool clinical sheet flooring at receiving and warmer textured service flooring at the hotel. [Service fit](../../crates/worldgen/src/furnishing/service_landing.rs) · [Inlay and non-slip finish](../../crates/bevy_client/src/assembly_view/room_floors/service_landing.rs)

| Site | Exterior door | Axial landing | Lateral landing | Original fixture and stock |
| --- | --- | --- | --- | --- |
| Seed 42 hospital | `(55599, -192215)` | `(55601, -192215)` | `(55601, -192214)` | Reserve `(55600, -192213)`, antiseptic |
| Seed 42 hotel | `(-86854, -171037)` | `(-86854, -171039)` | `(-86853, -171039)` | Prep `(-86851, -171054)`, beans |
| Seed 13781 hospital | `(38279, -220479)` | `(38279, -220477)` | `(38278, -220477)` | Reserve `(38277, -220478)` |
| Seed 13781 hotel | `(-114428, -14857)` | `(-114430, -14857)` | `(-114430, -14858)` | Prep `(-114445, -14854)` |

The generated regression checks the direct and two-cell clearance, legal door edges, and equality of the building plans and their stock contacts with v112. Matched CPU runs on seed 42 open the actual staff doors, take antiseptic and beans, and return them after a cold reload. The returned saves match the uninterrupted returns byte for byte. [Worldgen checks](..\..\crates\worldgen\tests\buildings\service_landings.rs)

## Native work-area comparison

| Visit | v112 | v113 |
| --- | --- | --- |
| Hospital | ![Existing medical receiving entrance and reserve shelving](../media/service-landing-hospital-v112.jpg) | ![Clinical sheet flooring marks the clear receiving cells](../media/service-landing-hospital-v113.jpg) |
| Hotel | ![Existing rear door off the hotel circulation hall](../media/service-landing-hotel-v112.jpg) | ![Textured service inlay marks the same rear working entrance](../media/service-landing-hotel-v113.jpg) |

The hospital pair matched six signed positions and 353,600 decoded audio samples. The hotel pair matched 23 positions and 585,600 samples. Both pairs matched the inputs and terminal saves after normalizing the generator field. The hospital cold return restored four antiseptic units and eight items at the reserve. The hotel cold return restored two bean units and three items at the prep counter. Each returned item left the player inventory at its original working side.

All six native runs used the docked RTX 4090 on DirectX 12. The copied-save runs completed under the 150-second watchdog on the same Windows boot with no new WHEA or display alerts.
