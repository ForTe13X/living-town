# Visible grocery handling

The compound grocer uses the orchard ledger, receiving bench, reserve rack and sales display fitted in v164. Each local transfer now acquires a stable clerk identity and follows the signed floor route with a reusable produce lug. At the next fixture the same lot enters usable stock.

## Lift, carry, and set-down

An eligible lot stays on its fixture while the player occupies its pickup contact. The clerk withdraws the lot once, reserves space at the destination and lifts it during a two-tick pickup. Movement follows one signed cardinal edge per tick. The clerk holds their occupied cell and waits if the intended edge is blocked. They release that pause once the edge clears. On the sales route they open the actual stockroom door from its working side. A two-tick handoff credits the destination once.

The original vented lug measures 0.444 × 0.268 × 0.174 m. Its floor and side grips support the actual apples and the clerk's palms. The model uses textured molded polymer, recessed side grips, and a small return label. The source packaging examples support reusable produce containers and product labels. [Illinois Extension packaging examples](https://extension.illinois.edu/food-systems-hub/wholesale-packaging-101) · [Lug builder](../../tools/art_pipeline/build_grocer165_produce_lug.py)

The pickup and handoff use the measured receiving, reserve and sales deck heights of 0.850, 0.794 and 0.960 m. The clerk lifts the lug above the retaining edges before drawing it horizontally. CPU geometry checks cover grip, floor contact, and containment through a one-metre aisle. Both palms track the grips within 0.15 mm when held and planted soles remain within 1 mm of grade. The 506-triangle lug rebuilt byte-for-byte.

## Readable grade cutaway

The section finds the first upper floor that actually overlaps walkable grocery cells and identifies its separate lobby owner. At grade inside the shop it hides that owner's raised section. Leaving the shop restores the section. The sampled compact and extended shop plates had 57 and 73 walkable cells under each overlapping upper floor. A three-seed survey matched the v164 grade and upper plans for all 215 fitted shops and confirmed that each has an overlapping upper owner. From the receiving side, the signed retail room stays visible and its normal lamps retain 65% output across the closed stockroom door. Private service rooms still follow the normal door visibility. [Plate census](../../local/verification/grocery-handling-v165/archived-plate-census.csv)

Focused tests covered both mirror directions, entry and exit, version gating, a source blocked before pickup, a mid-trip pause, and resumed custody through the working door. Batched and stepped advances agreed and the paused lot round-tripped through a warm and cold save. The v164 timer and v163 fixture regressions also passed.

## Native play and archive replay

The matched seed-42 receiving comparison uses the same tick, grade cell, camera and zoom at eight apples on the bench. The v165 cutaway exposes the reserve rack and lit sales room from the rear. The 15.800-second native reel shows the compact clerk waiting with eight apples until the aisle clears. In the extended shop on seed 731 the clerk sets six apples down at the island, and the player takes one. Five observed stock checkpoints round-tripped byte-for-byte. The worker is shown during active handling trips. Regional truck unloading and an idle clerk shift remain open. [Matched receiving comparison](../../local/verification/grocery-handling-v165/receiving-before-after.png) · [Native gameplay](../../local/verification/grocery-handling-v165/gameplay-final/grocery-handling-gameplay.mp4) · [Gameplay receipts](../../local/verification/grocery-handling-v165/video-final-receipt.json)

The archived v164 replay matched 16 signed positions, 13 events, seven saves and 275,200 decoded PCM samples. It matched 113 of 172 raw frame hashes and three of four held stills. The remaining still differs at one pixel. All four runs used the docked RTX 4090 with DirectX 12, with no new display or hardware events and a measured peak of 39.39 °C. Workspace formatting and strict all-target Clippy passed. [Archived replay receipt](../../local/verification/grocery-handling-v165/archive-receipt.json)
