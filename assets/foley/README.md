# Character and environment sounds

The live game and the movie mixer use the same mono source banks. The game applies reflections, obstruction, distance and stereo placement to local sounds. Weather and air stay centred.

We generated the original isolated takes with Sound for this project. The sources are conventional 48 kHz stereo PCM16 sound effects. No reference game audio was used. The offline edit uses the heel impact from each performance, a little tread or grass motion, cloth and, on loose ground, a low shoe layer. The two door events leave time for a player to pass through.

| Bank | Contents in file order | Duration per take |
| --- | --- | --- |
| steps.wav | Eight oak floor steps, four each on concrete, bare ground, gravel, steel, carpet and tile, then eight each on grass, timber stairs and woodland litter | 320 ms |
| scuffs.wav | Two pairs of forefoot and heel turns per surface, in floor bank order | 240 ms |
| doors.wav | Lever and spring latch, then door closing | 480 ms |
| care.wav | Sip with saucer, toothbrush, soap pump and scrub, then a full flush | 1000 ms each, 3000 ms for the flush |
| bathroom.wav | Clothing changes, valve and tap cycles, then two dry and two damp footfalls | 560 ms |
| kitchen.wav | Drawer slide, packet, drawer stop, then four takes each of frying, simmering and spoon on dish, followed by the four chair movements | 560 ms |
| handling.wav | Bag, sleeve, page turn, wrapper, lifting goods and stowing them, then separate lift and landing pairs for pencil, spool and book | 560 ms |
| bedding.wav | Sitting, settling onto the pillow, rising, standing, extending and retracting the foot panel, then the padded stop | 560 ms |
| wildlife.wav | Two each of brushing grass, wingbeats, cloven hooves, duck paddling, mallard calls and caws | 680 ms |
| atmosphere.wav | Four overlapping sections each of breeze, dawn, night, open rain, sheltered rain and quiet rooms | 2000 ms |

The floor and stair takes preserve the delay between heel and sole. A quiet layer of oak supplies the weight. Each surface cycles through all its recordings before reuse. Pausing to open a door or putting one foot on a landing preserves the sequence. Rewinding the clock or restoring a save starts it over.

On a planted reversal the first brush follows the ball of the supporting
shoe. The second follows the other heel at the exchange. Each uses a
separate shoe scrape blended with the surface the walker just stood on.
Turning leaves the cadence and next take of the walking steps intact.

Grass combines a soft heel strike with the brush of blades. Woodlands add separate dry leaves under the same shoes. Paths and finished floors take precedence over ground cover.

The first 750 ms of the sip also work for a carton or water. The last 250 ms hold the ceramic contact and can play on their own. A stocked wash uses one dispenser stroke and wet palms under the tap. The lever, surge and trailing drips stay together through the end of a flush.

The morning uses both groups of bird calls. The sheltered rain uses the same drops filtered through a closed window. The mixer overlaps 400 ms edges at equal power, independently of world speed.

The interior changes between quiet room tone and sheltered rain. A roof open to the sky keeps the outside sound. The recorder limits how much it can boost quiet rooms and sounds heard through walls so they stay behind nearby actions.

The pan and tap overlap 160 ms edges. The kitchen follows drawer travel, the type of pan on the hob and the spoon lifting food from a dish. The edit mixes two parts of the skillet take for frying and adds a separate bubble recording for simmering. It evens out the level before each crossfade to keep loud crackles from pulsing at the section rate.

The two pulls by hand keep the wooden stops. The two slides under a seated diner blend a quieter leg scrape with cloth moving on the seat. They follow the fitted chair legs at floor height. A tray on a fixed cushion has no chair sounds.

The shelf lift and bag transfer share the same hand movement. Only the second has the impact of the item landing inside the bag. Keep its onset at sample 8,680 of the 24 kHz source so the sound follows the handoff in play.

A direct shelf transfer plays at the hand's contact point. The pencil rolls, cotton brushes against a wooden spool and pages shift inside a closed cover. Putting each one back uses its own landing. Stock that drops into a shopping bag keeps the bag impact.

The mattress and cloth follow the hip and shoulder loads of the occupied bed. Only a moving trundle plays the rails. The padded stop is a separate sound so the knock follows the last centimetres of the return even at different simulation speeds.

A separate wildlife bank uses six Sound recordings. Both mixers follow the same animal as the renderer. A hare lands in the grass, a swimming duck paddles and a startled grouse beats its wings. Crow and mallard calls come from awake birds during daylight. Loading a save starts a new observation without replaying old movements.

For a new edit, keep unedited takes outside Git. Name them `oak.wav`, `board.wav`, `scuff.wav`, `stair.wav`, `sole.wav`, `turf.wav`, `gravel.wav`, `iron.wav`, `wool.wav`, `tile.wav`, `rush.wav`, `meadow.wav`, `forest.wav`, `fold.wav`, `bare.wav`, `latch.wav`, `shower.wav`, `basin.wav`, `valve.wav`, `lather.wav`, `suds.wav`, `bristles.wav`, `sip.wav`, `porcelain.wav`, `breeze.wav`, `night.wav`, `rain.wav`, `room.wav`, `drawer.wav`, `parcel.wav`, `skillet.wav`, `simmer.wav`, `bubble.wav`, `plate.wav`, `bag.wav`, `page.wav`, `pencil.wav`, `spool.wav`, `volume.wav`, `chair.wav`, `bed.wav`, `frame.wav`, `brush.wav`, `bough.wav`, `hooves.wav`, `paddle.wav`, `mallard.wav` and `crow.wav`. Select new contact points in seconds in [the edit](../../tools/art/bake_foley.py) if using different takes. Rebuild with Python and NumPy.

```
python tools/art/bake_foley.py local/foley/takes assets/foley
```

Shipping files are 24 kHz mono PCM16 with a canonical 44-byte WAV header. The game embeds them and decodes takes on first use. The sources and Python are optional at runtime.
