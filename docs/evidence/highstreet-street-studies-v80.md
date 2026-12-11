# Street-facing studies above HighStreet

Generator v80 fits a private reading room into the dead end of the second upper hall where the building's real walls, floor support and circulation allow it. The fit closes the end of the remaining hall, replaces one cell of the old flat wall with an internal door, and assigns the reclaimed cells to the existing flat. The player reaches the room through the original flat entrance. The two new sashes belong to the study's outside wall and project through the signed v79 façade plan.

## Fit and furnishing

- The study needs a two-cell-wide hall end over the lower floor. The fit checks the landing and both stair flights, the original common and private routes, any existing fitted body or working square, both sash approaches, and the place to stand at the new internal door.
- A desk and chair fit as a pair. The selected chair preserves a route past the furniture to both curtains. The rest of the flat keeps its living, kitchen, bath and bedroom geometry and existing furniture. An unfit room keeps its earlier floor and elevation.
- An original walnut and leather desk occupies 0.884 × 0.454 m, with a 0.748 m writing surface, aged brass pulls and space under the front for the seated pose. The fitted terminal and lamp stand on the worktop. Notebooks and pencils have a separate support rectangle. The stock display and hand pose use that measured rectangle. An independent mesh check tested 289 points on the deck and verified clear space around the terminal, screen, lamp and stock. [Art builder](../../tools/art_pipeline/build_highstreet80_window_study.py) · [Worktop verification](../../local/reports/highstreet80/worktop-receipt.json)

The activity uses the normal chair, interactive terminal and household document. The lamp follows its actual place on the worktop. Sage limewash, oak floorboards and a timber dado distinguish the study from the original hall. [Room fitter](../../crates/worldgen/src/regional/tract/compound/highstreet/study.rs) · [Furnished room projection](../../crates/bevy_client/src/assembly_view/dressing/activity.rs)

## Four-seed survey

| Seed | Fitted / sampled | Six square metres | Eight square metres | Ten square metres |
| --- | ---: | ---: | ---: | ---: |
| 42 | 28 / 51 | 5 | 3 | 20 |
| 731 | 21 / 54 | 2 | 0 | 19 |
| 99173 | 23 / 58 | 1 | 3 | 19 |
| 20261117 | 20 / 46 | 1 | 1 | 18 |
| Total | 92 / 209 | 9 | 7 | 76 |

The 99173 holdout at `(118236,92358)` has four possible bedroom-side doorway stands. Three original fixtures and the cot occupy them, so the study fit declines. The geometry tests compare grade and +1, both stair flights, old +2 props and room use, original kitchen and domestic records, and the common and private routes. Tests cover the named opposite orientations and the held-out rejection. [Survey and rejected floor](../../local/reports/highstreet80/worldgen/report.md) · [Worldgen tests](..\..\crates\worldgen\tests\buildings\highstreet_study.rs)

## Native visits and save checks

| Site | Native walk | Evidence |
| --- | --- | --- |
| Seed 42 at `(63109, −212306)` | Six-square-metre study, 44 signed positions, and two flights | [Full visit](../../local/evidence/highstreet80/north/v80/visit.mp4) · [Matched street view](../../local/evidence/highstreet80/study-street-north-comparison.png) · [Seated study](../../local/evidence/highstreet80/study-interior-north.png) |
| Seed 731 at `(54080, −206321)` | Ten-square-metre study on the opposite road heading, 41 signed positions, and two flights | [Full visit](../../local/evidence/highstreet80/south/v80/visit.mp4) |
| Held-out seed 99173 | Original flat and blank street wall at the matched street angle | [Fallback visit](../../local/evidence/highstreet80/holdout/v80-street/visit.mp4) |

Both visits cross the original flat door and the new study door, sit at the desk, and save the entered text as revision 1 before resuming it in a cold process. The northern cold comparison also loads the exact save emitted by the full native visit. A separate walk opens, closes, and reopens one sash curtain from its operating square. The drawer visit takes and returns one notebook, with fixture stock moving from three to two and back to three. [Native route and save receipts](../../local/reports/highstreet80/native-comparison.json) · [Notebook action](../../local/evidence/highstreet80/north/v80-stock/visit.mp4) · [Curtain action](../../local/evidence/highstreet80/north/v80-curtains/visit.mp4)

The declined-fit replay matches terminal save bytes after normalizing the generator version. Its three checkpoint stills match pixel for pixel. The final 30 of 47 raw frames match, with differences in the first 17 frames. Loading the exact original v79 save in the v80 client gives identical terminal save bytes and reproduces the same final 30-frame match. All recorded cases identify the RTX 4090 with DirectX 12 at 1440 × 900.

Four focused worldgen tests, 159 workspace library tests, and 172 Bevy sandbox tests passed. Each broad suite retained one existing ignored test. Formatting, strict all-target Clippy, and the byte-identical mesh rebuild passed. [Workspace results](../../local/reports/highstreet80/workspace-lib-tests.log) · [Client results](../../local/reports/highstreet80/bevy-sandbox-tests.log)
