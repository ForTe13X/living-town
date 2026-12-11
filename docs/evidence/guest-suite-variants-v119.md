# Fitted guest suite variants in v119

## Plans and finishes

The suite fit takes the exact guest and bath cells, the occupied fixture footprints, and each fixture's clear working face. It traces a walk from the guest entrance through the signed bathroom door. Beds, storage, desks, seating and media then seed the functional areas around that route. The bathroom remains a separate area behind its existing partition. The colors on the atlas show floor use. Solid strokes show physical walls.

The layout class uses measured guest area and remaining clear floor. An extended suite also needs an operating work or seating area. A separate seeded selection assigns the finish tier. Serviceable rooms can set out stationery. Refined rooms can add a reading group, and premium rooms can fit ceramics and a miniature maple or mount a painting on a suitable wall. Selected bookcases gain a collection above the lending shelves. Each placement uses its fitted furniture face and leaves the finite stock area on the front of the support. Bedding uses existing dye lots on the applicable bed assemblies.

The v119 survey exercised 644 ordinary suites on seeds 42, 731 and 191 in mixed-use and low-rise hotels and motor courts. It found 12 compact, 372 standard, and 260 extended layouts. Each layout class appeared in all three tiers. Repeated suites of the same measured size and tier received different combinations when their supports admitted them.

| Fitted decorative group | Signed placements |
| --- | ---: |
| Stationery | 80 |
| Open book and pencil | 145 |
| Ceramics and miniature maple | 130 |
| Bookcase collection | 3 |

The regression compares floor cells, wall and door edges, fixture slots, and stairs with v118. It checks that all room cells and fixture footprints belong to exactly one zone, all reported work positions are clear, and the bath route uses the signed door. It also checks that repeated supports, tabletop lamps and previous displays are excluded from the new fit. [Suite rules](../../crates/worldgen/src/furnishing/lodging/suite.rs) · [Survey test](..\..\crates\worldgen\tests\buildings\lodging_furniture.rs) · [Interior program plan](../interior-programs-plan.md)

![Compact, standard and extended plans at the same premium tier, paired with the v118 plans](../media/suite-layouts-v119.png)

The layout atlas samples 763 suites including the 119 additional rooms at the signed mixed-use hotel used in the game capture. Its three examples measure 28, 48, and 56 square metres, including the bath. The finish sheet matches the same rotated footprint of 42 dry and 6 bath squares across three tiers. The witness sheet marks the same room addresses used in the native runs. [Fixed-size finish comparison](../media/suite-finish-tiers-v119.png) · [Signed witness plans](../media/suite-witnesses-v119.png)

The exporter accepts a seed, generator version, and optional building entrance coordinates. It emits the signed cells, walls and doors, occupancy, operating positions, paths, and display mounts. The Python renderer accepts multiple TSV exports. It can match tiers on the same footprint or choose three specific signed entries.

```powershell
cargo run -p worldgen --example guest_suite_atlas -- 42 118 > seed-42-v118.tsv
cargo run -p worldgen --example guest_suite_atlas -- 42 119 > seed-42-v119.tsv
py tools/draw_guest_suite_atlas.py seed-42-v118.tsv seed-42-v119.tsv --out seed-42-plans.png
```

The mounted assets use the existing 0.779 m desk, 0.613 m nightstand, 0.895 m counter, and 1.755 m bookcase crown. With the narrowest tested nightstand, the maple clears the outer edge by 17.9 mm and the ceramics by more. The closest desk group leaves 82.5 mm to the finite stock tray. [Plan exporter](../../crates/worldgen/examples/guest_suite_atlas.rs) · [Blueprint renderer](../../tools/draw_guest_suite_atlas.py) · [Mounted groups](../../crates/bevy_client/src/assembly_view/dressing/lodging_decor.rs)

## In-game comparisons

The same native Bevy build loaded matched v118 and v119 saves for each route. The mixed-use visit starts from the save made after check-in and stays inside the assigned suite. The two dining visits enter suites at different orientations. They open their bath doors and finish back in the hall. In v119, upstairs guest rooms and baths support the ordinary camera's Q turns. The fixed comparison uses those angles for both generators, including the default hall angle on exit.

| Signed suite | v118 | v119 |
| --- | --- | --- |
| Mixed-use 42, level 2, entrance `(63692, -214167)`. The premium fit places art on the bed wall, ceramics and a miniature maple on the stand, and an open notebook and pencil on the desk. | ![Two-bed mixed-use suite before the new displays](../media/suite-mixed-premium-v118.jpg) | ![The same mixed-use suite with fitted painting, ceramics, maple, and notebook](../media/suite-mixed-premium-v119.jpg) |
| Dining 42, level 1, entrance `(-3607, -261050)`. The bath and writing table are visible together in the reverse view. | ![Dining suite and bath with an empty writing table](../media/suite-dining-42-v118.jpg) | ![The same guest suite with the writing set on its table](../media/suite-dining-42-v119.jpg) |
| Dining 731, level 1, entrance `(-55474, 136119)`. The writing group aligns on the rotated desk near the wet area. | ![View toward the empty desk and the bathroom](../media/suite-dining-731-v118.jpg) | ![The rotated desk with an open notebook and pencil](../media/suite-dining-731-v119.jpg) |

The 27 paired stops covered 91 signed positions. Every route and event sequence matched. Terminal saves matched byte for byte after normalizing only the generator field. All 1,612,800 decoded PCM samples matched. The images show the intentional art differences. Six serial captures used the docked RTX 4090 on DX12, with a peak reported temperature of 37.68 °C and no new WHEA or display alerts during the runs.

The images above are matched crops from native 1440 × 900 frames. The in-game witness covers the writing, ceramic, planting and painting changes. Stationery and the bookcase collection are covered by the measured support and plan survey. [View controls](../../crates/bevy_client/src/bin/sandbox.rs) · [Signed witness plans](../media/suite-witnesses-v119.png)
