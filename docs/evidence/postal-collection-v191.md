# Staff collection yards, v191

## Parcel fit

The fitter follows the existing sidewalk-to-staff-door route after the region assigns its public crossings and other civic uses. It requires pavement or dry lawn at the entrance grade, inside the existing parcel. A 2 × 3 m standard apron can fit beside that route, with a 2 × 2 m compact option where the yard narrows. Both reserve a standing contact along the route and park the cart one cell to the side. Only the cart cell blocks ground-level movement. The previous public access, building footprint, floor plan and established verge planting are preserved. [Collection fit](../../crates/worldgen/src/regional/postal/collection.rs)

The Des Plaines historical survey records a distinct sorting room and shipping dock. USPS documents using wheeled containers to move mail. The generated branches apply those relationships to grade-level handcart collection at a smaller scale. [Illinois historical survey](https://dnrhistoric.illinois.gov/content/dam/soi/en/web/dnrhistoric/preserve/recordation/il-habs-ck-2024-1.pdf#page=2) · [USPS mail transport equipment](https://about.usps.com/postal-bulletin/2015/pb22411/html/cover.htm)

## Door, apron and cargo

The staff door fits the actual exterior opening and uses its existing hinge. The assembly adds a sloped drip hood, sill, kick plate, latch and painted service label. A concrete apron and parking marks align with the measured cart pose. Each original roll cage has a powder-coated frame, wire sides, fixed trays, recessed casters and foot brakes. The same parcel model seats directly on its three measured trays. On the signed staff walk and apron, Q turns the camera to the working side of the building. [Door assembly](../../crates/bevy_client/src/assembly_view/commercial_entry.rs) · [Cart models and support audit](../../tools/art_pipeline/build_postal_collection191.py)

After depositing a sorted parcel on the dispatch rack, the player can take the oldest waiting parcel and load it at the signed exterior cart contact. The parcel can also be returned to its rack. A branch records the number loaded, the original dispatch count and the exact serial carried to the cart. A restored save rejects a loading state from a branch without a fitted collection yard. [Custody state](../../crates/sandbox_world/src/postal.rs)

## Verification

Five branches across seeds 42, 731 and 13781 admitted a collection yard. Four worldgen tests covered both branch tiers and apron sizes, one-metre tile ownership, grade, walk and cart collision, the preserved public routes, and archived site plans. Four runtime tests covered conservation, the oldest-first carry, returns to the rack and rejected invalid saves. All three original models rebuilt byte for byte and passed Khronos validation with zero errors and warnings. Workspace formatting, the native sandbox build and strict all-target Clippy passed.

| Seed | Native visit | Public route | Staff route | Cart at world x, y | Frames |
| ---: | --- | ---: | ---: | --- | ---: |
| 42 | District with standard apron | 9 m | 17 m | −67806, −160129 | 595 |
| 13781 | Local with compact apron | 7 m | 13 m | 43364, −228911 | 687 |
| 13781 | Cold restart from an outbound parcel in hand | | | 43364, −228911 | 197 |

Both ordinary visits handled parcel 1 from intake through sorting, dispatch, the exterior door and cart loading. The cold run began with the exact bytes written by the Local visit at the dispatch pickup. That visit loaded the parcel at simulation tick 63 and the cold run loaded it at tick 68. Both restored the same parcel custody, and every native action checkpoint and final save round-tripped byte for byte independently.

The recorded gameplay contains 1,479 native frames at 1440 × 900 and 15 fps. A separate matched-camera view records the older tall staff door and lawn route beside the fitted door and paved approach. The full visits use the working-side camera to keep the cart visible beyond the roof. The RTX 4090 rendered the captures through DX12 on the same system boot without new hardware or display events.
