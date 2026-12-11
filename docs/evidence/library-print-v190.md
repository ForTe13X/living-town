# Library print rooms, v190

## Street and shell fit

A branch library can support one nearby print room in an existing ground-floor shop. The fitter selects a storefront through the library's signed civic road connection, verifies the walk to the storefront door, and reuses the building's shell, frontage, and production threshold. The public room holds intake and pickup. The copier and paper reserve sit behind the production door. [Street selection and fit](../../crates/worldgen/src/regional/library_print.rs) · [Room compiler](../../crates/worldgen/src/district/street_shop/print.rs)

Compact and Wide describe the fixture arrangement. The wider arrangement needs at least 15 m of shell depth. The two checked envelopes are 15 × 16 m on seed 42 and 20 × 13 m on seed 731. Both fit a waiting bench, writing desk and forms cabinet beside clear walking space. The seed 42 floor also fits a basin and toilet within its existing washroom, reachable while the staff door is closed. [Fixture clearance](../../crates/worldgen/src/district/street_shop/print/amenities.rs)

Illinois examples separate document preparation, printer release and pickup. The Urbana library stations provide a useful reference for putting a printer near a staffed desk and separating service flow from other room uses. The game applies those patterns to an independent shop within the generated district. [Chicago Public Library computers and printing](https://www.chipublib.org/faq/computers/) · [University of Illinois floor plan](https://www.library.illinois.edu/enx/floorplans/first-floor/)

## Paper, print and pickup

The player requests a guide at the copy desk, starts the copier in the staff room, then releases the finished guide to the public tray. One job uses one blank sheet from the paper rack and takes seven simulation ticks. The tray holds real reading-guide inventory. A full tray leaves the guide in the copier until space opens. The saved state accounts for the blank sheet and completed guide, including after the guide moves to the player's inventory. [Saved print operations](../../crates/sandbox_world/src/library_print.rs)

The original kit includes an analog copier, request desk, paper rack, pickup cabinet, reading guide and exterior plaque. The scanner light follows the job's progress, the status light changes when the print is ready, and the printed object follows the actual deck stock. Public terrazzo and staff concrete mark the two work areas. The six new GLBs rebuilt byte-for-byte and passed Khronos validation. [Asset recipe](../../tools/art_pipeline/build_library_print190.py) · [Native fixture projection](../../crates/bevy_client/src/assembly_view/library_print.rs)

## Verification

Seed 42 admitted 33 print rooms and seed 731 admitted 35. Both layouts appeared in each seed. Focused worldgen tests checked signed routes, unique library links, reachable fixtures, the retained production door and agreement between point and chunk queries. The paired v189 check confirmed the original footprint, street and neighboring plans. Two focused runtime tests checked finite paper, output stock and exact save restore.

The final native runs on seeds 42 and 731 walked 56 and 77 steps. Both used one of four sheets, deposited the resulting guide on the tray and took it using ordinary inventory. One early Compact rehearsal exposed a generic worker posted at the copier. The installed print room reserves the working contacts and doorway approaches for operation, assigns print clerks to the public furniture and provisions only the signed paper and pickup stock. The final run completed through the same address and copier contact.

The three final recordings run 21.20, 24.40 and 6.47 seconds at 1440 × 900 and 15 fps with game audio. They use the RTX 4090 through DX12 on the same system boot and reported no new hardware or display events. The cold run loaded the exact native press-start save and reproduced the final paper, print and player inventory state. Its visit released the guide one simulation tick later than the uninterrupted visit. Each checkpoint and each terminal save passed its own byte-for-byte round trip. Workspace formatting and strict all-target Clippy passed.
