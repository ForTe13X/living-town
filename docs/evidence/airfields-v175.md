# Road-fed airfields in v175

## Illinois references

Bloomington–Normal’s operator maps ticket counters and baggage claim on the public ground floor. Peoria places ticketing at the main entry and gives arrivals a distinct route back to the carousels. The Peoria design portfolio shows a glazed terminal front, a projecting canopy, masonry and a raised roof. The Marion terminal adds a regional precedent for covered pickup, a compact holdroom and ground-level rental access. The v175 buildings use those relationships in original single-floor municipal and regional plans. [Bloomington–Normal terminal map](https://cira.com/terminal-map/) · [Peoria baggage and terminal access](https://www.flypia.com/services/baggage/) · [Peoria architect’s drawings and photographs](https://www.rsandh.com/wp-content/uploads/2021/04/RSandH_Design_Vol1.pdf#page=92) · [Marion passenger terminal architect](https://baysingerarchitects.com/portfolio/veterans-airport-of-southern-illinois/)

## Site and building fit

The fitter scans ordinary county road frontages outside regional settlement envelopes. An admitted site retains the existing road shoulder and joins two private drive mouths and a separate pedestrian strip to a covered public curb. It reserves the terminal, a marked apron and a taxi spur beside the runway. The larger program adds wider screened passenger space and a second apron stand. Each candidate checks the full airfield reserve for dry open ground and checks elevation across the runway before committing its pavement and terminal.

| Program | Terminal footprint | Runway | Apron |
| --- | ---: | ---: | ---: |
| Municipal | 37 × 25 m | 1,080 × 24 m | 61 × 38 m |
| Regional | 53 × 31 m | 1,500 × 30 m | 77 × 38 m |

The two programs use a clear lobby spine, a west check-in bank, a departure lounge, and a separate arrival passage with a short walk to the claim carousel and pickup door. Model bounds determine the occupied fixture cells. Terrazzo, dark seating textiles, wood partitions, glazed façades, and enamel signs follow the signed room and facade geometry. [Airfield fitter](../../crates/worldgen/src/regional/airport/site.rs) · [Terminal program](../../crates/worldgen/src/regional/airport/interior.rs) · [Original assets and fixtures](../../tools/art_pipeline/build_airport175.py)

![Measured regional departure and municipal arrival plans on seed 42](../media/v175-airport-terminal-plans-42.png)

[Seed 42 airfield plan](../media/v175-airport-site-plan-42.png) · [Seed 731 terminal plans](../media/v175-airport-terminal-plans-731.png) · [Seed 731 airfield plan](../media/v175-airport-site-plan-731.png)

## Passenger and bag custody

The sandbox’s `--visit airport` option starts at a covered curb on the normal regional map. At the signed counter, **E** checks in the player and hands over one tagged bag. Follow the departures route to the signed gate and press **E** to board. The world advances the compressed flight on its normal clock. At the end of the timed leg, **E** releases the player into the destination’s arrival passage when the landing is clear. The same bag appears on that terminal’s carousel and can be collected once. The apron shows original parked aircraft at the fitted stand coordinates. [Passenger and bag state](../../crates/sandbox_world/src/airport.rs) · [In-game route observer](../../crates/bevy_client/src/site_observation/route/airport.rs)

## Native gameplay and checks

| Regional check-in | Municipal baggage claim | Fitted apron |
| --- | --- | --- |
| ![Signed check-in counter beside a floor-mounted sign](../media/v175-airport-check-in.png) | ![The checked bag on the carousel as the player enters the arrivals corridor](../media/v175-airport-baggage.png) | ![Parked commuter aircraft at a measured stand beside the taxiway and runway](../media/v175-airport-apron.png) |

Seed 42 connects the regional terminal at (−110546, −20245) to the municipal terminal at (48715, −54133). Seed 731 connects the municipal terminals at (56868, −47251) and (−119443, 191562). Both routes use the existing pedestrian approaches, the actual gate contact, and a distinct arrivals passage to the claim belt and pickup curb. The sampled flights use the 48-tick, 31.2-second transfer. The aircraft models remain parked during the timed leg.

Seed 42 repeated all five flight checkpoint saves byte for byte. A fresh process loaded the exact in-flight checkpoint with 45 ticks remaining and reproduced the original arrival and claim saves. The combined recording runs 147.2 seconds and preserves 2,208 native H.264 frame packets. The lossless master preserves all 3,532,800 native PCM samples. Three final gameplay recordings and a separate apron inspection used the docked RTX 4090 with DX12. All four finished with no new hardware or display events reported by the capture guard. The build used for the apron inspection includes the font-safe runway dimension separator added after the gameplay takes.

The geometry checks found four distinct airports on each seed, with two terminals of each tier. Runtime tests covered occupied arrivals, invalid persisted passenger state, and one-time baggage recovery. Ten archived v174 rail and station saves restored byte for byte with the v175 runtime.
