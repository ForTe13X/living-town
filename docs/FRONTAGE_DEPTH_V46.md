# Street-facing housing and retail depth in generator 46

Version 46 fits individual houses to the street sides that run perpendicular to the original residential rows. It also gives some ordinary shops a dedicated one-storey sales floor and stockroom. Each version 45 address retains its entrance and building kind.

## What the distribution records

The compiled meta-grid loader reads room rectangles into a room, calculates its bounds, then attaches rooms to their building and computes the building bounds. `RoomDef.CalculateBounds` handles multiple rectangles per room. `BuildingDef.CalculateBounds` assembles the constituent room rectangles and associates the building with intersecting chunks. This supports measurements using the union and bounds of recorded grade rooms. A bounding box can include exterior space in a stepped or L-shaped building.

The sleeping cohort has 4,708 properties with a named bedroom or child's bedroom on or above grade. The 391 retail properties have a recognized sales room on grade. Counts below are medians of distinct **other** sleeping properties within a circle around each grade-envelope center.

| Installed cohort | Grade envelope, short × long | Within 35 tiles | Within 70 | Within 100 |
| --- | --- | ---: | ---: | ---: |
| Sleeping | 9 × 12 | 3 | 11 | 19 |
| Retail | 12 × 18 | 0 | 2 | 5 |
| Retail without named sleeping rooms | 10 × 17 | 0 | 1 | 3 |
| Retail with named sleeping rooms | 15 × 21 | 1 | 5 | 9 |

A second measurement joins grade-room unions to display-map footprints and projects them onto visible road edges. It requires a unique match covering at least 65% of the display footprint and 90% of the grade-room union. Eligible street edges are straight for at least 56 tiles. A ray of at most 24 tiles from the road must reach the building without passing through another road or building. Same-side pitch uses the nearest disjoint frontage within 100 tiles along that edge. These distances describe visible street frontage. The ray gives no information about the location of a building's door.

| Matched frontage | Frontages | Median width | Median setback | Sites with a measured neighbor | Median center pitch | Median clear gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Sleeping only | 3,571 | 9 | 9 | 3,350 | 17 | 7 |
| Retail only | 206 | 16 | 6 | 145 | 27 | 9 |
| Both uses | 53 | 16 | 6 | 44 | 19.5 | 3 |

## What changes in a generated town

The generator searches the vacant segment along the side street of an inhabited residential block for a short run of homes. Both sides of the selected public street share its phase. Neighboring parallel streets retain more garden space. Proposals span 8–11 tiles along the street and 11–14 tiles behind the entrance. A seeded offset varies the nominal 17-tile center pitch. Each admitted home has its own front door, supply location, bedroom, kitchen, living space, bathroom and furnishings.

The placement check reserves the original building footprints and approaches, specialist plots, open yards, drives and parking surfaces. It also checks grade and dry terrain on the proposed footprint and the walk from the door through the sidewalk to the existing road. Nearby retail, civic and employment properties restrict new housing. The floor projection rotates the walls, door and furniture together so the entrance can face east or west.

Eligible single-dwelling shops with a conventional front lobby can instead fit one distinct sales and stock floor within their original exterior footprint. Shared galleries, independent upper access arrangements, apartment storefronts, and properties close to specialist facilities retain their previous programs. The shop's original building ID and sales entrance remain in use.

## Generated comparison

The nine windows follow the town-and-fringe procedure in [the v45 survey](FRONTAGE_ZONING_V45.md). Each window includes all ordinary and specialist sites, extends 1,100 tiles beyond the selected town's radius, and uses a 200-tile neighbor halo. The first set repeats the v45 benchmark. A second set screened the mix of inhabited shops. The last three seeds were held out of calibration. Values are medians, listed in seed order.

| Seed set | Sleeping neighbors around homes, v45 → v46 | Sleeping neighbors around retail, v45 → v46 | Other retail around retail, both versions |
| --- | --- | --- | --- |
| 97147 / 83557 / 65789 | 14 / 14 / 13 → 19 / 18 / 18 | 11 / 11 / 11 → 11 / 10 / 11 | 2 / 2 / 2 |
| 7211 / 67823 / 92581 | 14 / 14 / 14 → 20 / 18 / 21 | 10 / 10 / 11 → 10 / 10 / 11 | 2 / 2 / 2 |
| 58687 / 31193 / 80393 | 14 / 15 / 13 → 21 / 19 / 18 | 10 / 12 / 11 → 9 / 12 / 11 | 2 / 2 / 2 |
| Installed map | 19 | 5 | 2 |

A separate check revisited the 12 village, town, regional-city and metro cores from the v45 survey. All 12 retained their retail building counts.

All 41,064 previous addresses in the surveyed windows and halos kept their entrance and building kind. Across 1,992 retail properties in the measurement windows, the number also containing sleeping accommodation fell from 872 (43.8%) to 595 (29.9%). The native figure is 77 of 391 (19.7%). The civic medians stayed fixed across the nine runs. Factories and the preexisting industrial districts retain their source properties and road connections.

An earlier experiment offered houses on every eligible parallel road. Its first three residential medians rose to 25–28. That overfilled the sample neighborhoods. The accepted rule retains intermittent runs. Shopping areas still have too much housing within 100 tiles. Native retail-only buildings have a smaller envelope and longer nearest-home distance than many of the generated stores. The grade-only change improves the mix, but building size, parcel depth and the placement of larger shopping districts still need separate work.

## Reproduce the measurements

The room/road comparison uses the project's local Python environment with Shapely. All acquisition-dependent inputs and bytecode dumps can stay outside the repository.

```powershell
$map = '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY'
python -B tools/reference_frontage_depth.py $map
python -B tools/reference_frontage_depth.py $map --road-faces
javap -classpath '../Project.Zomboid.v42.22.2/projectzomboid.jar' -p -c 'zombie.iso.IsoMetaGrid$MetaGridLoaderThread' zombie.iso.RoomDef zombie.iso.BuildingDef
cargo run -p worldgen --profile test --example frontage_neighborhoods -- --side-streets 97147 83557 65789 7211 67823 92581 58687 31193 80393
cargo run -p worldgen --profile test --example frontage_neighborhoods -- --cores --side-streets 97147 83557 65789
cargo test -p worldgen --lib regional::side_street
```

The example prints signed addresses, footprint dimensions, spacing at all three radii and matched building IDs. The regression test follows both cottage orientations from a public road through a private door, around furniture and into every required room. It checks that a refitted shop still occupies the same roof footprint and that a protected mixed-use shop keeps its entrance route.
