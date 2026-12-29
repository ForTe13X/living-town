# Playing and extending a generated town

A regional address starts at a front door. Walk through it and the room
layout determines which actions you can take. The same layout supplies the
places a resident can stand, the capacity of a workshop, and the models
and contact surfaces the renderer installs.

## Try a working hour

Use the repository root as the working directory. A new modern region
uses the town generator. You can pin the version for a repeatable trip.
The default `--region` start in the modern generator aims for 96
simulated people including the player. The last household can take the
count over the target. `--residents N` sets a target, and `--residents 0`
skips new households. A normal resume uses the saved occupants. Setting
a higher target on resume adds households. Lowering it evicts nobody.
The crowd setting controls the visual population separately.

```powershell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --world-version 400 --venues-v2 --megaprojects --seed 42 --kit survey --hour 10 --visit town-bakery --camera-mode archviz
```

Stand at the controls and press **E**. The offer quotes pay for one
in-game hour. Check the scales, packing tables and pallet racks before
and after the shift. Walking away cancels the job. Use **F5** and **F9**
to save and resume during a shift.

Each visit searches the generated region. A trailing number selects a
storey above the street. The visit must find a real building with the
requested capabilities, reach its door and climb its stairs where needed.
A seed can lack a requested combination.

| Visit | What to try |
| --- | --- |
| `town-breakfast`, `town-breakfast-1` | Play as a resident. Collect an ingredient at the fridge, prepare it at the stove, then eat at a dining place. Use **E** at each step. |
| `town-household`, `town-laundry` | Join an occupied home or take a garment to the resident’s own basin. |
| `town-bed`, `town-bed-1` | Find the bed in a resident’s home, rest with **E** or **J**, and press **J** to get up early. |
| `town-shift` | Observe a resident beginning a scheduled hour in a working factory. Start at 07:00 to catch a morning shift. |
| `town-clinic-basin`, `town-apartment-shower-1` | Use a tap or a shower on a specific storey and watch the water follow the fitting. |
| `town-grocery` | Use **/** to cycle the products on a display and **E** to buy the indicated item. |
| `town-hotel` | Check in at reception. Follow the room number to its storey, use **J** at the assigned bed, then return the key downstairs. |
| `town-cinema` | Sit at a screening. Change seats and check the second charge. A ticket lasts until local midnight. Chairs without a view are free. |
| `town-clinic-1` | Find a working treatment point on the upper floor. |
| `town-machine-1` | Run an upstairs lathe. Steel and space for bearing sleeves must both be available. |
| `town-textile` | Check the output of one loom across the cloth, spool, coat and linen bins. |
| `town-setback`, `town-courtyard`, `town-rowhouse` | Compare a receding upper storey, an open court and an individually addressed rowhouse. |

To find a particular fitting, choose `town-ROLE-FITTING` and optionally
append the storey. Supported fitting names are `bed`, `toilet`, `shower`,
`basin`, `fridge`, `stove`, `table`, `post`, `shelf`, `lounge`, `arcade`,
`bookcase` and `seat`. Most visits only start a visitor. Household, breakfast
and shift visits also settle a district, then select a resident or
workplace that already exists there.

Use **PgUp** or **PgDn** on a landing. The cutaway follows the current
storey. To compare a visit across seeds, keep the same version, feature
switches, clock and weather.

### Visit a household on a grid floor

Use a fresh save. Most visits select a resident whose own dwelling
offers the requested service. For a public basin the resident starts at
home and walks to another building. Grid visits default to version 300.
Use `--classic-atlas` to try the older atlas.

```powershell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 573114 --kit survey --hour 7 --visit grid-breakfast-0 --camera-mode archviz
```

Use **/** to cycle the controls within reach, then **E** to accept
the selected action. In a very small kitchen the same cabinet can
hold the cold drawer, cooktop and serving surface.

| Visit | How to use the room |
| --- | --- |
| `grid-breakfast` | Take one portion from the pantry, prepare it and eat it. A chair can face a different direction from the way you approached it. |
| `grid-tray` | Cook in a resident’s kitchen and carry the serving to a living room seat. A lap tray appears while the resident eats. |
| `grid-bed`, `grid-bed-1` | Reach the clear side of the bed. Use **E** or **J** to rest and **J** to leave early. Use **PgUp** and **PgDn** at the landings. |
| `grid-wardrobe` | Try `--classic-atlas --seed 99173 --residents 560`. At the shelf, open the bag with **I**. Cycle fixtures with **Tab**, take an item with **T** and put it back with **R**. Close the bag, then use the bed. |
| `grid-toilet` | Use the toilet, then move to the basin to wash. |
| `grid-suite` | Use both controls from one standing place at a compact fixture. |
| `grid-basin` | Use the tap at the fitted vanity. |
| `grid-public-basin` | Try `--seed 42 --residents 600 --hour 12 --weather clear`. Find a public washroom at a nearby business or public building. Wait for a clear place beside the basin, wash and walk home. |
| `grid-rinse` | Use the basin, then switch to the overhead spray while standing on its flush drain. |
| `grid-laundry`, `grid-laundry-0` | Find a washable garment and wash it under the tap. Watch the fabric, hands and water as the action finishes. |
| `grid-household` | Join a household with other residents and observe how they share the equipment. |
| `grid-bath`, `grid-shower` | Approach the opening and begin washing. Watch the feet clear the rim on the way in and out. |

A suffix such as `-0` or `-3` restricts the search to that floor.
Add `--walkthrough 28` to let the resident demonstrate the controls
and return to the start. Allow `--walkthrough 51` for the longer
public visit. The visit uses the same doors, supplies, actions and
time costs as manual play.

## Which system owns a decision?

| Decision | Source | Consumers |
| --- | --- | --- |
| Street geometry and clearance | The region's street plan, ground patches, rail and bridge decks | Driving, walking, planting, parking, crowd placement and rendering |
| Which building occupies a site | Active parcel and entrance after reservations and any pinned legacy building | Doors, housing, employment and streaming |
| Legal movement | Storey plate, cutouts, walls, doors, landing, fixtures, locks and occupancy | Player steps, resident journeys and routing |
| Which service is available | A fixture's department, tenant, reachable side, utility needs and claim | Prompts, resident choices and settlement |
| Where inventory is kept | Site stock and its spoilage history | Deliveries, production, purchases and the visible contents of displays |
| Where a person or a moving part makes contact | Installed model transform and the model's local points | Bed and seat placement, projection, hands and spindles |

### Getting from the county road to a front door

Stitched county routes enter the town through a surveyed street. A
junction can transfer traffic between intersecting county alignments.
A trip retains its rolling path and solves the final approach with a
vehicle heading. Parking checks the footprint, the side door and the
passage a pedestrian will have after the car stops. A car's identity
and an emptied bay both survive a reload.

The pedestrian leg can continue through the threshold and onto a signed
storey. A resident requests the next step, waits for clearance and
advances the route cursor only once the movement actually happens.
Latches, parked vehicles and protected rooms change which edges can be
used. When a decision covers multiple minutes, each walk or flight still
needs clearance for each intervening step. Arrival, a denied landing or
a return to the street ends that stretch of travel.
A reserved hotel room blocks entry for other guests while still
letting an occupant leave.

### Fitting a building

The building structure divides the parcel into storey bands. Each floor
has a walkable plate, which may wrap a court or shrink at a setback.
A stair must connect the actual plates on both sides. Room plans reserve
space for partitions and openings before fitting banks of furniture.
A fixture has a footprint and an approach. Keep the route from the
landing to each usable approach open when introducing a new type.

A room can have multiple functions. In a cinema, the planner tests
the space between seats and a proposed picture against walls and tall
equipment. It can install an additional screen or leave a seat in the
foyer. In a workshop it reserves operator clearance, then uses walking
costs to the stores and exit to place receiving and dispatch.

### Using a fitting

The floor planner checks the approach from the reachable cell to the
working side. A raised tray needs a clear step across the rim. A rail
over a basin uses the existing approach as a drained floor and needs a
clear dry step beside it. Fitting the next piece must leave at least
one valid way to use each earlier piece.

Check the entire width of a wall fitting against the actual storey.
A basin below a window still offers water. Fit its mirror and task
light only against a solid face. The renderer and local lighting
use the same mounting decision.

The game offers a service from the actor's current storey. Accepting
it checks the offer again, including the actor's reach, utilities and
supplies. Walking to a public washroom announces intent. Only someone
who has arrived can claim it. Several people can use a service up to
its declared capacity. A toilet visit uses paper. Washing at a basin
requires a separate trip and uses soap.

A dwelling can include another storey reached by a private stair.
A shared landing gives no rights to an adjacent home. A resident
can use a basin in their own dwelling to wash clothes by hand. Soil
builds up with activity. Washing removes soil while wear persists.
An interruption to the local water supply releases the control.

A resident owns access to a pantry through their dwelling. The fridge
can release a portion from that pantry. The stove needs an ingredient
the worker carries and power for the full task. Cooking pasta also
needs water. Completion exchanges the ingredient for a prepared serving.
A dining place takes a ready portion and relieves hunger on completion.
Interrupting any of the three steps leaves the food at its source.

A dining place can use a shared table, a compact table with a stool
or a removable tray. A tray requires a real seat in the living room,
space in front of it and a kitchen in the same home. When both options
are free on the same floor, a resident prefers a fixed place. The tray,
plate and food leave with the action. The lounge seat stays in the room.

A foldout needs a private, clear space for its foot and a route past
the open bed. If an existing cot has no safe side, the same dwelling
can use a spare furniture bay. A shelf can stay above the head of
the bed. Its front may face another aisle or share the bed's approach.
While the bed is occupied the shelf cannot be used. Getting up
restores access to the same contents.

The household itinerary and the bed prompt prefer the resident's
assigned bed. A free spare comes before another household member's
place. The benefit accrues with elapsed rest. Switching characters
keeps a sleeping resident in place, including after a reload.

The game exposes current use through `Sandbox::agent_fixture_use` and
`Sandbox::fixture_users`. Both identify the building, cell, level, user,
activity and remaining time. The view uses those records to position a
person and drive water, cookware or equipment. It can unload the whole
room while the simulation continues.

### Extending a service across layouts

In a grid plan, [survey the floor](../crates/worldgen/src/furnishing/service.rs)
once to find useful furniture. A `WorkingSide` names the equipment's
storey position, a reachable approach and the direction of the installation.
A second point can identify a support such as a shared table or the far
end of a tub. In a rotated town the floor evaluates the approach against
the actual boundaries of the plate and the other fitted objects.

* Mount a capability on real furniture. Derive the control and all of
  its support points from that installation. An empty room label alone
  cannot provide a meal or a wash. Resolve a specific control with
  `FloorFixtures::installation_for`. A basin and a spray can occupy the
  same address and have different outlets and support geometry.
  A bed and an elevated shelf can have different fronts at one address.
  Use `BedInstallation::side` to sleep and `BedInstallation::overhead`
  to find the storage. Both provide the actual standing position.
* Make a standing place reachable from the correct entrance, on the
  same floor and within the correct dwelling. Check door swings, stair
  guards and whether the person can leave.
* Give each control its own action. Controls sharing a standing place
  compete for it even if they do different jobs. Two usable vanities
  with independent access can run at the same time. The arrival list
  comes from live journeys and can be rebuilt after loading a save.
* Bind the installed model and its moving parts to that same address.
  Test all rotations, both hands where relevant, back-to-back uses and
  interruption. Check the player's actual camera with the room occupied.

### Settling an hour of work

1. A worker reaches an advertised post. The offer checks occupancy, the
   employer, the utility supply and whether the wage can be funded.
2. A production offer counts existing claims, paid hours awaiting processing
   and unfinished work at that address. It checks every input and the free
   space for every output, including co-products.
3. Starting work reserves the wage and claims the post. The worker,
   quoted rate and remaining time persist across controller changes and saves.
4. Losing the post or a required service interrupts work and releases the
   reserved money. A completed hour pays the original worker once.
5. The production step consumes the inputs for whole lots, publishes
   all outputs and carries forward fractional progress. A shipment can
   unload only what the receiver can accept. The bill follows the quantity
   that actually changed hands.

The visible packages are a projection of the inventory. Selling out one
material leaves its own positions empty. Changing the camera, hiding a
storey or reloading a display cannot create stock.

## Extension points

Start with the [floor planner](../crates/worldgen/src/regional/town_interior.rs),
the [town business rules](../crates/sandbox_world/src/town_business.rs)
and the [installed interior](../crates/bevy_client/src/assembly_view/non_grid/interior.rs).
Add a rule at the layer that owns its inputs. Keep a visit's seed, position
and camera out of that rule.

The [Houdini workshop](../tools/houdini/README.md) describes the editable
models, validation and export. Runtime builds use the packed asset.
A new model must fit the same semantic footprint in compact, rotated
and ordinary installations. Test the resulting reach in the fitted room
as well as in the authoring scene.
