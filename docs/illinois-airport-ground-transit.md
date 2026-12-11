# Illinois airport ground transit

Airport Link serves the road trip between a municipal gateway and a passenger terminal. The generator fits the shuttle's curb stop, road loop, and public walk against the existing airport and county roads. The [v175 airport study](evidence/airfields-v175.md) covers the terminal and airfield beyond that walk. The [Illinois transit study](illinois-transit-implementation.md) covers bus, metro, and rail transfers.

## Illinois precedents

| Precedent | What to use in the generator |
| --- | --- |
| **Bloomington–Normal, Central Illinois Regional Airport (CIRA).** Connect Transit's Tan route links the terminal to Uptown Station through commercial and neighborhood stops. Uptown Station offers further regional connections. | Give the airport link a public destination in town and a terminal-side stop that leads to the main entrance. Preserve the existing road network between them. Intermediate stops can be fitted when the route and demand warrant them. [CIRA ground transport](https://cira.com/parking-transportation/public-transportation/) · [Connect Transit Tan route map](https://connect-transit.com/file/4139/Tan%2001-26.pdf#page=1) |
| **Peoria International Airport (PIA).** The airport marks a passenger pickup and drop-off curb directly outside the terminal. CityLink pickup uses shelter F-1 in the main parking lot, and an airport-operated shuttle connects parking to the terminal. | Give short-stay cars, public buses, and parking shuttles separate stopping assignments. Where a bus stop sits across the access lane, connect its shelter to the doors through a marked crossing on the public walk. [PIA parking and pickup](https://www.flypia.com/airport/parking/) |
| **Pace Pulse Cermak proposal.** The standard station drawing shows a raised parallel platform, shelter, marked boarding area, and ramps to the sidewalk. The Home Avenue plan fits platforms, vehicle pads, and pedestrian connections into the existing right of way. | Treat the vehicle pad, passenger landing, shelter, and sidewalk as separately fitted shapes. Place the boarding landing from the stopped vehicle's actual door and put seating and fixtures outside it. Refit the station around site constraints. [Standard station, PDF p. 15](https://www.pacebus.com/sites/default/files/2024-09/0011-MIS-CermakPDS_ProjectDefinitionReport_full_noappendices%20%281%29.pdf#page=15) · [Home Avenue plan, PDF p. 10](https://www.pacebus.com/sites/default/files/2024-09/0011-MIS-CermakPDS_ProjectDefinitionReport_AppendicesOnly_0.pdf#page=10) |
| **Chicago O'Hare.** Pace and regional bus services use the Multi-Modal Facility, where the Airport Transit System links the facility and terminal buildings. The CTA Blue Line provides a separate city rail connection. | When the generated airport grows beyond a single curb, group long-distance buses, parking, and rental-car transfers in a signed public hub. Add an internal terminal transfer where the public walk is too long. [Chicago Department of Aviation ground transit](https://www.flychicago.com/ohare/tofrom/publictransit/Pages/default.aspx) · [Regional buses and shuttles](https://www.flychicago.com/ohare/ToFrom/shuttles/Pages/default.aspx) · [CTA airport connections](https://www.transitchicago.com/airports/) |

## Gateway blueprint

The diagram is a schematic for an original small airport. The gateway waiting shelter and the arrival and departure mouths belong to the fitted v176 link. Car bays, a dedicated service spur, and a bypass are fitting options for larger sites.

```text
Town sidewalk ── sheltered wait ── gateway landing
                                         │ right-side door
County road ═══ gateway turnout ═══ county road ═════ airport arrival mouth
                                                              │
Terminal vestibule ── public sidewalk ─── airport landing     │
        │                                     │ right door    │
        ├──── marked crossing ─── parking     ▼               ▼
        └──── short-stay car bays      airport shuttle loop ──┘
                                                │
County road ◀══════════════════ airport departure mouth

Larger site   perimeter service spur ── staff/service yard ── back-of-house
```

1. Fit the vehicle path first. Join the loop to a retained county road at each mouth. Sweep the whole vehicle around curves and through the stopped pose. The v176 fitter uses a **6.10 × 2.18 m** swept body and centerline radii of **5.5 m** at the terminal and **5–7 m** at the gateway. Where frontage is already occupied, it tries a shorter turnout and can set it farther back on the same county approach. Preserve the public walk and protected clearances when a curve or orientation changes. A larger vehicle needs its own envelope and swept-path check. [Fitter](../crates/worldgen/src/regional/airport_link/ends.rs)
2. Place the landing from the door point. The boarding reference in §810.2 uses a firm, stable area at least **2.44 m perpendicular** to the curb by **1.525 m parallel**, with cross slope at most **1:48**. The longitudinal slope follows the roadway as far as practicable. Connect the landing to the sidewalk and keep it free of the shelter, queue, signs, and racks. For a future fitted plaza, budget **2.60 × 1.80 m** clear at the door and a **1.80 m** public walk. These are layout targets. [U.S. Access Board, §§810.2–810.3](https://www.access-board.gov/files/ada/ADA-Standards.pdf#page=216)
3. Put the shelter alongside the landing with its front toward the shuttle. Reserve a clear **0.76 × 1.22 m** waiting rectangle under its canopy and carry the public route from that rectangle to the landing. In this kit the gap between the bench and the baggage shelf provides a candidate location. Check the rectangle and approach against the installed shelter, site slopes, and other fixtures. The shuttle model currently has a step at **0.35 m** above the road. Level boarding or a vehicle ramp or lift and suitable interior space are a separate vehicle design task. [U.S. Access Board, §§305 and 810.3](https://www.access-board.gov/files/ada/ADA-Standards.pdf)
4. Keep public traffic and deliveries on distinct routes as sites grow. Put short-stay cars downstream or on a separate bay and give the shuttle a bypass if it must wait without holding the through lane. Route staff and deliveries to the perimeter and back-of-house. Bring any pedestrian crossing to a visible straight part of the lane, away from turn arcs and vehicle queues. Keep the terminal access path open from baggage claim and check-in in both directions.

## Original asset measurements

Dimensions are metres. The vehicle uses one centerline origin at road grade with the nose toward **−Z**. The shelter's open side faces **−Z** and the rear columns leave the public opening free of supports.

| Asset | Measured envelope or mounting contract | Triangles |
| --- | --- | ---: |
| `airport176-shuttle.glb` | 6.100 long × 2.177 wide × 2.312 high before the roof, wheels at Y=0. Driver and seven passenger seats, baggage bay, and a right-side opening approximately 0.940 wide × 1.880 high. The sill is at Y=0.350. | 8,548 |
| `airport176-shuttle-roof.glb` | Uses the same origin as the body. The combined vehicle is 2.657 high. Removing the roof exposes the cabin. | 592 |
| `airport176-shuttle-door.glb` | Mount at X=1.066 and Z=−1.400; slide to Z=−0.400 along the body to open. Road-grade Y datum. | 120 |
| `airport176-shelter.glb` | 6.000 parallel to the lane × 1.991 deep × 2.630 high. Open frontage, rear glass windbreak, bench, and baggage shelf. | 1,526 |

The [asset builder](../tools/art_pipeline/build_airport176.py) audited the GLB triangles for wheel and support contact at grade, the boarding aperture, a clear cabin aisle, and the shelter's open approach. Khronos glTF Validator returned zero errors and warnings on all four files. A second build produced identical SHA-256 digests. CPU previews showed the closed and open door positions, the cabin cutaway, and the shelter. Those checks cover the shipped meshes. Site clearance, vehicle and pedestrian motion, and saved passenger progress require the native gameplay run.

## Surveyed onward routes

Two airports have a gateway and a town bus in the same municipality with a continuous retained road between them. The survey starts at the gateway's signed public street contact and ends at the local bus vehicle berth. It traces the county grid, signed joins, stitched road links and district approaches. Every metre of the path was checked against the generated road surface.

| Ordinary seed | Municipality | Road distance from gateway street to bus berth |
| --- | ---: | ---: |
| 42 | 441 | 19.931 km |
| 731 | 801 | 18.094 km |

These traces identify candidates for a regional coach. The next fitting checks are the vehicle’s swept body through the town turns, its berth and turnaround, and the pedestrian link to the existing stop. Uptown Station in Normal provides a regional example of a shared bus destination with a distinct airport feeder route. [Town of Normal terminal](https://www.normalil.gov/1102/Uptown-Station) · [Connect Transit Tan route](https://connect-transit.com/routes/timetables/route/tan-route)
