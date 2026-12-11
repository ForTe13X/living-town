# Indoor light and closed rooms

A player in the generated bank sees the teller floor and its occupants. Opening the vault door admits the drawer room to the cutaway. The same rules apply to occupied floors in houses, shops, hospitals and cinemas. The camera can move behind a cut wall while the building continues to cast its daylight shadow. [Seven paired native Bevy captures](room-lighting.jpg)

## Installed game

The private comparison uses the 1920 × 1010 in-game screenshots from bank run `public44-bank-94448bec` and theatre run `public44-theatre-7d4b9fcc`. Both have an observable floor. A second theatre visit, `public44-theatre-9672ffb0`, produced an almost black frame and reported a light level of zero in the sampled room. The corresponding occupied bank squares reported 0.7490196. These are engine values. The table below measures the decoded PNGs. [Private comparison](../../local/evidence/interior-daylight/source-and-bevy.jpg)

Inspection of the installed JAR showed that the JNI-backed square lighting accessors decode separate bits for past sight, current sight and potential sight. The class exposes both current and target darkening and per-square light results. The bank capture recorded an 800 ms transition setting. This gives separate test cases for a closed room, a light source inside a room and changes as a door moves. The renderer here derives the target from its own floor plans and active doors. [Private compiled-class inspection](../../local/evidence/interior-daylight/lighting-bytecode.txt)

## Measured native frames

The inputs are native PNGs from the ordinary explorer through its isometric camera. The baseline renderer is the armchair/world-surface build preceding the lighting change. Both Bevy columns used the same seed, site, survey kit, camera and capture waypoint. Each entry is the median of encoded luma over a manually selected rectangle, using 0.2126 R + 0.7152 G + 0.0722 B on 8-bit sRGB channels. The original layouts and camera framing differ, hence the independent pixel rectangles for each engine. The primary occupied-floor patches were used for exposure calibration. [Exact rectangles, deciles and per-visit checks](../../local/evidence/interior-daylight/metrics.json) · [Measurement script](../../tools/compare_room_light.py)

| Native patch | Installed game | Previous Bevy | Room lighting |
| --- | ---: | ---: | ---: |
| Bank occupied checker floor | 77.74 | 154.31 | 76.41 |
| Bank second patch on lobby floor | 93.10 | 155.35 | 71.63 |
| Bank occluded area | 0.00 | 161.25 | 5.65 |
| Cinema occupied floor beside seats | 53.51 | 91.27 | 52.73 |
| Cinema second patch by aisle | 53.79 | 31.86 | 47.80 |

Seven pairs of native visit observations agreed for arrival and later world state. The exposure calibration used bank and cinema seed 42. Additional native visits used bank 97, cinema 191, house 191, hospital 97 and neighborhood shop 42. The second bank patch is still visibly too dark. The original bank floor also shows a warmer color gradient. The original theatre has more seats, and its soft transition into unseen surroundings extends beyond the auditorium. The sandbox retains its visible outdoor geography.

## A door opened at the playable camera

The probe walks to a generated interior bank door, takes a save, opens the door through the simulation, takes a second save and recloses it. Three independent game processes loaded these saves through `--resume --observe`, facing the same way from the same tile. Median luma at rectangle (720, 238) to (773, 276) inside the vault was **5.72 closed, 65.01 open and 5.72 reclosed**. The final save bytes matched the initial closed save. The three saves used the same player position (−29546, −168664) and door (−29546, −168665). [Playable state generator](../../crates/sandbox_world/examples/room_light_probe.rs) · [Private cold-start evidence](../../local/evidence/interior-daylight/bank-door)

```powershell
cargo run --release -p sandbox_world --example room_light_probe -- local/evidence/room-door
foreach ($state in 'closed','open','reclosed') {
    cargo run --release -p bevy_client --bin sandbox -- --observe --resume --save "local/evidence/room-door/$state.json" --kit survey --hide-hud --capture "local/evidence/room-door/$state"
}
```

## Implementation scope

The sun sees a shadow-casting layer containing the occupied roof footprint, walls, window openings and closed doors. Storey voids and exterior gallery stairs stay open. Ceiling light placement uses connected floor regions and room uses. The cinema receives cooler fill and retail, reception and service rooms receive strip lights. A two-channel texture stores current and target obscurity. During a transition a depth prepass identifies the actual surface under each pixel, preserving characters in front of a dark room. Levels and doors remain owned by the simulation. Hall hotels retain their existing saved-room discovery and dedicated visibility rendering. Historical capture modes retain their original presentation.

The generic visibility traversal follows connected space, windows and open thresholds. It can admit an adjoining room around a corner. General explored-room memory, native per-square lighting, directional line of sight, movable light switches, power failure and exact pixel or audio parity remain separate research targets. The generic window cadence also approximates facades with specialized window arrangements. [Lighting and sight traversal](../../crates/bevy_client/src/assembly_view/interior_light.rs) · [Caster geometry](../../crates/bevy_client/src/assembly_view/interior_light/envelope.rs) · [Visibility shader](../../assets/shaders/interior_visibility.wesl)
