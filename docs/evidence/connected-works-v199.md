# Road-connected Works districts, v199

## Frontage fit

The previous Works rule measured a straight-line radius around sampled industrial approaches. In the seed 42 west district, the resulting workshop at `(44486, −221112)` faced a parallel street with a longer trip to the freight corridor. Its frontage now fits a house.

The region records the signed road from the settlement gateway band through the first retained industrial access on that trunk. The pre-zoning road graph checks the entire way to the site's curb, then admits nearby town frontages through connected public Road or Bridge cells. A connection allows up to one metre of grade change per link and requires no more than 142 m on the local street network. The generator uses a parcel's signed frontage street. The route receipt gives the local distance, the exact gateway contact and the full approach to the industrial site. A blocked link, grade break or disconnected portion of the original trunk limits the eligible contacts.

Civic demand has first claim. A connected Works frontage then fits the workshop and shop mix when its own entrance can reach the street. High-street demand and residential use cover the other ordinary frontages. The road classification uses the same pre-zoning public terrain and route checks as the civic allocator. Version 198 and earlier saves replay their recorded generator.

The Cook County Lincoln Highway plan studies industrial sites in terms of rail or truck access for materials and finished goods. The Chicago Metropolitan Agency for Planning also maps the relation between actual freight clusters and the supporting transport network. These references informed the corridor and local frontage relationship. [Lincoln Highway Industrial Corridor](https://www.cookcountyil.gov/service/lincoln-highway-industrial-corridor) · [CMAP freight clusters](https://cmap.illinois.gov/regional-plan/resources/maps/local-freight-clusters-and-truck-bottlenecks/)

## Ordinary district measurements

| Seed and survey | v198 addresses | v199 addresses | Addresses that lost Works | Valid v199 Works routes |
| --- | ---: | ---: | ---: | ---: |
| 42, west production gateway | 128 | 139 | 14 | 67 |
| 83557, ordinary works street | 74 | 74 | 1 | 10 |

Both surveys find a complete public road receipt for each v199 Works address in the sampled bounds. Every step in the reported routes follows cardinal road or bridge cells linked at the allowed grade. All 185,761 sampled positions in the seed 42 map agree on road and bridge membership. The seed 42 regression also verifies that the 109 industrial sites match in full and that all 438 road tiles on the retained workshop's route have the same physical tile data. The seed 83557 survey compares all 116 industrial sites with exact struct equality.

The seed 42 plan figure shows the former workshop and the retained workshop at `(44501, −221173)`. The latter reaches the gateway in 89 m and the plant access in 437 m. The second seed retains the workshop at `(−47962, −269956)`, which reaches its freight trunk in 63 m.

## Native street walks

| View and public route | Captured generators | Signed movement steps | Frames per visit at 15 fps |
| --- | --- | ---: | ---: |
| Former workshop at `(44486, −221112)` | 198 and 199 | 20 | 199 |
| Retained workshop at `(44651, −221194)` | 198 and 199 | 12 | 155 |
| Retained workshop at `(−47962, −269956)` | 199 | 9 | 149 |

The Bevy camera shows the seed 42 house, its new front walk, and nearby workshops at the same public viewpoints in both generators. The second seed 42 visit shows a retained workshop whose frontage is six local road metres from the freight approach. The seed 83557 visit reaches the public sidewalk outside a second retained workshop.

The paired routes agree on signed movement and arrival events, the fixed capture clock, and decoded 24 kHz PCM. The canonical start, route and terminal save data agree after removing the recorded generator number. All five native captures used the docked RTX 4090 through DirectX 12, retained the same host boot, and reported no new hardware or display events. Five focused zoning tests, the real two-version regression, workspace formatting and strict all-target Clippy passed.

The local directory `local/verification/freight-frontage-v199` contains the raw visits, the map and camera comparisons, the CPU audit, and a 57-second chaptered recording. The recording preserves all 857 original gameplay frames and the game audio.
