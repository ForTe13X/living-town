# Apartment lobbies and shared landings

## Room and route fit

The fit starts at the signed grade entrance or the landing served by a real stair. It follows the connected public circulation and grade reception cells. Dwelling boundaries and the separate retail program of a mixed-use tower delimit the common floor. Signed partition edges interrupt the route, and stair wells keep their gaps.

The lobby fits mailbox doors, a noticeboard, a wall sconce, and a bench where the layout provides enough space. A planter needs its own supported bay. Solid interior supports take precedence. Every loose fixture has a clear parallel walking lane, and removing its entire cell from the common route still leaves all the served thresholds reachable. Fitted wall displays and lights avoid the protected door and stair cells. Landings fit a numbered plaque and a sconce at supported walls along the connected hall.

The circulation is still the original geometry. The fit keeps the original entrance, room, stair, and dwelling anchors. The new details use the regular cutaway path, with tall reveal panels displayed from the room side.

## Materials and light

Honed terrazzo follows the lobby and linked common halls. The finish reaches the cutaway wall face inside coarse wall cells. A border and thin inlay terminate at doorways, and the finish closes the diagonal where two supported walls meet. An inset mat marks the first lobby cell inside the signed entrance. The real treads carry the same aggregate texture and a dark nosing underfoot. The original 512² maps use a seamless 1.60 m repeat with a full mip chain. Crushed marble and quartz chips span approximately 5–34 mm, with a median roughness of 0.60. Independent asset builds produced identical map bytes.

Oak and brass finish the Arts and Crafts fittings. Art Deco uses bronze highlights and stepped profiles. Bauhaus uses a quieter slate and enamel palette with plain forms. The visible sconce and its light derive from the same measured point. Ceiling fixtures continue lighting longer stretches between the sconces.

Illinois's record of the Island Terrace Apartments documents mailbox doors, notices, a door mat and a continuous hard-surface vestibule. The Randolph Tower renovation retains patterned terrazzo and wainscoting in its public rooms. The Ridge Avenue plans show how a residential lobby and separate retail frontage share a block. [Illinois historic building record](https://dnrhistoric.illinois.gov/content/dam/soi/en/web/dnrhistoric/preserve/recordation/il-habs-ck-2024-4.pdf#page=32) · [Randolph Tower](https://hparchitecture.com/randolph-tower/) · [Ridge Avenue](https://www.searlarch.com/ridge-avenue?itemId=vz4s679hqq4rwk1zl54ooxawty0fnt)

## Plan and mesh checks

| Ordinary regional plan | Grade door | Storeys checked | Grade furnishings |
| --- | --- | ---: | --- |
| Arts and Crafts Metro, seed 42 | `(62972, −212471)` | 10 | Mail bank, board, bench, planter, sconce |
| Art Deco Metro, seed 42 | `(63069, −212471)` | 9 | Mail bank, board, bench, planter, sconce |
| Bauhaus mixed-use Metro, seed 42 | `(62795, −212471)` | 13 | Mail bank, board, bench, planter, sconce |
| Arts and Crafts Metro, seed 731 | `(53758, −206336)` | 11 | Mail bank, board, bench, planter, sconce |

The plan checks covered 43 floors and 98 fitted fixtures. A CPU geometry harness covered the six fixture roles in all four directions, three schools and several mailbox capacities and floor numbers. The widest fixture measured 0.88 m. The nearest fixture edge remained at least 0.17 m from its host cell centre. Nineteen focused project tests passed with workspace format and strict all-target Clippy checks.

## Native gameplay

| Generated visit | Highest landing | Signed stops | Frames at 15 fps |
| --- | ---: | ---: | ---: |
| Art Deco Metro, seed 42 | 1 | 9 | 328 |
| Bauhaus mixed-use Metro, seed 42 | 2 | 9 | 336 |
| Arts and Crafts Metro, seed 731 | 2 | 8 | 291 |

Each v198 route enters through its original door, crosses the shared lobby, and uses the ordinary stairs. The 1440 × 900 gameplay comparison uses the Bevy camera and the docked RTX 4090 on DirectX 12. All three pairs have identical input and terminal saves, signed route events, and decoded 24 kHz PCM. The three candidate captures completed in the same boot with no new hardware or display events. A few concave corners expose short trim ends in the cutaway.

Local captures and receipts are under `local/verification/apartment-commons`. The comparison figure preserves exact screenshot pixels at matched camera poses. The combined gameplay recording contains 955 native frames. The JSON receipts include hashes for the video, source frames and crops, and the saved and decoded audio results.
