# Orchard-to-market receiving in v162

An admitted public market can gain a produce annex at its retained street edge. The van stops in a marked bay. A grade-level unloading opening leads to a receiving stand, a sorting table, and an insulated reserve fixture. The rear opening leads to both signed produce counters. The compact annex fits all three stations in one room. The larger annex gives the reserve its own partition and opening.

## Facility precedents and placement

Chicago Market's schematic places the service loading strip away from the shopper approaches, reserves about 2.23 m of clearance at the loading equipment, and links produce cooling to preparation through its own door. The Iowa Valley trial packshed documents a 20 × 18 ft working footprint and distinct receiving, handling and outbound contacts. A larger Peoria food hub concept provides separate exterior approaches for public market space, produce sales and grocery loading. The generator adapts these circulation relationships to a small town and district program. [Chicago Market schematic, sheets 1–3](https://d3n8a8pro7vhmx.cloudfront.net/chicagocooperative/pages/119/attachments/original/1563814323/190613_-_Chicago_Market_SD_v2.pdf?1563814323=#page=1) · [Iowa Valley packshed, Figure 18](https://foodsafetyclearinghouse.org/sites/default/files/resource/pack_shed_handbook.pdf#page=24) · [Peoria proposal, PDF p. 44](https://extension.illinois.edu/sites/default/files/peoria_food_hub.pdf#page=44)

| Annex | Footprint | Intake capacity | Reserve capacity | Reserve layout |
| --- | ---: | ---: | ---: | --- |
| Compact | 6 × 6 m | 8 | 12 | Cabinet in the working room |
| Extended | 8 × 7 m | 12 | 18 | Separate room behind an insulated partition |

The fitter keeps both v161 sidewalk entries and all stalls. It checks the existing street for a 3 × 7 m stopping bay and an unobstructed through approach for a 1.9 × 4.5 m van. Each orchard must be inside the modeled 36 km catchment. A cart moves behind the stalls along retained pavement and fitted service paths. Where the two rows sit across the original public passage, the far route crosses on a marked shoulder beyond the pavilion. [Generated floor plans](../../local/verification/market-receiving-v162/fitted-market-receiving-plans.png)

The census fitted 272 compact and 65 extended annexes on seeds 42, 731 and 83557. It checked 46,849 projected tiles, 32,689 positions of the swept van envelope, both signed produce backs, and the inherited pavilion geometry. [Geometry census](../../local/verification/market-receiving-v162/geometry/census.log)

## Material and stock custody

Market deliveries draw from the same finite orchard depletion ledger used by harvest and factory orders. A shipment reserves receiving capacity. Its arrival puts the apples on the signed intake fixture, including during the initial unloading pause. A timed sorting batch reserves space before moving apples into the reserve. A cart withdraws a finite lot, follows the signed route, and fills its assigned counter before returning empty. Player inventory transfers obey the signed contacts and reserved capacity. The fitted produce counters start empty. Markets whose annex cannot fit retain their established stock recipes. The regional haul is timed between origin and the local street approach. The van is simulated along the measured final street segment.

The signed deck holds three original equipment models with galvanized rollers, a recessed sorting grate and scale, and ventilated cold shelving. The handcart and stackable crates are separate original models. The moving cargo shows actual apples. The five models rebuilt byte-for-byte, and all equipment preserved the shared 0.70 × 0.33 m stock support at 0.85 m. [Equipment geometry and hashes](../../local/verification/market-receiving-v162/assets/equipment-geometry.jsonl)

The focused stock test checks conserved orchard depletion, signed loading and exit, separate sort and cart reservations, capacity and wrong-side stops, in-transit and arrived stock, and rejection of forged manifests. A cold v162 restore preserves the committed stock. Batched and stepped advancement produce identical saves. The version-pinned v161 market stock regression also passed. Staff handling animations and temperature simulation remain open. [Focused stock tests](../../local/verification/market-receiving-v162/stock-final.log)

Run `sandbox --seed 42 --visit market-receiving`. Stand beside an intake, reserve, or produce counter to take or return available stock.

## Native gameplay and replay

The 44.467-second native reel follows sixteen signed stops across seeds 42 and 83557. In the compact market, a van unloads eight apples. The entire lot reaches the sorting table and then splits into four apples held in reserve and four on the cart. The cart fills the first stall and returns empty. The player takes one apple and three stay on display. The extended visit walks through the insulated partition and exits by the cart opening. Four native stock checkpoints reload byte-for-byte. A fresh seed-42 visit round-trips its arrival. The four recorded visits, archive replay, and fresh visit all ran on the docked RTX 4090 with DirectX 12 and no new hardware or display events. The highest recorded temperature was 39.36 °C. The stationary van chapter is silent. The other chapters retain game audio. [Native gameplay](../../local/verification/market-receiving-v162/gameplay-final/illinois-orchard-to-market-gameplay.mp4) · [Custody and capture receipts](../../local/verification/market-receiving-v162/video-final-receipt.json) · [Fresh visit](../../local/verification/market-receiving-v162/fresh-visit-42-confirmed/receipt.json)

The archived seed-42 v161 market replay matched all 52 signed positions, twelve events, five JSON saves, and 372,800 decoded PCM samples. It matched 202 of 233 raw frame hashes and all six held images. The v162 build passed workspace formatting and strict Clippy. [Archive comparison](../../local/verification/market-receiving-v162/archive-final-receipt.json) · [Executable digest](../../local/verification/market-receiving-v162/final-sha256.txt) · [Clippy](../../local/verification/market-receiving-v162/clippy-final-render.log)
