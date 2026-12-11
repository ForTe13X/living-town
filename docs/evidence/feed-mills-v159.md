# Road-served Illinois feed mills, v159

The regional generator can connect a retained grain elevator to a compact or county feed mill by an existing county road. Trucks enter the receiving side, follow a five-metre loop, and leave by a separate mouth. The staff walk reaches its own door. Inside, a grade-level operating aisle joins the corn and soy stations, central machines and finished packout. Three-metre portals connect the rooms.

## Facility precedents

Kuntz’s proposed Illinois plant used low wings around a central process core. Its plan and section identify separate receiving and load-out positions, ingredient bins, elevated material transfer, and loading from above the trucks. The University of Illinois Feed Technology Center gives an operating example of grinding, mixing, pelleting and bagging, with metal siding, a tall handling structure, and low service buildings. Mississippi State’s preliminary south elevation provides a second dimensioned example of a tall process center between low wings, with steel siding above a masonry base and louvers on the process volume. [McLean County plan and section, pp. 9–11](https://mcleancountyil.gov/Archive/ViewFile/Item/5949#page=9) · [Illinois Feed Technology Center](https://ansc.illinois.edu/about/facilities/feed-technology-center) · [Mississippi State elevation and equipment list](https://www.poultry.msstate.edu/mill/schematics-and-equipment.php)

| Generated family | Enclosed plan | Receiving / process / dispatch eaves | Corn buffer | Soybean meal buffer | Packout |
| --- | --- | --- | ---: | ---: | ---: |
| Compact | 15 × 40 m | 5 / 14 / 5 m | 20 | 14 | 12 |
| County | 19 × 51 m | 6 / 19 / 6 m | 40 | 28 | 24 |

The plan reserves the entrance, road contacts, turns, room partitions and working sides before equipment is mounted. The cutaway follows the same walls and openings. Nine original GLBs cover the process equipment, both receiving stations, packout, bins, roof exhaust, and the two repeating cladding finishes. The three stocked stations share a 0.620 × 0.300 m support at 0.360 m. Service lights and electrical cabinets mount on signed opaque wall tiles. Painted outlines follow the occupied machines and the signed operating aisle.

## Material custody

Corn freight takes units from the source elevator’s actual load-out. A separate rated external terminal supplies a finite soybean meal reserve. Every delivery reserves its destination buffer. The truck persists through the receiving stop and clears the signed exit before another can dispatch. The corn leg uses the measured length of the retained county route. The rendered vehicle follows the mill’s on-site lane.

A prepared batch holds two corn units and one soybean meal unit for eight world ticks and reserves space for three units of feed. Stock counts use normalized game units. Grinding, mixing and pressing are shown in sequence from the saved batch clock. Finished stock appears at packout and uses the existing take and return inputs. Missing inputs and full packout can stop the line. The current chain ends at the packout. A local oilseed supplier and livestock receiver remain to be fitted.

The focused worldgen and stock tests cover the fitted roads and partitions, ordinary doors, equipment collision, input starvation, finite transfers, output reservation, exact restoration of a prepared batch, empty return, and batched versus stepped timing. The v158-only grain test also passed. The five-seed survey fitted 40 sites, evenly split between the two scales, and covered all four orientations. It measured 3,012 retained county-road cells, 36,864 road clearance samples, 31,380 streamed floor cells and reachable sides for 500 equipment slots. A separate sweep of the authored 2.335 × 5.798 m truck cleared the staff route and obstacles at all 12,584 sampled poses. [Site survey](../../local/verification/feed-mills-v159/geometry-census.log) · [Vehicle clearance](../../local/verification/feed-mills-v159/truck-envelope.log)

Run `sandbox --seed 42 --visit feed-mill` to start at a fitted mill. At the signed packout stand, `T` takes and `R` returns feed.

## Native gameplay and archive replay

The 42-second recording joins four continuous clips with captured audio. The county yard shows the incoming truck and separately marked ingredient bays. The compact footage takes the staff route into receiving and follows the working aisle past the machines. Across the processing stops, the same save advances from a prepared batch and zero finished units to three finished units and the next prepared batch. The county packout clip records an actual take from 24 to 23 units and one unit in the player inventory. [Gameplay recording](../../local/verification/feed-mills-v159/gameplay/illinois-feed-mills-gameplay.mp4) · [Generated plans and eaves](../../local/verification/feed-mills-v159/fitted-feed-mill-plans.png) · [Material custody by stop](../../local/verification/feed-mills-v159/custody-receipt.json)

The fresh visit, four clips and archived elevator replay ran on the final RTX 4090 DX12 build. They kept the same system boot and produced no new hardware or display errors. The recorded GPU peak was 39.28 °C. The v158 replay matched all 85 signed positions, eight events, the input and terminal save bytes, and 657,600 decoded audio samples. It matched 344 of 411 raw frames. Each signed still differed at most by one pixel. Workspace Clippy passed on all targets with warnings denied. [Fresh visit receipt](../../local/verification/feed-mills-v159/fresh-visit-42/receipt.json) · [Archive comparison](../../local/verification/feed-mills-v159/archive-receipt.json)
