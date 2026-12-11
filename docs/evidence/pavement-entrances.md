# Pavement edges and public entrances

## Roads and passages

The outer 16 cm of the gravel shoulder blends into the terrain. The solid shoulder and blended strip use the same aggregate scan, elevations and world-coordinate UV phase. County roads, stitched arterial bends and curved urban approaches share the treatment. Curved urban approaches also fade the gravel at either gate over a two-metre handoff. Asphalt extents, bridge owners and painted lanes use the existing survey. [County contours](../../crates/bevy_client/src/assembly_view/county_edges.rs) · [Stitched legs](../../crates/bevy_client/src/assembly_view/arterial/edges.rs) · [Curved approaches](../../crates/bevy_client/src/assembly_view/approach_curve.rs)

The lawn-side rounded join replaces the portions of the two straight curbs it covers. Its tangent ends meet the remaining curb faces at the paving grade. Ordinary joined cells omit the raised per-tile cap at these contacts. A join still needs three signed walk cells, including at least one path. Crossings, custom forecourts, residential walks and park paving retain their assigned treatment. [Path ownership](../../crates/bevy_client/src/assembly_view/tract.rs) · [Curb mesh](../../crates/bevy_client/src/assembly_view/tract/curbs.rs)

## Public entrances

An eligible grade-only shop or post office fits its door within the signed opening, between two jamb supports and an interior landing. The working leaf uses the existing hinge and opening direction. The fixed frame adds glazing above the leaf, a sill and a single supported canopy. Arts and Crafts, Art Deco and Bauhaus choose joinery profiles, finishes and metalwork from the local design school. A fitted retail fascia can retain its own shelter. The post-office entrance replaces the stacked gable and slab with one civic canopy. [Public entry fit and mesh](../../crates/bevy_client/src/assembly_view/commercial_entry.rs)

The change is in the client renderer. World generation, collision, route finding and the save format use their existing data.

## Verification

Twelve focused tests passed. They cover pavement continuity across signed chunk boundaries, the gravel coverage ramp, curb attachment in every orientation, and the same door hinge and swing across three design schools and four facings. Formatting, the sandbox build and strict workspace Clippy passed.

Five matched native pairs covered the road bend and curved approach on seed 42, the post-office walk on seed 13781, and the Wide and Compact print shops on seeds 42 and 731. The substrate transitions softened along the road and through both approaches to the curve. The post office shows one weather canopy and a framed entrance. Both stores opened the new leaf, processed one sheet and transferred one guide to the player. Every pair used identical start and route inputs and produced byte-identical signed route logs and final saves. Decoded game audio matched within each pair.

The five final captures contain 1,280 frames at 1440 × 900 and 15 fps, totaling 85.33 seconds. The original native frames and audio were captured on the RTX 4090 through DX12. The host stayed on the same boot with zero new hardware or display alerts during the recorded routes. The workstation evidence includes the before-and-after stills, per-route receipts and a chaptered gameplay reel.
