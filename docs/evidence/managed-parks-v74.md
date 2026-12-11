# Managed park planting research

The complete park now supplies the constraints for its plants. In earlier saves the renderer drew a separate shrub symbol at each planting tile. The v74 pilot chooses trees, low shrubs and ground cover, then passes the signed placements and size limits to Bevy.

## Placement

The solver ranks existing beds first, fits a canopy against the path, bench and shelter footprint, and spaces tree stems at least five metres apart. A bed with inadequate space gets a low shrub. If fewer than two canopy trees fit, the planner considers interior lawn and reserves at most two new stem cells. The crown has to fit over planted ground. The stem blocks its own cell. Leaves and flowers use a separate seeded distribution around the beds, and their density declines with distance. The layer stays clear of bench approaches. A short shrub can occupy an existing bed under a pavilion while keeping clearance below the beams.

The generated position, type, size and yaw set the visual limits. Bevy measures each original tree form's maximum radial and vertical extent across all available detail meshes, then scales them with one transform. Ownership goes to the signed trunk chunk. Understory cards reuse the original atlas, with fewer cards farther away. The simulation still uses its existing fauna and habitat model. [Park fitting](../../crates/worldgen/src/regional/neighborhood_park/planting.rs) · [Native vegetation projection](../../crates/bevy_client/src/assembly_view/outdoors.rs) · [Add-on source study](../blender-pcg-study.md)

## Tested sites

| Seed and program | Center | Signed walk through the park | v74 plants |
| --- | --- | ---: | --- |
| 731 village green | (−60121, −18861) | 94 paved steps | 2 oaks, 3 shrubs, 8 flower groups, 38 ground-cover groups |
| 731 formal garden | (19665, −214342) | 72 paved steps | 5 birches, 99 shrubs, 206 flower groups |
| 42 neighborhood square | (55899, −192397) | 72 paved steps | 2 birches, 14 shrubs, 29 flower groups, 107 ground-cover groups |

The park integration tests cover 45 parks across three additional world seeds. They compare v73 and v74 signed tile reads, reconstruct v74 independently, and visit the chunks in reverse order. A changed source tile must have been lawn and now hold a tree. Tests also cover the existing frontage and path contract from v41. Actual player routes and cold saves are verified separately. [Park tests](..\..\crates\worldgen\tests\ecology\neighborhood_parks.rs)

Six native recordings use the same Bevy executable and paired camera itineraries. Their logs verify the NVIDIA GeForce RTX 4090 with Direct3D 12. Each pair agreed with the CPU proof at every signed position. Both versions saved and cold-loaded the route endpoint. The native final saves match field for field apart from the generator version. Decoded audio matches byte for byte across each pair. The difference remains most apparent in the established formal garden. The village green leaves a broad open lawn, and the low plants still reuse the existing meadow textures. The formal garden would produce up to 1,113 low plant cards if the entire site were at near detail. That is a projection count from the recipe, with frame cost still to measure before expanding the fit to streets and larger grounds. Building fronts, paving profiles, plant asset quality and district-wide arrangement need their own fits and art work.
