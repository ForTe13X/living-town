# Fitted domestic baths and bedrooms, v76

The fitter works on each connected room's original floor cells and openings. It keeps the existing doors, stairs, furniture addresses and private boundaries. Bathroom components are selected together. A two-cell tub needs a supporting wall span and a reachable side. A compact shower needs its clear entry and a separate screen edge. If those arrangements fail, the room can still fit the WC and vanity as a complete wash pair. Rooms without a safe group retain their earlier plan.

The bedroom pass starts with the signed existing cot. It preserves usable flanks and fits a nightstand where its approach leaves those positions clear. The mirror and framed landscape take actual supporting edges. Bevy retains the supporting wall bay during its cutaway, and the mounted objects share the wall's directional visibility. Nine original models add ceramic, glass, elm, linen, walnut, artwork, and bedside objects. The three bath variants use distinct tile glazes and cooler light. [Domestic fitting](../../crates/worldgen/src/furnishing/domestic.rs) · [Bevy room projection](../../crates/bevy_client/src/assembly_view/dressing/domestic.rs) · [Blender source study](../blender-pcg-study.md)

## Signed generated witnesses

| Seed and property | Fitted rooms and working-side evidence |
| --- | --- |
| 42 detached RearStair house (63138, −212120) | Wash-only bath at grade. Reach two sides of the +1 tub and the compact bedroom working side (63137, −212109). |
| 20261117 HighStreet lobby (118811, 87787) | Reach three sides of the +1 bed, its nightstand, and the +2 compact bedroom and shower. The shower is at (118820, 87787) with its open side at (118819, 87787). |

All five fitted variants appeared in each of four bounded seed surveys. The two complete Sandbox routes preserved 16 working contacts. All 14 fitted footprint cells sampled on those routes blocked ordinary movement, including the new WC, both tub cells, the upper shower and bedside furniture. The test table also covers four floor rotations, signed levels, a notched bath that requires the wash-only fallback, repeatability and exact archived plan equality. [Fixture census and other generated witnesses](../../local/reports/domestic76/world-room-witnesses.md) · [Route and collision evidence](../../local/reports/domestic76/routes/evidence.md)

## Access, saves and camera

The fitted cots reuse the current resting action and save representation. Rest requires an adjacent signed working side. The single-cell footprint stays solid to ordinary steps, and standing returns to the signed side. The older v75 save continues to use its original cot rules. Q now rotates the view inside a fitted bathroom or bedroom during ordinary play.

Eleven native captures used the NVIDIA GeForce RTX 4090 with Direct3D 12. The v75 and v76 walking pairs recorded the same 21 detached and 27 HighStreet events respectively. Decoded audio is byte-identical in each pair. The final walking saves differ only in generator version. The HighStreet route matches all 62 positions. Three of the 77 detached positions change as the player goes around the new grade toilet. In a separate cold capture, Bevy reopens its own save on the signed +1 cot and the player stands back onto (63137, −212109). [Native comparison and cold receipt](../../local/reports/domestic76/native-verification.json)

The bedrooms retain their one-cell mattresses. The bath fits model usable space and collision. Washing and bathing simulation are outside this implementation. [Bed-rest runtime and regression tests](../../crates/sandbox_world/src/player_bed.rs)
