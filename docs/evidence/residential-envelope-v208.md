# Regional residential roof and cladding fit, v208

The residential envelope selects a hip, street gable, or side gable from the signed house plan, district design school and address seed. A hip requires a complete rectangular roof plate of suitable proportions. Compact homes use the signed parcel orientation and the actual top-storey mask to lay out the slopes. Lower wings retain distinct pitches. The same roof planes supply the exterior and the exposed lower roof seen while upstairs. [Profile fit](../../crates/worldgen/src/regional/residential_envelope.rs) · [Compact roof surfaces](../../crates/bevy_client/src/assembly_view/compact/roof.rs)

The fit clips the pitched planes to each tile so faces, ridge joints, soffits, and fascia meet across chunk boundaries. Region and address also choose compatible combinations of painted boards or brick, roof colors, trim and hardware. Some hipped profiles use clay tiles. An original composition shingle covers the other selections. A signed grade door with two supporting jambs admits a shallow, flashed metal hood on wall brackets. The hood leaves the walking approach below it clear. [Shared finish and entry assembly](../../crates/bevy_client/src/assembly_view/house_finish.rs)

Illinois’s bungalow records describe both low hipped rooflines and gable variations, and documented worker cottages use simple gables on narrow lots. The generated houses use those relationships between span, eave, entry, and roofline as reference. The compact family and room topology still come from the project’s own floor plan. [Illinois historic bungalow survey](https://dnrhistoric.illinois.gov/content/dam/soi/en/web/dnrhistoric/documents/Chicago%20Bungalows.pdf#page=35) · [Preservation Chicago worker cottages](https://www.preservationchicago.org/engagement/chicago-workers-cottage-initiative/)

The original maps separate pigment, relief and roughness. Composition shingles stagger 160 mm exposures in a 1.28 m repeat. Clapboard uses 180 mm courses with lapped profiles and paint variation in a 1.44 m repeat. Both textures accept a house’s paint through the existing metre-scale material projection. The six mipmapped color, normal and ARM maps rebuilt byte for byte and decoded across all ten mip levels. [Material recipe](../../tools/art_pipeline/build_residential208_surfaces.py) · [Swatches](../../local/verification/residential-envelope-v208/residential-material-swatches.png) · [Material verification](../../local/verification/residential-envelope-v208/material-audit.json)

## Fit across ordinary districts

Both sampled regions kept their v207 tract, parcel, and urban district layouts. Across 170 compact houses, the signed profiles selected 34 hips, 72 side gables and 64 street gables.

| Seed | Hip | Side gable | Street gable | School and palette combinations |
| --- | ---: | ---: | ---: | ---: |
| 42 | 16 | 33 | 29 | 16 |
| 731 | 18 | 39 | 35 | 18 |

The new maps add 1.61 MB of compressed assets. Houses share the texture handles and compose their finishes with vertex colors. Runtime GPU cost remains unmeasured. [Profile survey](../../local/verification/residential-envelope-v208/roof-profile-survey.txt)

## In-game walks

The seed 42 explorer walked 37 signed steps past the same houses and planted verge as the v207 archive. A second walk entered the seed 731 hipped house and covered 24 steps, one door opening and two stair transitions. Each pair matched signed routes, stop arrivals, decoded PCM audio, and terminal save contents apart from the generator version. All four captures used the docked RTX 4090 on DirectX 12. The two v208 recordings total 427 frames at 15 fps. [Matched exterior views](../../local/verification/residential-envelope-v208/matched-residential-roofs.png) · [Native verification](../../local/verification/residential-envelope-v208/native-checks.json) · Gameplay (external artifact: `verification/residential-envelope-v208/residential-envelope-gameplay.mp4`)

Focused checks covered roof-plate selection, continuous signed tile seams, winding and identical fit across detail levels. Workspace formatting and warning-denying Clippy passed.
