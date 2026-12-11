# Side-street receiving for HighStreet, v75

Two original district lots still supply each HighStreet compound. The generator now carries their signed block keys, slot intervals, inward direction and primary street through the merge. It publishes the grade bounds and separate public threshold of each current shop and the flats' lobby. This makes the original land allocation available to the next building fit and keeps it distinct from the occupied floors.

## The site fit

At the end of a frontage row, the solver looks across the existing apron to the inside sidewalk of the perpendicular road. It checks a three-metre strip against the existing grade, parcel ownership, buildings, driveway, commercial paving and other yards. It paves only the free intervening land. The road and the three sidewalk cells at the connection stay in public ownership. The solver uses the same rear door and mounts the marker on an actual adjacent wall, with the awning, fixtures and stock staying on their existing signed addresses.

A compound can keep its original frontage when a route fails. The known 20261117 mid-block compound at (118817, 87788) still has its original service lane and no side connection. A separate negative-x case checks the first corner where the extension reaches a chunk formerly outside its atlas index. [Site fit](../../crates/worldgen/src/regional/tract/compound/highstreet/corner.rs) · [Worldgen tests](..\..\crates\worldgen\tests\transport\side_receiving.rs)

| Seed | Existing compounds | New west strips | New east strips | New paved cells |
| --- | ---: | ---: | ---: | ---: |
| 42 | 51 | 7 | 8 | 324 |
| 731 | 54 | 14 | 9 | 489 |
| 99173 | 58 | 11 | 12 | 507 |
| 20261117 | 46 | 9 | 7 | 357 |
| Total | 209 | 41 | 36 | 1,677 |

All 209 original compound addresses and geometry match v74 after removing the new parcel and receiving records. An earlier surface survey flagged 144 potential corners. The higher standard for an actual three-row strip, reserved land and marker fit admits 77 in these worlds. [Private survey](../../local/reports/frontage75/corner-survey.md)

## Played routes and projection

| Native witness | Signed center from sidewalk to apron | Existing receiving door | Added paving |
| --- | --- | --- | ---: |
| West, seed 42 | (−112521, 296220) → (−112514, 296220), seven paved steps | (−112510, 296223) | 18 cells |
| East, seed 99173 | (63589, −209129) → (63585, −209129), four paved steps | (63581, −209132) | 9 cells |

The player takes one apple at the produce counter, leaves by the original public door, walks along the perpendicular sidewalk to the receiving lane, and opens the existing rear door to reach its stock fixture. Native v74 and v75 use the same route. The new paint edges sit on the finished pavement and belong to the ground chunk. The original enamel plaque, conduit and lamp follow the owning rear wall's exterior visibility. The assembly is 0.81 m wide, projects up to 0.178 m, and uses 390 triangles and two original textures. [Fixture source](../../tools/art_pipeline/build_frontage75_receiving_wall.py) · [Bevy setup](../../crates/bevy_client/src/assembly_view/tract_trade.rs)

The archive observer ran generator 74 through both code revisions and reproduced the signed itinerary, stock report and save files byte for byte. Four matched walks and two native cold reloads used the RTX 4090 with Direct3D 12. v74 and v75 matched every native walking point (84 west and 77 east), door event and stock state. Their final saves differ only in generator version. Audio verification found exactly six west and three east Earth cues replaced by Paved cues at the same times. Both v75 terminal saves cold-loaded at the receiving fixture with an apple in hand and both doors open. The private CPU observer took equally short indoor aisle routes with different ties and agreed on the sidewalk-to-apron leg. The side lane is a walking and carrying route. Vehicle ingress and scheduled deliveries still need their own movement rules. [Private route and archive evidence](../../local/reports/frontage75/evidence.md) · [Native comparison receipt](../../local/reports/frontage75/verified-native.json)
