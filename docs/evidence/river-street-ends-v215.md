# Fitted river street ends, v215

Ordinary district streets can now end at a dry pedestrian apron when the signed river channel interrupts their grid. The fitter starts from an existing junction with continuing dry arms. It checks each complete road and sidewalk cross-section, the first fully wet section, and the available ground inside the riverbank reserve. Existing bridges, transport corridors, public crossings, and certified service and building approaches take priority. Retired asphalt returns to the bank's signed sand, grass, or woodland. [Street fit](../../crates/worldgen/src/regional/river_street_ends.rs) · [Composed tiles](../../crates/worldgen/src/regional/residential_walks.rs)

The road and the connected concrete walk share a tangent at the end of the retained street. The curves use a shared signed fit, with clipped polygons and a low limestone curb across chunk seams. The two measured towns use a 2.50 m asphalt radius and a 4.50 m outer walkway radius. The cap closes the road on its existing footprint and forms a pedestrian river approach. The Illinois street guide calls for a wider turning area on narrow dead-end roads that serve vehicles. Seattle's shoreline street ends illustrate the pedestrian approach and planting treatment. [Pavement projection](../../crates/bevy_client/src/assembly_view/river_street_ends.rs) · [IDOT local street guide](https://idot.illinois.gov/content/dam/soi/en/web/idot/documents/doing-business/manuals-split/local-roads-and-streets/chapter-41.pdf#page=9) · [Seattle shoreline design](https://www.seattle.gov/Documents/Departments/SDOT/PublicSpaceManagement/Shoreline_StreetEnds_Work_Plan.pdf#page=27)

## Ordinary town and bridge walks

| Witness | Fitted tangent | Signed walk steps | Contact |
| --- | --- | ---: | --- |
| Seed 731, Town 542 | (−101393, 29652) | 48 | Crossed the seven-cell apron at y = 29649 |
| Seed 42, Town 393 | (31271, −64101) | 46 | Crossed the seven-cell apron at x = 31268 |
| Seed 731, link 542–621 | (−101264, 29697), bridge centre | 43 | Crossed 25 wet deck cells |

The v214 and v215 games agreed on all 137 signed steps, timed stops, decoded audio, and terminal saves apart from the generator version. Each street walk had 11 earlier asphalt contacts that became pavement. The bridge's terrain stream matched throughout. All six captures ran on the docked RTX 4090 with DirectX 12. They produced 913 candidate frames at 15 fps, with no new hardware or display alerts. Native comparisons (external artifact: `verification/river-street-ends-v215/matched-street-end-views.png`) · 61-second gameplay recording (external artifact: `verification/river-street-ends-v215/riparian-frontages-gameplay.mp4`) · [Paired route and save receipts](../../local/verification/river-street-ends-v215/native-checks.json)

Two fitness tests cover all four grid directions and preservation of protected crossings. Three client tests cover continuous clipped seams, single ownership of curb segments, and less than half a pixel of chord error at the playable camera scale. Workspace formatting and warning-denying Clippy passed.

## Live streaming performance

The same executable loaded both generators and ran the Town 542 route with recording disabled. The 1440 × 900 window stayed focused on the docked RTX 4090. Frame interval p95 changed from 17.64 to 17.60 ms across 1,113 and 1,110 updates. Stream-view CPU p95 was 7.13 and 7.19 ms across 16 captures per version. The frame interval remains above the 16.67 ms target. [Matched live profile](../../local/verification/river-street-ends-v215/live-profiles.json)
