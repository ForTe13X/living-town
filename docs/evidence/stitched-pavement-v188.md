# Continuous stitched roads and walk joins, v188

## Roads

Stitched roads now draw asphalt from the combined outline of their surveyed legs, including the straight approaches where they meet. The outline uses each leg's surveyed width. The asphalt and a 24 cm gravel shoulder are clipped with the same world-coordinate samples on both sides of a chunk edge. The renderer draws the adjoining soil below this contour. Bridges, town streets, ramps and fitted facility surfaces keep their own paving. Lane markings retain their clearance at junctions and bridge approaches. [Road contour](../../crates/bevy_client/src/assembly_view/arterial/edges.rs) · [Available road ground](../../crates/worldgen/src/regional.rs)

## Pedestrian joins

An ordinary path meeting a sidewalk or turning beside a lawn can carry a 42 cm inside corner at the existing paving grade. All three walk cells at the corner must already connect. The arc attaches tangentially to the two existing edges and carries its own curb face. Crossing ramps, designed parks, trade paving and custom frontage finishes use their existing detailing. [Curb geometry](../../crates/bevy_client/src/assembly_view/tract/curbs.rs) · [Frontage ownership](../../crates/bevy_client/src/assembly_view/tract.rs)

The release changes drawn surfaces. Movement continues to use the signed road and walk cells. Archived world versions retain their original appearance. Native comparisons use the same gameplay camera and its 4× MSAA and medium FXAA throughout. [Camera profile](../../crates/bevy_client/src/bin/sandbox.rs)

## Verification

Matched native v187 and v188 routes covered the open-country bend at `(-111960, 45356)` and the town junction at `(-114442, -64011)` on seed 42. On seed 13781 the walk covered the post-office frontage, including the two sidewalk connections and the inside edge of the turn near the entrance. The comparison shows the former shoulder steps and junction strip replaced by continuous paving. The post-office verge meets the same concrete around each rounded corner.

The three v188 clips contain 445 original 1440 × 900 frames at 15 fps. Each matched v187 clip had the same frame count and an identical decoded PCM stream. Route events matched exactly and the end-save contents matched apart from the generator version. All six recordings used the RTX 4090 through DX12 on the same boot without new hardware or display events.

Nine focused tests passed for arterial and county seams, intersection ownership, paint clearance and curb geometry. An additional seed 731 survey confirmed that all four adjacent chunk queries returned both signed legs at a 26.8° bend and that all 25 tested centerline positions retained their road terrain. Workspace formatting and strict Clippy passed.
