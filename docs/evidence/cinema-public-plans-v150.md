# Fitted public cinema routes in v150

The cinema uses its own grade floor to fit a route from the street door to each auditorium. Twins share an entrance and split toward two numbered screens. The same scheme fits one-screen neighborhood and compact cinemas. Every auditorium links its own door to a standing aisle and to the reachable side of the actual seat rows. The plan reserves the stairs and private room approaches and fits a concession contact beside the existing public ticket and popcorn table. At the neighborhood cinema the washroom shares the approach to the auditorium. Its common standing square stays neutral and the auditorium finish starts one square inside the doorway. [Public route fitter](../../crates/worldgen/src/regional/venue/public_plan.rs) · [Existing seat access](../../crates/worldgen/src/regional/venue/twin.rs)

The foyer has original 150 mm block parquet, with alternating grain, joints and directional winterwood pores. Fitted aisles use a separate loop-pile cloth with small flush markers at the row approaches. The number boards mount beside their signed auditorium doors only when the foyer faces an opaque wall bay. The program prints draw stills from the game's two original reels. The board does not cover the door, porthole or stock support. [Floor and board projection](../../crates/bevy_client/src/assembly_view/public_venue/foyer.rs) · [Original textures and program assets](../../tools/art_pipeline/build_cinema150_foyer.py)

Each texture uses a 512-square color, tangent normal and packed occlusion, roughness and metallic set with ten mip levels. The framed prints are 750 mm wide and 920 mm tall. Two shallow mounts carry each frame down to the retained wall base when the camera cuts through the partition. Each finished assembly reimported in Blender with 62 triangles, an embedded 320 × 416 print and 53.5 mm total depth. Two independent builds produced the same bytes for every asset. [Asset hashes](../../local/verification/cinema-foyers-v150/mounts/final-asset-hashes.json) · [Board reimport](../../local/verification/cinema-foyers-v150/mounts/final-board-audit.json)

## Generated plans

| Cinema and seed | Foyer cells | Screen routes | Seat rows per screen | Standing row contacts per screen |
| --- | ---: | ---: | ---: | ---: |
| Twin, 97 | 93 | 2 | 10 | 40 |
| Neighborhood, 42 | 16 | 1 | 4 | 16 |
| Compact, 42 | 16 | 1 | 3 | 12 |

The five-seed paired regression exercises 11 cinemas and 14 screen routes with all four entrance orientations. Current and archived building plans and site access match. Public routes pass through admitted door cells, avoid marked private approaches and stairs, and reach the actual seat rows from clear standing points. The three measured plans show those paths beside the original props. [Generated diagrams](../../local/verification/cinema-foyers-v150/plans/signed-cinema-public-plans.png) · [Signed cells and approaches](../../local/verification/cinema-foyers-v150/plans/signed-cinema-public-plans.csv) · [Five-seed regression](..\..\crates\worldgen\tests\buildings\cinema_public_plans.rs)

Workspace formatting, strict all-target Clippy and the five existing bank and cinema runtime tests passed. The cinema tests cover the projectionist, occupied seats and film custody on a cold save. [Clippy](../../local/verification/cinema-foyers-v150/clippy.log) · [Public venue checks](../../local/verification/cinema-foyers-v150/public-venues-tests.log)

## In-game visits

The neighborhood visit took and returned a real popcorn carton, opened the auditorium, checked the running film, and entered two empty chair squares from the signed aisle. The twin visit took a real ticket, opened both auditoriums and crossed three clear chair squares. Both candidates matched their control routes, timed events, stock actions and projection state. All tested saves matched after normalizing the generator field. The neighborhood pair matched 21 signed states and 398,400 decoded PCM samples. The twin pair matched 47 states and 598,400 samples. [Foyer comparisons](../../local/verification/cinema-foyers-v150/native-cinema-foyers-v150.png) · [Aisle comparisons](../../local/verification/cinema-foyers-v150/native-cinema-aisles-v150.png) · [Native receipts](../../local/verification/cinema-foyers-v150/native-cinema-foyers-v150.json)

The neighborhood playthrough shows the final mounting battens continuing to the low wall base. The twin comparison shows the public route splitting around the staff stair and fitting the auditorium aisles. Its fixed camera looks toward the rear of the two board faces. The compact cinema is covered by the signed plan and regression. All measured paired and archive visits used RTX 4090 DX12 and recorded the same boot with no new hardware or display events. [Final neighborhood view](../../local/verification/cinema-foyers-v150/neighborhood-42/v150/warm/frames/stop-foyer-popcorn-taken.png)

The v150 executable replayed the archived v149 neighborhood save with its prior surfaces and board. Saves, signed events and 398,400 decoded PCM samples matched exactly. The replay matched 174 of 249 fixed frame hashes. Three held views were pixel-identical and six differed by one or two pixels. [Archived visit](../../local/verification/cinema-foyers-v150/neighborhood-42/v149/archive-control/visit.mp4)
