# Fitted lighting in hotel lobbies and service passages

The reception lights fit above existing counters with visitor and staff approaches. The waiting light lands over the coffee table, rug, or an adjacent cell where the floor above can support it. The service corridor uses four guarded wall fixtures spaced four metres apart, alternating sides along the measured passage. The cutaway keeps only the fixtures attached to retained walls. [Fixture fitting](../../crates/worldgen/src/furnishing/lodging/public_light.rs) · [Fitted fixture models](../../crates/bevy_client/src/assembly_view/hotel/lighting.rs)

At runtime the reception gets warm twin opal pendants. The waiting group gets a lower-intensity enamel and brass drum. Neutral wall fixtures light the staff aisle. These sources replace nearby generic lights in the same room. Both the geometry and light activation use the current openings on the resolved floor. A fixture that falls behind a closed interior door follows the same visibility rule as the existing interior lights. [Interior light system](../../crates/bevy_client/src/assembly_view/interior_light.rs)

In the installed reference hotel, opening one guest door changed the measured hall illumination from 63 to 143 out of 255. Closing it restored 63. Compiled Java also handles locally switched sources and light reaching a neighboring tile separately. The v116 fit uses that distinction to place the visible local sources while reusing the sandbox's existing interior visibility. [Installed hotel observations](lowrise-hotels.md#what-the-installed-renderer-does-at-a-guest-door)

| Property | Reception | Waiting | Service |
| --- | ---: | ---: | ---: |
| Mixed-use lobby, seed 42 | 2 | 1 | — |
| Dining hotel, seed 42 | 1 | 1 | — |
| Mixed-use and dining holdouts, seed 731 | 1 each | 1 each | — |
| Staff passage, seed 42 | — | — | 4 |
| Rotated staff passage, seed 13781 | — | — | 4 |

The generator check covers counter access, overhead support, absence of doorway and stair conflicts, and four exact wall contacts on both corridor orientations. It also removes the overhead support in a control and checks that the public fixtures are omitted. [Lighting regression](..\..\crates\worldgen\tests\buildings\hotel_public_lighting.rs)

## Native comparison

| View | v115 | v116 |
| --- | --- | --- |
| Mixed-use reception | ![Existing lobby palette with generic room lighting](../media/hotel-waiting-mixed-v115.jpg) | ![Opal pendants pick out the counter and a separate drum lights the waiting area](../media/hotel-light-reception-mixed-v116.jpg) |
| Dining reception | ![Reception desk and chairs before the task lighting](../media/hotel-waiting-dining-v115.jpg) | ![Supported local lights reveal the blue desk and sage chairs](../media/hotel-light-reception-dining-v116.jpg) |
| Staff entrance, seed 42 | ![Service landing lit by the generic room lights](../media/hotel-light-service-42-v115.jpg) | ![A guarded lamp and defined pool mark the staff entrance](../media/hotel-light-service-42-v116.jpg) |
| Rotated passage, seed 13781 | ![Full passage from the same high camera](../media/hotel-light-service-13781-v115.jpg) | ![Alternating pools of light show the length of the passage](../media/hotel-light-service-13781-v116.jpg) |

In the same 50 × 43 pixel patch of matte corridor floor on seed 42, median 8-bit image luma rises from 54 to 70. The 95th percentile rises from 58 to 75 and the floor texture stays visible. The entrance leaf now follows its open state in the same view. The measurement uses the original 1440 × 900 still and excludes the doorway, character and light fixture.

The four warm pairs match 83, 68, 23, and 23 signed positions respectively. Arrival, door and stock events match, as do the terminal save bytes after normalizing the generator field. All 2,249,600 decoded audio samples match across the four pairs. In the seed 42 cold pair, both replays return the carried unit of beans and restore two units at the prep fixture. Their terminal saves match after version normalization. Both cold clips contain a video stream only.

Eight new serial DirectX 12 captures ran on the docked RTX 4090. The longest took 101.86 seconds. Peak sampled GPU temperature was 37.08 °C. All runs completed on the same boot with no new WHEA or display alert. The guard bounded each telemetry query to four seconds and each sandbox process to 150 seconds.

Room switch and electrical power simulation remain open.
