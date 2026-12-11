# Upper reading floors in v138

The regional branch-library fitter can add a reading floor above an admitted public building. It searches the actual grade plan for a stair and two parallel walking lanes. The upper plate sets back from the public entrance and uses an existing side wall for support. It reserves space for the upper landing, stacks, and one or two paired desks. Libraries that cannot fit the stair and furniture retain their original floor. [Regional admission](../../crates/worldgen/src/regional/civic.rs) · [Upper-floor fit](../../crates/worldgen/src/regional/civic/site/upper.rs)

## Grade access and upper layout

The narrowest accepted stair rectangle is 3 × 5 m. Its middle strip contains the two landings and three tread cells. Both flanks remain walkable. The fitter keeps the existing fixtures and their working positions clear, including the grade reading room, staff and service contacts, the washroom door, and the optional after-hours wing. The three tread cells form the opening in the upper slab. The floor plan and game use the same signed stair link. [Existing branch library](../../crates/worldgen/src/regional/civic/site.rs) · [Shared storey graph](../../crates/worldgen/src/storeys/topology.rs)

| Ordinary property | Upper size | Room and contact |
| --- | --- | --- |
| North-facing branch with side meeting room, seed 731 | 11 × 9 m plate, 48 m² signed reading area | Stair from `(58951, 174656, L0)` to `(58947, 174656, L1)`. The upper west shelves face the public reading aisle. |
| West-facing branch, seed 42 | 14 × 11 m plate, 93 m² signed reading area | Stair from `(115700, 289030, L0)` to `(115696, 289030, L1)`. A separate aisle serves the desks and stocks. |

The survey accepted 57 of 62 library sites in seed 731 and 64 of 72 in seed 42. Both seeds include all four orientations, each with and without the independently accessible meeting room. The focused regression checks both ordinary property plans, distinct upper fixture approaches, and grade access in the applicable public, washroom, staff, service, and after-hours door states. The three library worldgen checks passed, including the archived one-storey program. [Measured census](../../local/verification/library-upper-v138/plans/ordinary-library-census.txt) · [Worldgen regression](..\..\crates\worldgen\tests\buildings\library_upper.rs) · [Test log](../../local/verification/library-upper-v138/worldgen-tests.log)

![Measured grade and upper library plans, with door roles, stair openings, both lower bypasses, and actual shelf standing tiles](../media/library-upper-v138-floor-plans.png)

## Furnishing and materials

Reading shelves hold five to eight finite reference books each. The study tables carry notebooks and a pencil. Their stock uses the signed fixture position, facing, and level, so the same item is visible on the shelf and reachable from its working side. [Stock recipe](../../crates/sandbox_world/src/stock.rs)

The setback has its own brick wall faces, steel sashes beside clear reading bays, a low parapet, and a separate roof plane. The upper room uses original quarter-sawn oak with 133 mm courses. The reserved circulation uses cream stone-fleck linoleum. Both surfaces use metre-scaled albedo, normal, and packed roughness and occlusion maps. Six maps rebuilt byte-identically. All 60 compressed mip levels decoded. [Civic shell](../../crates/bevy_client/src/assembly_view/civic.rs) · [Original material builder](../../tools/art_pipeline/build_library138_surfaces.py) · [Material verification](../../local/verification/library-upper-v138/art/library138-materials.json)

## Native visits

Both libraries were reached from the public approach. The player climbed the signed stair, reached a reading chair and a working book shelf, and took one reference book. The narrow branch started with eight books and the wide one with five. The compact native run recorded 21 signed states. Its actual held-book save started the release build byte for byte. The 13-state cold continuation restored the book in hand, returned it to the same shelf, and descended to grade. The final renderer retains the lower brick and roof materials in the upstairs section. [Both warm routes](../../local/verification/library-upper-v138/capture/native-library-warm-verification.json) · [Compact cold replay](../../local/verification/library-upper-v138/capture/compact-731-active-reading-verification.json) · [Release cutaway](../../local/verification/library-upper-v138/capture/compact-cold-731/v138/cold/frames/stop-cold-upper-item-held.png)

The matched v137 and v138 grade visits covered 18 signed states on the main public route and 22 on the independent after-hours route. The main route took and returned a notebook. The meeting route opened only its side door, leaving the main door and the divider closed. Timed events and saves matched after normalizing the generator version. The matched routes also produced identical decoded PCM, 508,800 samples on the main route and 459,200 in the meeting wing. The new stair and upper shell change the native picture in v138. [Grade and after-hours comparisons](../../local/verification/library-upper-v138/capture/native-library-grade-verification.json)

All seven serial launches selected DX12 on the docked RTX 4090. The GPU peaked at 36.39 °C, with no hardware or renderer alerts over 645.80 seconds of captures. Strict workspace Clippy and formatting checks passed. [Guard receipts](../../local/verification/library-upper-v138/capture/guard-summary.json) · [Release fingerprints](../../local/verification/library-upper-v138/capture/release-fingerprint.json) · [Clippy log](../../local/verification/library-upper-v138/clippy-release.log)
