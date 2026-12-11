# Fitted Prairie Post interiors and approaches, v186

## Furnished plans

The public lobby can fit a writing desk, two-cell waiting bench, noticeboard and framed print. A larger District lobby can fit a second bench. The back rooms can fit a supply cabinet and a staff washroom with porcelain fixtures. Candidate furniture anchors depend on the generated room, nearby opaque backing, usable standing space, and the parcel's fitted circulation. Standing furniture occupies plan cells. The wall-mounted pieces use signed supports with an approach on the room side. The fitter reserves public entrances, staff thresholds, and all four parcel handoff routes before placing amenities. [Amenity fit](../../crates/worldgen/src/regional/postal/amenities.rs)

The National Postal Museum records writing tables in the historic Washington City Post Office lobby. The Illinois record of the Des Plaines post office describes a terrazzo lobby, stone wall panels, and murals. Prairie Post uses those ideas for original scenery. An oak and enamel kit and a walnut and oxblood Art Deco kit share the same attachment points. The two original prints, *First Light on the Prairie* and *Prairie Route*, use those palettes. School-dependent inlay and wainscoting keep the wall and floor details tied to the branch's district. [National Postal Museum lobby history](https://postalmuseum.si.edu/exhibition/william-h-gross-stamp-gallery-supporting-areas-historic-lobby/building-history) · [Illinois Des Plaines survey](https://dnrhistoric.illinois.gov/content/dam/soi/en/web/dnrhistoric/preserve/recordation/il-habs-ck-2024-1.pdf#page=9) · [Model builder](../../tools/art_pipeline/build_postal186.py) · [Interior assembly](../../crates/bevy_client/src/assembly_view/postal/dressing.rs)

The seeded floor checks exercised the same four Local and District addresses on seeds 42 and 731. Each Local had seven amenities. Each District had eight, with a second waiting bench. All twelve modular assets rebuilt byte-for-byte and passed glTF validation. The fitted desk and wall mounts claim their exact sockets, so generic computers and prints leave those supports clear. The writing desk, public benches and wall displays are fitted furnishings. Parcel handling still uses the existing intake, sorting and dispatch stations.

## Paving and doorway fit

The existing straight-frontage search runs first. Where a clear shell lacks a straight walk, the generator can shift the door along its facade and look for a dry, level paved approach from an existing road-served sidewalk. The last step is perpendicular to the door. The building, door, signed parcel route and ground tile roles use the same fit. Existing verge plants keep their positions. The shaped paving joins the district sidewalk through the same rounded curb geometry used elsewhere. A clear sign band on the facade keeps the branch plaque visible beside the entrance hood. [Site fitter](../../crates/worldgen/src/regional/postal/sites.rs) · [Entrance plaque](../../crates/bevy_client/src/assembly_view/postal.rs)

Seed 13781 now fits a Local branch at `(43361, -228912)`. Moving the door two metres lets the seven-metre walk reach it with a one-metre offset near the entrance. Six grass cells become pavement. The archive still produces the v185 result with zero postal branches on that seed. The sign fitter shares the façade's vertical-trim rule and searches across opaque wall bays above the sash and below the cornice.

## Verification

The integrated postal tests passed in both `worldgen` and `sandbox_world`. Their six checks cover ordinary-seed plans, amenity supports and circulation, preserved verge planting, archived generation, and parcel custody through checkpoints. Workspace formatting, strict Clippy and the native sandbox build passed.

Scripted native visits enter through each generated public route, visit actual amenity contacts, carry a parcel through intake, sorting and dispatch, and leave by the staff door. The trace verifier compares both exterior walks against their signed cells in order. It also checks every handoff save by restoring it and comparing the exact parcel state.

| Region seed | Branch | Public approach | Staff approach | Amenity views |
| --- | --- | ---: | ---: | ---: |
| 42 | District | 9 m | 17 m | 4 |
| 731 | Local | 9 m | 16 m | 5 |
| 13781 | Local with two pavement turns | 7 m | 13 m | 5 |

The matched-camera comparison uses seed 731's locker approach on grade, at camera turn 1 and zoom 1.18. It shows the v185 and v186 views at independent simulation ticks with the same position and camera.

The three native visits contain 563, 564 and 655 frames respectively at 1440 × 900 and 15 fps, with in-game audio. The seed 13781 recording includes the final façade clearance fit. The District and straight Local interior chapters were recorded before that final façade-only adjustment. The RTX 4090 DX12 captures retained the same Windows boot and the hardware and display logs stayed clear during each run.

A fresh process opened seed 13781's exact native sorting-bench save. The source save and input copy had the same SHA-256. Parcel 1, deposited at tick 47, became ready at tick 50 and reached dispatch at tick 51 in both the original visit and the cold replay. The reload chapter contributed 62 native frames with audio.
