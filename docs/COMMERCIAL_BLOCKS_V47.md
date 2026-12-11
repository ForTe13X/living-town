# Commercial blocks in generator 47

A grocer on a residential street and a dedicated shop on a shopping street now support different surroundings. Nearby doors can open onto a receiving depot with a paved unloading court or a service office with a reception, staff room and pedestrian court. The shop, the new premises and the street are connected in the same generated world.

## What the installed map shows

The shipped Muldraugh map has 391 grade-level retail properties. The compiled meta-grid loader puts rectangles into a room, calculates its bounds, attaches rooms to their building and calculates the building bounds. This lets us distinguish domestic rooms within a shop from a sleeping property across the street. The survey counts distinct other buildings within 100 tiles of each indoor grade-envelope center. Labels can overlap within a building. The three numbers below are the inclusive lower quartile, median and upper quartile.

| Native group | Properties | Sleeping neighbors | Other retail | Other buildings with neither retail nor sleeping |
| --- | ---: | --- | --- | --- |
| All retail | 391 | 1 / 5 / 11 | 0 / 2 / 4 | 4 / 7 / 11 |
| Fuel and roadside convenience | 57 | 1 / 5 / 12 | 0 / 1 / 4 | 4 / 7 / 9 |
| Bulky goods | 69 | 1 / 5 / 11 | 0 / 1 / 4 | 4 / 7 / 10 |
| Grocers, butchers and general stores | 107 | 2 / 8 / 13 | 0 / 2 / 5 | 4 / 8 / 17 |
| Specialty shops | 158 | 0 / 3 / 10.75 | 1 / 2 / 4 | 3 / 7 / 10 |
| Retail with sleeping rooms | 77 | 6 / 9 / 14 | 1 / 4 / 6 | 6 / 8 / 11 |
| Dedicated retail | 314 | 0 / 3 / 11 | 0 / 1 / 4 | 4 / 7 / 11 |

For the subtype split each building appears once. Fuel takes precedence over bulky goods, then groceries and finally specialty shops. The last two rows are a separate split of the same 391 properties. In the full cohort 174 shops contain a named storage or service room. The median shop has four neighbors with storage or service, two with an office and one with food service. Those are intersecting room families. Adjacency on the map supplies evidence for siting and gives no shop-to-depot ownership or delivery contracts. [Aggregate reader](../tools/reference_commercial_blocks.py)

## Which parcels change

The generator first finds the existing public sales entrances of ordinary working shops and apartment storefronts. An inhabited shop supports a shallow band, up to 34 tiles from its sales door. A dedicated grocer reaches 81 tiles on a high street and 49 on a local street. Other dedicated shops reach 100 and 65 respectively. Existing seeded merchandise determines whether a store is a grocer. The larger commercial band therefore runs along an actual shopping street. The independent examples implement grocery, books and clothing retail. Fuel and bulky goods currently contribute reference evidence only.

An eligible detached frontage must have space beside its entrance for a working court. It gives up three to eight tiles of width on its wider shoulder. The roof, walls, partitions, fixtures and supply point fit inside the remaining footprint. The new curb connection and the original street entrance both require dry, passable terrain and a traversable grade. Two sites on different streets must pass a continuous route check through an actual cross street. A neighboring shop can serve as the anchor if the nearest one fails. Apartments, attached houses, v46 side-street cottages, specialist sites and the works and civic zones retain their programs. The commercial premises participate in the normal streaming, collision, floor-plan and supply APIs. The regional street connection is a spatial relationship. This change implements building and access geometry only.

## Paired towns and fresh holdouts

Each town uses the v45 survey window and a 200-tile halo. Each listed number is a median number of distinct neighboring buildings within 100 tiles. The commercial comparison covers the same town in both generator versions.

| Seeds in order | Sleeping around retail, v46 → v47 | Sleeping around homes, v46 → v47 | Other shops around retail, both versions |
| --- | --- | --- | --- |
| 97147 / 83557 / 65789 | 11 / 10 / 11 → 5 / 5 / 5 | 19 / 18 / 18 → 18 / 18 / 18 | 2 / 2 / 2 |
| 7211 / 67823 / 92581 | 10 / 10 / 11 → 4 / 5 / 4 | 20 / 18 / 21 → 20 / 18 / 21 | 2 / 2 / 2 |
| 58687 / 31193 / 80393 | 9 / 12 / 11 → 4 / 6 / 5 | 21 / 19 / 18 → 21 / 18 / 18 | 2 / 2 / 2 |
| Fresh 44179 / 60757 / 99017 | 9 / 10 / 10 → 4 / 4 / 4 | 20 / 19 / 18 → 20 / 19 / 18 | 2 / 2 / 2 |
| Installed map | 5 | 19 | 2 |

All 70,231 address keys in the twelve paired windows and halos survived. Of these, 7,649 changed building use. The measurement windows contain 3,848 receiving depots, 3,801 service offices and the same 2,843 retail addresses in either version. The 12 previously studied village, town, regional and metro core windows retained their number of addresses, shops and industrial buildings. Core housing counts decrease where the new premises are fitted. For example, the 300-tile square in the seed 83557 town core went from 47 sleeping properties to 17 and continued to have ten shops. All twelve town windows retained their industrial building counts and median industrial-neighbor counts. The civic medians also stayed fixed, though individual windows contain few specialist civic buildings.

The three fresh towns have 402, 165 and 284 retail properties. Around mixed shops, v47 sleeping-neighbor medians were 8.5, 8 and 9 versus a reference of 9. Around dedicated shops they were 2.5, 3 and 3 versus a reference of 3. The median count of other buildings with neither retail nor sleeping rose from zero to 5, 5 and 6 versus a reference of 7.

The whole distribution remains narrower. The fresh towns have sleeping-neighbor quartiles of 1/4/7, 1/4/8 and 2/4/7.25 against 1/5/11. At 70 tiles their medians are 0, 1 and 1 against 2. All three have a median of zero within 35 tiles, matching the map. Retail clustering has a narrower spread too. The reference includes suburban fuel stations, food-service premises, bulky-goods destinations and groups of tenants inside a single building. The current model supplies two ancillary programs and keeps its existing retail footprints. [Earlier frontage and street-pitch study](FRONTAGE_DEPTH_V46.md)

## Verify a block

Seed 97147 provides a receiving depot at (68229, -284215) and a service office at (68251, -284215). Both connect to the shop at (68251, -284203) by public street y = -284208. Another depot at (68998, -285037) connects to a shop on a different street at (69040, -285126) by crossing at x = 68962. Seed 83557 provides a depot at (17453, -296773) and office at (17475, -296776) serving the shop at (17453, -296761). The regression test follows the independent street approaches, checks collision and chunk projection on the new courts, and reaches the counter areas, back rooms and supply points in each fitted building. Loading generation 46 restores the original houses at those addresses.

```powershell
$map = '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY'
python -B tools/reference_commercial_blocks.py $map
javap -classpath '../Project.Zomboid.v42.22.2/projectzomboid.jar' -p -c 'zombie.iso.IsoMetaGrid$MetaGridLoaderThread'
cargo run -p worldgen --profile test --example frontage_neighborhoods -- --commercial 97147 83557 65789 7211 67823 92581 58687 31193 80393 44179 60757 99017
cargo run -p worldgen --profile test --example frontage_neighborhoods -- --cores --commercial 97147 83557 65789
cargo test -p worldgen --lib regional::commercial
```
