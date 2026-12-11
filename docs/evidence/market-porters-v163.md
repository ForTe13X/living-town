# Staffed market receiving

Market annexes now put a porter behind the loaded cart. The same worker takes four apples from reserve to the assigned stall and pushes the empty cart back. An occupied next tile holds the worker and cargo at the edge of the aisle. The delivery keeps its place until the route clears.

## Layout and equipment

The Illinois Extension packing checklist calls for a worker washing station stocked with soap and towels. The Heron Pond Farm example puts a separate handwash fixture at the packhouse entrance and shows a foot control. The v163 fitter uses a clear bay opposite intake. It signs a backing wall, a walkable approach and a blocked fixture footprint. [Illinois Extension checklist, p. 2](https://extension.illinois.edu/sites/default/files/fresh_produce_packing_facility_checklist.pdf#page=2) · [Heron Pond Farm example](https://www.uvm.edu/extension/safe-easy-low-cost-produce-handling-hand-washing-stations)

The original model has a recessed stainless basin with a strainer and trap, splash guard, foot actuator, soap, towels and a shielded fixture. The model fits 0.856 × 0.691 m at floor level and reaches 1.482 m. Its 960 triangles and ten embedded textures rebuild to the same bytes. The geometry tests cover 272 compact and 65 extended annexes on seeds 42, 731 and 83557, including both orientations. They verify staff access, separation from the van and cart, and preservation of the archived layout. [Fitted compact and extended plans](../../local/verification/market-porter-v163/fitted-market-porter-plans.png)

## Porter movement and custody

The worker takes the measured handle of the existing handcart. Its load tilts together about the axle. The hand pose accounts for the current handle position, and the legs extend from ground contacts. The pose settles upright at tile centers before a turn or a stop. Geometry tests check the two grip contacts, ground placement within 1 mm, and containment of the cart and body in the reserved cells. [Handling reference, p. 28](https://www.osha.gov/sites/default/files/publications/OSHA3213.pdf#page=28)

The world reserves both cells of a moving cart edge. If the player already occupies its next tile, the porter reserves only the current cell and waits. The stall's capacity reservation survives the pause. An uninterrupted two-tick handoff commits the held apples once, then the empty cart returns. The stock tests cover clearing the path, repeatable stepped and batched updates, restoration during a yield, and v162 serialization without a porter field. The wash station supplies spatial and art detail. The shift currently models cart travel and handoff.

## Native gameplay and replay

The 37.533-second native reel follows 13 observed stops. Seed 42 shows the compact wash station and the first four apples leaving reserve. At the stall, the porter yields with the load. The player steps aside, the cart fills the counter and returns empty. The player takes one apple and leaves three. Seed 83557 follows the extended annex from the dock through the separate cooler and cart exit. Five saved stock checkpoints reload byte-for-byte. [Gameplay recording](../../local/verification/market-porter-v163/gameplay-final/market-porter-gameplay.mp4) · [Native evidence receipts](../../local/verification/market-porter-v163/video-final-receipt.json)

The v163 executable replayed the archived v162 route with eight identical signed positions, five identical events, four byte-identical saves and 198,400 identical decoded PCM samples. Forty of 124 native frame hashes matched. Two of three held stills changed by one pixel each. Running the original v162 executable again matched 57 of 124 frame hashes and produced the same held-still difference counts and channel deltas. The five serial native runs used the docked RTX 4090 with DirectX 12. No new display or hardware events were logged and the measured peak was 39.56 °C. [v163 archive replay](../../local/verification/market-porter-v163/archive-receipt.json) · [Original executable control](../../local/verification/market-porter-v163/archive-control-receipt.json)
