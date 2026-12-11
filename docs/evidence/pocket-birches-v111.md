# Compact birches in pocket greens

The v111 planting pass admits a compact birch where its 1.4 m crown radius fits entirely inside clear rear-bed or lawn cells. Both the trunk and the full crown stay clear of walkways, benches, shelter footprints, and reserved sightlines. The landscape fitter had already reserved existing verge canopies and adjacent property. Once the birch fits, the understory solver places the remaining flowers and shrubs around its actual root. [Fitted planting](../../crates/worldgen/src/regional/neighborhood_park/planting.rs)

The original birch asset has an open upper crown, pale branching bark and varied leaf density. Near, middle, and distant meshes share the measured 1.4 m by 4.2 m placement envelope. The CPU mesh check covered three shapes, three detail levels and four rotations. Their combined trunk and crown costs are 732, 388, and 256 triangles respectively. [Original tree meshes](../../crates/bevy_client/src/assembly_view/canopy/refined.rs)

| Seed | Signed trunk | Shrubs | Flower groups |
| --- | --- | ---: | ---: |
| 42 | `(76536, -232410)` | 3 | 7 |
| 13781 | `(43309, -228921)` | 2 | 9 |

| Garden | v110 planting | v111 compact canopy |
| --- | --- | --- |
| Seed 42 | ![Rear bed with flowers and shrubs](../media/pocket-green-42-v110.jpg) | ![A young birch casts shade across part of the brick path](../media/pocket-birch-42-v111.jpg) |
| Seed 13781 | ![The garden's cleared roadside planting bed](../media/pocket-green-13781-v110.jpg) | ![Young birch beside the existing benches and mature verge trees](../media/pocket-birch-13781-v111.jpg) |

In both sampled gardens, the walkable surface layout and both gates match v110. The planted cell blocks movement through the trunk. The two native RTX 4090 comparisons match all 18 signed positions, nine stops, normalized terminal saves, and all 484,800 decoded audio samples per pair. [Planting and walk regression](..\..\crates\worldgen\tests\ecology\pocket_greens.rs)
