# Public upper floors on shallow District halls in v144

The shallow District hall can add a supported 12 × 8 m plate above its 15 × 10 m grade shell. The front and an outer flank bear on the existing walls. The shorter upper depth and width leave a real lower roof deck. The upper floor contains a 20 m² meeting room, a 16 m² reading room, and their shared aisle. Each room has its own door. [Signed plan](../../crates/worldgen/src/regional/neighborhood_hall/upper.rs) · [Generated blueprint](../../local/verification/neighborhood-upper-v144/blueprints/upper-hall-plan.png)

The fit takes three tread cells from the front of the grade meeting room and relocates one chair. Both original tables keep their positions and working sides. The street entrance, reception, archives, washroom, parking, and parcel boundaries follow the grade plan. The fitter checks route continuity with the staff door closed and verifies every upper fixture's working side. The original grade plan remains the fallback where a stair or supported plate cannot fit. [Paired plan test](..\..\crates\worldgen\tests\buildings\neighborhood_upper.rs)

The Bevy model caps the exposed grade roof and builds the upper walls, sashes, and roof from the actual plate. The cutaway uses the same stair openings and guards as the movement plan. Parquet marks the meeting room, oak marks reading, and the stair and aisle use a lighter finish. The reading shelf carries finite reference books. The resident clock advances the two floors together and keeps the stair landings clear of posts. [Upper model](../../crates/bevy_client/src/assembly_view/neighborhood_hall/upper.rs) · [Stock and movement test](..\..\crates\sandbox_world\tests\stock\neighborhood_upper_stock.rs)

## Recorded fits

The 12-seed survey from 700 through 711 found 18 ordinary two-storey District halls across all four street headings. Two independently exercised sites are the east-facing seed 42 hall at `(-18088, -296639)` and the north-facing seed 20261117 hall at `(102708, 292802)`. The Local hall remains single-storey. [Census](../../local/verification/neighborhood-upper-v144/blueprints/census.csv)

The two Sandbox routes walk through the real grade and upper doors, ascend, take a reference book, restore the exact held-book checkpoint, return it, and descend. The save loader validates the upper door against its generated edge before restoring the player's interior. The focused tests checked the paired work shifts, ownership, and point/chunk tread collision. Strict all-target workspace Clippy passed.

## Native play

The final North and East visits completed 29 and 33 signed states. Each recorded the signed ascent and a real book withdrawal on L1. The North shelf went from seven copies to six, and the East shelf from six to five. A fresh process started from the exact North native held-book checkpoint, returned the book to the original shelf, and took the signed stair down to grade. The corrected stairwell shows the grade meeting room beneath the well. The first capture exposed terrain there because the cutaway lacked the grade floor and room-facing walls. [In-game views](../../local/verification/neighborhood-upper-v144/quick-check/native-upper-halls.png) · [Native receipts](../../local/verification/neighborhood-upper-v144/quick-check/native-upper-halls.json)

The v143 District records visit replayed on the final executable with eleven matching signed states, exact actions and save bytes, and 203,200 identical decoded PCM samples. It matched 112 of 127 raw movie frames. All four final native captures used RTX 4090 DX12, with a peak of 39.62 °C and no new hardware or display errors.
