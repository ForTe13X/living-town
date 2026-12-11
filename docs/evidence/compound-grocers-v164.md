# Working compound groceries

Compound produce stores use their own rear receiving door, reserve shelf, public display, and checkout. A finite orchard shipment arrives at the rear bench, waits for handling, then moves to the stockroom. A second transfer fills the actual display. A shopper can take one of the delivered apples from the signed sales side.

## Store plans and finish

Chicago Market's schematic gives loading its own entrance and uses low shelving to preserve window sightlines. The LeClaire Courts proposal groups stock and prep behind the sales floor, with an open transverse aisle in front. The compound fit uses those adjacencies. The compact shop restocks a perimeter display. The extended shop keeps an existing island only where it can retain a continuous six-metre cross-aisle and adds a second, reachable perimeter display. [Chicago Market schematic](https://www.chicagomarket.coop/big_news_chicago_market_store_design) · [LeClaire Courts grocery drawing](https://gisapps.chicago.gov/gisimages/zoning_pds/PD1525.pdf#page=46)

The fit traces public, checkout, and service routes over the inherited floor before placing any artwork. The contact at each fixture is walkable and faces its real support. Receiving and reserve stay in the service rooms. The replenishment route uses the stockroom door and reaches the display without crossing the public entrance. Where it shares the sales aisle, the fit records those cells. The wider plan keeps space around the island without moving walls, doors, or neighboring storefronts.

The layout audit covered 127 compact and 88 extended shops across seeds 42, 731 and 99173. The compact 8 × 12 m example has 36 sales cells and three contacts shared by shoppers and replenishment. The extended 9 × 13 m example has 49 sales cells and one shared contact. The regression also tests a blocked rear entrance and compact fallback when the island support is missing. [Fitted grade plans](../../local/verification/compound-grocer-v164/plans/compound-grocery-grade.png)

The original pine and green-painted display and the oak co-op display use two live load decks at 0.420 and 0.960 m, each with 0.640 × 0.380 m of usable space. The receiving bench combines a clear 0.660 × 0.400 m worktop, receipt clamp and packaging shelf. The checkout has a separate till and weighing pan with an open right-hand stock support. The sales finishes pick out the checkout side and clear cross-aisle. Both street and interior views place live goods on the same supports. [Fixture build and audit](../../tools/art_pipeline/build_grocer164_fixtures.py) · [Checkout builder](../../tools/art_pipeline/build_grocer164_checkout.py)

## Finite stock

Visiting an admitted grocer can start an order from an orchard inside the 36 km catchment. The request depletes the same harvest ledger used by public markets, player harvest, and processing. An eight-apple receiving limit, a twelve-apple reserve, and a six-apple display constrain replenishment. In-transit lots reserve their destination until the handling tick. The save checks cover store receipts, transfers and player pickups. Archived generator versions retain their earlier layout and stock rules.

The stock regressions check batched and stepped updates, a cold reload during an internal transfer, rejection of a forged fixture address, conservation against the orchard's remaining stock, and matching stock at the display and in the storefront view. Handling currently advances by timed transfers. Visible clerk carrying and unloading remain open.

## Native gameplay and replay

The 22.933-second native recording visits the compact shop on seed 42 and the extended one on seed 731. Both runs follow eight actual apples from the rear bench to reserve. Six reach the sales display and five remain after the player takes one. All eight watched stock checkpoints reload byte-for-byte. Both new visits and the archived market replay used the docked RTX 4090 with DirectX 12. They logged no new display or hardware events and peaked at 39.62 °C. [Native recording](../../local/verification/compound-grocer-v164/gameplay-final/compound-grocery-gameplay.mp4) · [Custody and capture receipts](../../local/verification/compound-grocer-v164/video-final-receipt.json)

The v164 executable replayed the v163 market route with identical signed positions, thirteen timed events, checkpoint saves and 244,800 decoded PCM samples. All three held stills and 149 of 153 native frame hashes matched. Workspace formatting, strict all-target Clippy, and the focused layout and stock tests passed. [Archived market replay receipt](../../local/verification/compound-grocer-v164/archive-receipt.json)
