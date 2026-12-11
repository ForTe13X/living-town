# Fitted recreation centers in v170

## Illinois plans

The Cragin Park fieldhouse fits a half gym and clubrooms beside a smaller lobby and ancillary rooms. Oak Park's A11-01 to A11-03 sheets separate the community rooms, changing spaces and service loading. Its upper gym shares a wall with equipment storage. The third sheet puts a walking loop around the actual court opening. The Jackie Robinson Fieldhouse drawings put clubrooms, fitness and a full gym on distinct branches of a shared lobby. The generated program uses a single ground-level practice court and adjacent equipment store, with a quieter clubroom and changing wing. [Cragin Park](https://www.chicagoparkdistrict.com/parks-facilities/cragin-park) · [Oak Park floor sheets](https://pdop.org/wp-content/uploads/2026/08/PDOP_Drawings.pdf) · [Jackie Robinson plan](https://www.chicagoparkdistrict.com/media/29976/download?inline=#page=6)

## Generated program and fixtures

![Comparable compact and deep center plans with the equipment and public approaches marked](../media/recreation-centers-v170-plans.png)

The existing civic parcel provides a signed road approach and an independent rear staff entrance. The lobby leads through one door to the unobstructed practice court and through a separate passage to the clubroom and changing room. The equipment store can be reached from the court or rear entrance. A separate internal door isolates the back-of-house room. Any secondary exterior entrance leads into the lobby. Other civic parcels retain their library plans.

| Visit | Civic door | Building footprint | Court floor | Equipment store |
| --- | --- | ---: | ---: | ---: |
| Compact, seed 42 | `(67436, -284035)` | 17 × 20 m | 10 × 11 m | 20 m² |
| Deep, seed 731 | `(-113589, -184864)` | 19 × 20 m | 11 × 11 m | 22 m² |

The shell steps up over the court and uses steel clerestory panels. The backstop's bracket meets an opaque wall bay, and the rim sits 3.05 m above the finished floor. The maple texture runs with the length of the court on both world axes. The practice markings follow the actual basket and available court depth. The ground-level facility has no upper track. [Parcel fit](../../crates/worldgen/src/regional/civic/site/recreation.rs) · [Court projection](../../crates/bevy_client/src/assembly_view/civic/recreation.rs) · [Original model and material recipe](../../tools/art_pipeline/build_recreation170_fittings.py)

The cart holds six basketballs in the compact tier and eight in the deep tier. Each rendered ball rests on one of two measured load decks. The player can take one from the signed approach, carry it across the court and return it to the same stock container. The return checks item kind and capacity. Transfers persist through the existing inventory save format. The backstop and court lines establish the court's use visually. Shots and match play are outside this implementation. [Loan and stock rules](../../crates/sandbox_world/src/stock/recreation.rs)

## World and inventory checks

The test surveyed 134 civic sites across ordinary seeds 42 and 731. The generator fitted 36 compact and 10 deep recreation centers. The other 88 sites retained their v169 library plans. The test checked both approaches, all fixture stands, the separate service room, and an unobstructed rectangle in front of the mounted basket on both axes. An inventory test exercised the two stock capacities, pickup and return from the correct side, wrong goods, and exact save restoration. [Layout assertions](..\..\crates\worldgen\tests\buildings\recreation_centers.rs) · [Cart tests](../../crates/sandbox_world/src/stock/recreation/tests.rs)

## Native gameplay

| Lobby and check-in | Court and mounted backstop |
| --- | --- |
| ![Player beside the fitted check-in counter](../media/recreation-centers-v170-lobby.jpg) | ![The open gym showing the strip maple, practice lines, and mounted backboard](../media/recreation-centers-v170-court.jpg) |

Native walks on the docked RTX 4090 reached 12 stops on each seed and used the public gym door. The compact cart went from six balls to five and back to six. The deep cart went from eight to seven and back to eight. All eight inventory checkpoint saves restored exactly. The two walks yielded an 83.47 s gameplay recording with all 2,003,200 native audio samples in the lossless master. The two visits and the archive replay used DX12 and registered no new hardware or display errors.

At the same closed-door stop and tick on seed 731, the final cutaway concealed the upper backstop with the rest of the court. A control crop in the lobby stayed identical. The backstop crop after opening the gym door also stayed identical, confirming that the court was revealed normally.

The v170 runtime read and reserialized 22 v169 stockist saves byte for byte. The native replay of the v169 sleeve visit matched all eight compared input and save files, the signed route, and all 104,000 decoded audio samples. Nine of 65 raw video hashes matched. Each of the four named stills differed in one or two pixels, with a maximum channel difference of 13 out of 255.

## District access

The civic atlas currently selects these sites before it generates the neighborhood sidewalk and park networks. The two recorded centers had 37 and 54 home buildings within 240 m, but the audit found no paved route from either center to a home entrance within that distance. It did find flat 21 × 23 m candidate pads with an 11 m walk from an existing park gate on both seeds, at `(78976, 118422)` and `(8676, 127245)`. Those candidates have public approach evidence. Their service routes still need to be fitted and checked. [Current site selection](../../crates/worldgen/src/regional/civic.rs)
