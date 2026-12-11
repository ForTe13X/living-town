# Fitted HighStreet receiving doors

The two goods doors belong to the shop's signed receiving bays. The renderer takes the anchor and outward normal from the grade elevation. An opening on either side of the map uses the same module through that frame. The public and private doors have their own recorded roles. [Signed façade](../../crates/worldgen/src/regional/tract/compound/highstreet/facade.rs) · [Receiving-bay binding](../../crates/bevy_client/src/assembly_view/highstreet_facade.rs)

## Local source measurements

The installed Java door carries a fixed signed threshold and a separate opened sprite edge. Its collision path releases the closed edge in the ordinary open state. The inspected Procedural Interiors assembly places the leaf, latch, handles and moving hinge half around one pivot, with the jamb and fixed hinge half outside that transform. Three authored exterior assemblies measured about 1.035 m wide and 2.159 m high at grade. The iCity library selects an entrance assembly during ground-floor façade fitting. Those observations inform the original Bevy fit, whose dimensions follow its own one-metre bay. [Read-only Java, packed map, and Blender source study](../../local/reports/highstreet-entry92/reference/README.md)

## Door assembly

The shared module seats the frame at the original wall. It carries the same frame, sill and 0.778 m leaf in Base and Detailed. The produce receiving door has a sheet-metal face and taller kickplate. The stationery receiving door uses horizontal wood grain and rails. Detailed adds material scans and relief to the same moving assembly. The brick above the head uses the surrounding façade finish. The sill and frame stay with the wall, while the leaf, handles and moving hinge plates share one pose. The game switches poses on door interaction. [Bevy kit](../../crates/bevy_client/src/assembly_view/highstreet_entry.rs)

In the standard 2.14 m frame the jamb opening is 0.784 m wide. With the door fully open, the narrowest horizontal span at the lever is 0.6845 m. Sampling 901 angles from closed to fully open found zero overlaps between either jamb and the tested moving solids. The world regression matches all compound and façade records in seed 42 across v91 and v92 and checks the three receiving tiles and both orientations for standard and compact shops. [Sweep measurement](../../local/reports/highstreet-entry92/swing.json) · [World regression](../../local/reports/highstreet-entry92/world-regression.log)

The façade bay exposes its fixed frame measurements in millimetres. The Base and Detailed door art both use that frame to place the jambs, sill, lintel and leaf pivot. The frame describes the outer opening limits. Each art family fits its own materials, surface relief and hardware within those limits. [Frame dimensions](../../crates/worldgen/src/regional/tract/compound/highstreet/facade.rs)

## Existing native evidence

Polished v92 captures matched v91 in both compact orientations on the RTX 4090. Those visits matched 38 and 20 signed positions respectively, including two stock actions and exact decoded audio in each pair. Two surviving standard-site Radeon recordings also matched 18 signed positions, both stock actions, and every decoded audio sample. Each pair's terminal save matched after normalizing the generator field. Recovered comparison and provenance (external artifact: `recovery/highstreet-entry92-a0246884/README.md`)

The three actual v92 held-notebook checkpoints agree with their CPU controls on the signed position, the opened receiving door and the stock ledger. They carry live NPC state and clock phase that the staged CPU controls lack. One terminal in seed 731 also differs on a secondary open interior door. The earlier CPU cold-load proof applies to the staged save. The actual in-game checkpoint still needs a fresh native load.
