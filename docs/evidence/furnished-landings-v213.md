# Fitted upper residential landings, v213

An upper domestic stair can lead to a framed print and opal sconce on an opaque wall. A broader hall also admits a shallow display ledge with two signed sockets for books, ceramics or a small plant. Narrow landings use the print and sconce on their own. The display adds a focal point while leaving the passage clear. [Worldgen placement](../../crates/worldgen/src/furnishing/domestic/landing.rs)

The fitter walks the resolved floor from the upper stair and tests the candidate wall, opening, and access restraints. Compact houses use their circulation cells. Attached houses can use their signed upper landing program even when the floor tags it as a living area. Existing door contacts, window bays, floor props, and stocked shelf approaches take precedence. Layouts, interactions, and save schema use their existing contracts. [Ordinary-world tests](..\..\crates\worldgen\tests\buildings\residential_landing.rs)

## Art and light

The reusable catalog contains six component types across Arts and Crafts, Art Deco, and Bauhaus, with two variants of each. The original forms use timber structure for Arts and Crafts, stepped profiles and warm metal accents for Art Deco, and simple silhouettes and geometric prints for Bauhaus. The museum examples place those design choices in context. All 36 scenes rebuilt byte-for-byte in the 800,784-byte catalog. [Authoring recipe](../../tools/art_pipeline/build_landing213_bay.py) · Three-school scale comparison (external artifact: `verification/domestic-landing-v213/art/landing213-scale-comparison.png`) · [Stickley sideboard, The Met](https://www.metmuseum.org/art/collection/search/7509) · [Ruhlmann, The Met](https://www.metmuseum.org/exhibitions/listings/2004/ruhlmann) · [Albers, MoMA](https://www.moma.org/collection/works/79438)

The room cutaway retains the signed mounting bay where the fittings can be seen. The print and ledge use the wall face as their support plane. The opal emitter shares the visible sconce socket, 157 mm toward the hall and 23 mm below the center. Its occupied room gives it up to 22% of the nearest ceiling light's output. It uses the existing room visibility and threshold checks. The active floor has at most one additional local point light with a 3.4 m range. [Dressing and socket projection](../../crates/bevy_client/src/assembly_view/dressing/landing.rs) · [Room light integration](../../crates/bevy_client/src/assembly_view/interior_light.rs)

## Ordinary generated houses

Three paired CPU walks started outside and opened the signed front door. Every route used the real stair in both directions and stopped at an upper viewing tile. The v212 and v213 building plans, signed moves, door events, stair events, and starting and terminal save payloads agreed apart from the generator version. Route and layout receipts (external artifact: `verification/residential-landings-v213-native`)

| House | Front door | Upper mounting bay | Fitted contents | Signed steps |
| --- | --- | --- | --- | ---: |
| Compact detached, seed 731 | (8750, 127227) | (8750, 127217) | Arts and Crafts print, sconce, 788 × 185 mm ledge | 26 |
| Attached row, seed 42 | (52101, −213107) | (52102, −213107) | Arts and Crafts print, sconce, 788 × 185 mm ledge | 34 |
| Attached row, seed 42 | (51851, −212969) | (51851, −212976) | Bauhaus print and sconce | 20 |

A separate ordinary two-shelf house at `(52113, −213107)` admitted the ledge on a different wall bay. Both earlier shelf positions and working contacts were reachable in each generator. All 13 tracked copies kept their exact identities and weights, and both saves round-tripped. Stock and approach audit (external artifact: `verification/residential-landings-v213/shelf-audit/matched-shelf-audit.json`)

## Live frame timing

The compact visit was profiled in a focused 1440 × 900 game window on the docked RTX 4090 with DirectX 12 and recording disabled. The largest intervals from the initial pair clustered at the upper stair landing. The ascent and return both use that tile, and the profiler reports position for the five longest updates. The final build starts loading the shared GLB when an eligible house's ground floor opens and retains the catalog through the storey change. [Catalog request](../../crates/bevy_client/src/assembly_view/dressing.rs) · [Initial pair](../../local/verification/residential-landings-v213/live-profile.json) · [Repeat pair in reverse order](../../local/verification/residential-landings-v213/live-prefetch-profile.json)

| Build and generator | Update p95 | Longest sampled update |
| --- | ---: | ---: |
| Initial executable, v212 control | 18.33 ms | 37.35 ms |
| Initial executable, v213 | 20.05 ms | 65.66 ms |
| Final executable, v212 control | 18.06 ms | 38.66 ms |
| Final executable, v213 | 19.33 ms | 34.11 ms |

The final pair measured a 1.27 ms increase in update p95 with the furnishings. Stream-view CPU p95 across its 12 samples per version was 5.51 ms for v212 and 5.42 ms for v213. Each version had one run per executable.

## Matched in-game walks

The final build completed the three routes on the docked RTX 4090 using DirectX 12. The pairs matched across 80 tile transitions, 33 stops, three front-door openings, six stair transitions, decoded PCM audio, and terminal saves apart from the generator version. Seventeen of the 21 matched ground-floor and exterior stills agreed pixel for pixel. The upper comparison shows the lit display on its backing wall, room for the player to pass, and dark adjoining rooms behind closed doors. The candidate reel contains 1,174 native frames at 15 fps. 78-second gameplay reel (external artifact: `verification/residential-landings-v213/furnished-landings-gameplay.mp4`) · Matched game views (external artifact: `verification/residential-landings-v213/matched-landing-views.png`) · [Native receipts](../../local/verification/residential-landings-v213/native-checks.json)

Twenty focused domestic, lighting, mounting, and ordinary-house tests passed. Workspace formatting and warning-denying Clippy passed.
