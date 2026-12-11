# Measured wall groups above working fittings

An admitted hardware pier or upstairs nightstand can take a wall group on its actual supporting plane. The center bay starts above the measured furniture envelope with at least 15 cm of margin. A neighboring bay fits only when the same surface continues behind it and the opening, stair, fixture, and working-side reservations leave it clear. The fitter uses the existing room and fixture addresses. [Wall-group fitter](../../crates/worldgen/src/furnishing/wall_groups.rs)

The hardware wall carries an enamel tool board with modeled tools and adjacent illustrated cards. The bedside mount groups a framed print, a shallow walnut ledge, books, and a ceramic vase. Both use the signed bay to mount their backing and follow its cutaway direction. The mount check exercised the geometry on both wall planes in all four orientations. [Bevy mount and objects](../../crates/bevy_client/src/assembly_view/dressing/wall_groups.rs)

| Seed and fixture | Working position | Fitted bays | Lower edge above floor |
| --- | --- | ---: | ---: |
| 731 hardware pier | `(54069, -206314)`, grade | 3 | 1.60 m |
| 99173 hardware pier | `(15643, 54708)`, grade | 3 | 1.60 m |
| 42 detached nightstand | `(63137, -212109)`, +1 | 1 | 1.10 m |

The two shop fittings occupy opposite-facing walls. In the detached bedroom the cot shares the original working square with the nightstand. The generated regression compares the archived and current building and compound plans and checks a low display control. It also checks that a window or nearby fixture can remove an end bay, and that a blocked working side rejects the group. [Fit regression](..\..\crates\worldgen\tests\buildings\measured_wall_groups.rs)

## Native interior comparison

| Visit | v108 | v109 |
| --- | --- | --- |
| Seed 731, west-facing hardware pier | ![Stocked hardware pier in front of a plain wall](../media/wall-group-hardware-731-v108.jpg) | ![Enamel tool board and two cards on the measured bays behind the pier](../media/wall-group-hardware-731-v109.jpg) |
| Seed 99173, east-facing hardware pier | ![The opposite-facing hardware counter and display](../media/wall-group-hardware-99173-v108.jpg) | ![Mirrored wall fit behind the existing display](../media/wall-group-hardware-99173-v109.jpg) |
| Seed 42, detached bedroom, storey +1 | ![Nightstand and lamp on the original working side](../media/wall-group-bedroom-42-v108.jpg) | ![Framed print and walnut ledge above the same nightstand](../media/wall-group-bedroom-42-v109.jpg) |

The v108 and v109 pairs followed the same 11 signed positions at each hardware shop and 27 positions through the detached house. Arrival and input events, terminal saves normalized by generator field, and decoded audio matched across all three pairs. The two hardware visits each recorded 228,800 audio samples. The house recorded 435,200.

The shops each transfer one real wrench from the pier to the player's inventory. A separate process loads the seed-731 checkpoint with the wrench held and returns it at the original working side, bringing the stock back to four wrenches and ten total items. The cold transfer events, terminal save and 40,000 decoded audio samples matched the v108 cold control.

All eight runs used the docked RTX 4090 on DirectX 12. They used copied saves, serial rendering, a 150-second watchdog and live WHEA monitoring. All finished on the same Windows boot with no new hardware or display alerts.
