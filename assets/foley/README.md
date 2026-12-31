# Character and environment sounds

The live game and the movie mixer use the same mono source banks. The game applies reflections, obstruction, distance and stereo placement to local sounds. Weather and air stay centred.

We generated the original isolated takes with Sound for this project. The sources are conventional 48 kHz stereo PCM16 sound effects. No reference game audio was used. The offline edit uses the heel impact from each performance, a little tread or grass motion, cloth and, on loose ground, a low shoe layer. The two door events leave time for a player to pass through.

| Bank | Contents in file order | Duration per take |
| --- | --- | --- |
| steps.wav | Four contacts per surface on oak, concrete, bare ground, gravel, steel, carpet, tile and grass | 320 ms |
| doors.wav | Lever and spring latch, then door closing | 480 ms |
| bathroom.wav | Change out and back, then shower and tap with opening, two overlapping flow sections and closing | 560 ms |
| kitchen.wav | Drawer slide, packet, drawer stop, then four takes each of frying, simmering and spoon on dish | 560 ms |
| atmosphere.wav | Four overlapping sections each of breeze, dawn, night, open rain, sheltered rain and quiet rooms | 2000 ms |

Grass adds the brush of blades against clothing. The morning uses both groups of bird calls. The sheltered rain uses the same drops filtered through a closed window. The mixer overlaps 400 ms edges at equal power, independently of world speed.

The interior changes between quiet room tone and sheltered rain. A roof open to the sky keeps the outside sound. The recorder limits how much it can boost quiet rooms and sounds heard through walls so they stay behind nearby actions.

The pan and tap overlap 160 ms edges. The kitchen follows drawer travel, the type of pan on the hob and the spoon lifting food from a dish. The edit mixes two parts of the skillet take for frying and adds a separate bubble recording for simmering. It evens out the level before each crossfade to keep loud crackles from pulsing at the section rate.

For a new edit, keep unedited takes outside Git. Name them `oak.wav`, `sole.wav`, `turf.wav`, `gravel.wav`, `iron.wav`, `wool.wav`, `tile.wav`, `rush.wav`, `fold.wav`, `latch.wav`, `shower.wav`, `basin.wav`, `breeze.wav`, `night.wav`, `rain.wav`, `room.wav`, `drawer.wav`, `parcel.wav`, `skillet.wav`, `simmer.wav`, `bubble.wav` and `plate.wav`. Select new contact points in seconds in [the edit](../../tools/art/bake_foley.py) if using different takes. Rebuild with Python and NumPy.

```
python tools/art/bake_foley.py local/foley/takes assets/foley
```

Shipping files are 24 kHz mono PCM16 with a canonical 44-byte WAV header. The game embeds them and decodes takes on first use. The sources and Python are optional at runtime.
