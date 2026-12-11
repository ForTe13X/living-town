# Street frontage and land use in generator 45

A parcel's use now depends on its facing street, the road serving the nearest employment corridor, and neighboring businesses. A newly generated town can have upstairs flats over shops, single-storey stores with stockrooms, and workshop groups with open service yards on the same street. Older regional saves dispatch to their recorded generator.

## What determines a street frontage

* **Residential streets.** Household plots remain the default. A small share of pre-existing shops and workshops stay on side streets. Attached housing, towers, exterior shop stairs and the starting objective retain their specialized plans.
* **Shopping streets.** The central commercial run ranges from two blocks in a village to ten in a metro. Secondary clusters occupy short stretches of the district's existing collectors. Both sides of a street share a demand segment. Eligible businesses can occupy one storey or support an independently entered dwelling. A ground-only shop fits shelving, a checkout, a stockroom door and, in a sufficiently wide building, a separately entered washroom.
* **Works approaches.** An industrial site must first fit on its real collector or highway. The plan traces the town side of that same road back from the outskirts. Near its inner approach, eligible street-facing parcels become workshops or service yards. Each yard has a separate operator that retained a fitted business.
* **Civic neighborhoods.** Libraries, hospitals, banks and cinemas generate demand for nearby services and housing. The count includes properties around existing civic entrances. The zone itself creates no additional civic institution.

Each yard claims an admitted parcel on the operator's side of the street. Its lane reaches the curb. Both approaches and the intervening road must pass terrain, grade and occupancy checks. Yard entrances disappear from the roof/building catalogue. Their old locations project to turf or pavement in both point and streamed chunk queries. Generated operators, lots, courts and yards are deterministic for a seed and version.

## Measured neighborhoods

The installed map has 9,102 buildings with nonempty indoor grade geometry. Other buildings within 100 tiles of the center of a property's grade bounding box form its neighborhood. Native sleeping properties have a named bedroom or child's bedroom on or above grade. Grade room labels identify retail, small industry, and civic service. These labels can overlap. The civic group uses library, university library, bank, theatre, and named hospital rooms, hallways and storage.

The generated census counts every address in each window, including farms, estates, fringe buildings, tract sites and lodging. A house, apartment or building containing declared dwellings contributes to the sleeping cohort. Shops and apartment storefronts contribute to retail. Workshops and industrial buildings contribute to industry. Libraries, banks, cinemas and hospitals contribute to civic service. These semantic proxies differ from individual map room names.

Each generated sample uses the lowest-ID town with a library approach nearby and an industrial property within 850 tiles beyond the town radius. The half-width of the square is the settlement radius plus 1,100 tiles, with a further 200-tile halo for counting neighbors across the boundary. The three seeds below were held out of tuning the frontage and yard rules.

| Other properties within 100 tiles, median | Installed map | v44 by seed | v45 by seed |
| --- | ---: | --- | --- |
| Sleeping around a sleeping property | 19 | 14 / 14 / 14 | 14 / 14 / 13 |
| Sleeping around retail | 5 | 14 / 14 / 15 | 11 / 11 / 11 |
| Other retail around retail | 2 | 5 / 5 / 6 | 2 / 2 / 2 |
| Sleeping around industry | 1 | 13 / 11 / 12 | 3 / 3 / 3 |
| Other industry around industry | 1 | 3 / 2 / 2 | 3 / 1 / 3 |
| Sleeping around civic | 7 | 12 / 17 / 6 | 10 / 13 / 4 |

Seed order is 97147, 83557, 65789. The native cohorts contain 4,708 sleeping, 391 retail, 95 industrial and 47 civic properties. Of the 391 retail properties, 77 also have named sleeping rooms. Generated v45 samples contain respectively 1,849 / 3,844 / 2,238 sleeping, 112 / 229 / 156 retail, 42 / 31 / 35 industrial and 1 / 1 / 1 civic properties. The civic windows are too small to establish a representative civic distribution.

Retail clustering matches this reference statistic in all three towns. Retail still has six extra sleeping neighbors at the median. Industrial locations are closer to housing and two samples have more neighboring workplaces. Home neighborhoods are sparser than the reference. The modest civic cohort and the map's room vocabulary limit comparisons of mixed-function properties.

A separate survey measured every building in a 300 × 300 tile square centered on the lowest-ID settlement in each tier. It checks that all four tiers still support live retail after yards are fitted. These windows do not establish whole-metro or whole-village neighborhood statistics.

| Core survey, retail addresses | v44 by seed | v45 by seed |
| --- | --- | --- |
| Village | 12 / 17 / 8 | 8 / 5 / 6 |
| Town | 26 / 21 / 23 | 13 / 10 / 12 |
| Regional city | 48 / 46 / 37 | 25 / 34 / 29 |
| Metro | 56 / 48 / 64 | 25 / 30 / 33 |

## Reproduce

Run the independent aggregate reader against the local purchased distribution. It reuses the inventory tool's retail vocabulary and Python environment with Shapely. The command prints aggregate measurements only.

```powershell
python -B tools/reference_frontage_neighborhoods.py '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY'
cargo run -p worldgen --profile test --example frontage_neighborhoods -- 97147 83557 65789
cargo run -p worldgen --profile test --example frontage_neighborhoods -- --cores 97147 83557 65789
cargo test -p worldgen --lib regional::zoning
```

The example prints category counts, neighbor medians, and signed in-world addresses. The regression test follows both court and yard paths to a retained business, checks roof removal and streamed tiles, and traverses the sales, stock and washroom spaces around their collidable fixtures.
