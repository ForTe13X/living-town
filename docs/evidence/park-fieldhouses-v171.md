# Park-connected fieldhouses in v171

## Illinois site plans

The Kells Park schematic places its public entrance beside park walks and gives servicing an approach at the back of the site. The Piotrowski Park improvements distinguish the main asphalt walk from local concrete connections into individual facilities. In the generated neighborhoods, the public park walk follows existing paving into a compact fieldhouse. A separate rear path starts at the equipment door and reaches a street edge. [Kells site plan, PDF p. 26](https://pbcchicago.com/wp-content/uploads/2025/03/Exhibit-E_RP_BA_11340KellsParkFieldhouse_100SchematicDesignPackage_20250317.pdf#page=26) · [Kells architectural plans, PDF p. 29](https://pbcchicago.com/wp-content/uploads/2025/03/Exhibit-E_RP_BA_11340KellsParkFieldhouse_100SchematicDesignPackage_20250317.pdf#page=29) · [Piotrowski site sheet](https://www.chicagoparkdistrict.com/media/42411/download?inline=#page=1)

## Generated approaches

![Two measured neighborhood, frontage and rear service plans with their signed routes](../media/park-fieldhouses-v171-plans.png)

Once streets, home frontages and parks are available, the generator can fit one fieldhouse per eligible district. A candidate needs a walk from an occupied home frontage to its park and another signed walk from that park to the public door. The rear approach has its own three-metre pavement and crosses a retained sidewalk along a measured grade. Its width is sized for staff and handcarts. Each site fits its forecourt, canopy posts and building within its clear ground envelope. The fitter favors candidates that disturb fewer trees and clears decorative planting only where its envelope intersects the new footprint or paving. [Site selection](../../crates/worldgen/src/regional/civic/park_access.rs) · [Rear approach fit](../../crates/worldgen/src/regional/civic/park_access/rear.rs)

| Ordinary seed | Public door | Home to park | Park to fieldhouse | Rear door to street |
| --- | --- | ---: | ---: | ---: |
| 42, neighborhood square | `(76556, -232357)` | 49 m | 98 m | 22 m |
| 731, formal garden | `(112982, -290255)` | 48 m | 112 m | 14 m |

Both measured buildings use the compact 17 × 20 m plan. The nine-metre threshold uses an original painted-steel canopy, separate materials for walk, threshold and service pavement, and two posts aligned to reserved blocker cells. The posts leave the centre of the walkway clear. [Canopy model and materials](../../tools/art_pipeline/build_fieldhouse171_entry.py)

The generated-world test checked actual walkable routes to both ends of the building, the clear porch center, street and sidewalk continuity, and the finished ground-level approach grades. It compared retained paths, park and parcel geometry, and the original civic sites against v170 on both seeds. [Cross-seed assertions](..\..\crates\worldgen\tests\ecology\park_fieldhouses.rs)

## Native gameplay

| Public entrance and retained sidewalks | Staff approach and equipment door |
| --- | --- |
| ![Player at the public walk looking toward the signed canopy](../media/park-fieldhouses-v171-entrance.jpg) | ![Player at the equipment door with the separate paved staff approach behind](../media/park-fieldhouses-v171-service.jpg) |

Native gameplay on the docked RTX 4090 followed the full public walk on seed 42 to borrow a basketball. The player carried it back to the park gate, saved there, and resumed at the gate to return it. The same storage cart went from six balls to five and back to six. The second seed followed the separate rear street and sidewalk crossing into the equipment room, then returned through the court and public lobby. Both visits used the actual doors, pavement, storage and in-game audio.

The four chapters contain 1,928 captured frames at 1440 × 900, lasting 2 minutes and 8.53 seconds. The lossless master reproduces all 3,084,800 captured audio samples exactly. The DX12 adapter logs identify the RTX 4090 for each chapter.

The v171 runtime read and reserialized the eight watched inventory checkpoints from the two archived v170 recreation-center visits, along with each visit's start, capture input and route-end saves. All matched byte for byte, and both archived walking routes still conformed to their saved waypoints.
