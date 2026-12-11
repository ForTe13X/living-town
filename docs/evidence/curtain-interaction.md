# Domestic window curtains

Stand beside a fitted window on the room side and press **B**. The status line shows whether B will draw or open the curtains. The cloth changes position and drawing it reduces sunlight at the window. The glass stays shut. Open curtains are the default and a save records only drawn curtains. [Window and room captures](curtain-interaction.jpg)

## Installed bedroom

Two private research characters started at (10649, 9379, 0) in separately generated sessions of the installed distribution. Each used the ordinary curtain timed action on the same placed window and stayed on the same square. Both runs observed the curtain open, closed and open again. The window remained closed in every sample. The game recorded 86 and 87 native movie frames respectively. [First native run](../../local/reference/runs/curtain-b3bd5025/curtain-report.json) · [Second native run](../../local/reference/runs/curtain-569ed8dd/curtain-report.json)

| Installed square light level | Open | Drawn | Reopened |
| --- | ---: | ---: | ---: |
| First fresh game | 0.93725 | 0.89804 | 0.93725 |
| Second fresh game | 0.93725 | 0.74902 | 0.93725 |

In the compiled Java, `IsoWindow` locates its curtain and delegates the state change. `IsoCurtain` persists its own open flag. Its directional vision test consults that flag and the side of the window being crossed. Room-side reachability, a curtain state independent of the glass, and illumination after the action can consequently be tested separately. The closed square's light differed between the two native runs. [Private class inspection](../../local/evidence/curtain-study/window-curtain-bytecode.txt) · [Native capture driver](../../tools/capture/observe_curtain.py)

## Generated houses

The shared window rule picks straight exterior grade walls of houses and uses the same bay spacing as the exterior renderer. A curtain requires a living, sleeping or kitchen room and a clear operating tile on the room side. The player cannot reach through the wall from the street. An obstructing furnishing, corner or different storey excludes the candidate. Each house supplies its own cloth and plaster colors. The far facade retains the lining, sill, rod and cloth in the playable cutaway. Near faces follow the camera cutaway. If two window bays share one operating tile, B selects the first in north, east, south, west order. [Window generation](../../crates/worldgen/src/windows.rs) · [Game action](../../crates/sandbox_world/src/storey/curtains.rs) · [Cutaway presentation](../../crates/bevy_client/src/assembly_view/curtains.rs)

The probe walked by ordinary cardinal movement to three generated windows. Each window received separate cold launches for the open, drawn and reopened saves. The household visit on seed 42 had six fitted bays, seed 17 had nine and seed 731 had seven. Drawing the curtains added one saved wall address. Reopening them restored the initial bytes for all three houses. The wall remained impassable for both states. Validation covers duplicate records, an invalid storey and an attempt beyond reach. [Playable state probe](../../crates/sandbox_world/examples/curtain_visit.rs) · [Private measurements and save comparisons](../../local/evidence/curtain-study/curtain-metrics.json)

| Floor patch median encoded luma, 0–255 | Open | Drawn | Reopened |
| --- | ---: | ---: | ---: |
| Installed bedroom carpet, first session | 55.11 | 49.10 | 55.03 |
| Generated house, seed 42 | 53.20 | 45.42 | 53.20 |

The measurement uses the same rectangle within each three-frame sequence. The rectangles are (934, 573) to (963, 592) in the 1920 × 1010 native frames and (732, 418) to (756, 437) in the 1440 × 900 Bevy frames. Encoded luma is 0.2126 R + 0.7152 G + 0.0722 B on 8-bit sRGB channels. The original bedroom has carpet and the generated house has wood flooring. The partial shade and the reversible change are the comparison, with distinct levels and geometry. [Private paired native images](../../local/evidence/curtain-study/source-and-bevy.jpg)

```powershell
cargo run --release -p sandbox_world --example curtain_visit -- local/evidence/curtain-study/play 42
cargo run --release -p bevy_client --bin sandbox -- --resume --save local/evidence/curtain-study/play/open.json --kit survey
```

The current scope is grade-level domestic curtains visible from the occupied building. The sun's shadow and an approximation of reflected daylight respond to the cloth. Actor and NPC sight through exterior windows, glass movement, climbing, breakage, cloth installation, upper-floor curtains and interaction from the street are future work. The sandbox persists these edits in its own save format.
