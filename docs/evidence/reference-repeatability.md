# Native reference repeatability qualification

R0 measured three original-engine scene boundaries, with three fresh PNG reads and three native PCM recordings per scene. **None of the three image pairs or three PCM pairs matched in any scene.** These are retained raw failures, not perceptual passes or a claim that the engine is intrinsically nondeterministic.

The accepted run is `repeatability02`. The earlier `repeatability01` paused before a normal world/render warmup and is excluded as weak visual evidence. The accepted protocol allows two seconds of normal scene/render updates, sets world speed to zero, then captures the same paused scene repeatedly. The player remains alive with health 100.

| Scene | Compared image pairs | Differing pixels in each pair | Equal PCM pairs |
| --- | --- | --- | --- |
| Stationary room / audiovisual baseline | 0/3 equal | 288,872 / 286,643 / 290,580 | 0/3 |
| Inventory visible | 0/3 equal | 274,302 / 277,058 / 279,663 | 0/3 |
| Door and native zombie present | 0/3 equal | 279,798 / 278,238 / 282,710 | 0/3 |

Images are lossless **1920×1080 RGBA** captured through `Core.TakeFullScreenshot`. Comparison decodes PNG into RGBA bytes and compares every pixel, including UI and the injected performance overlay. No region is masked. All nine files have independent file/pixel hashes.

Audio is captured by the active pass-through FMOD master DSP, before OS mixing: **float32, six channels, 32,000 Hz**, preserving callback channel order. Each trial requests the same `UISelectListItem` event. The protocol includes a nominal 0.75-second preroll followed by a 2.25-second event window, plus command-poll/callback timing; actual clips range approximately 2.992–3.488 seconds. Comparisons preserve sample-count differences and compare overlapping sample bits separately. Every clip contains nonzero samples. Clips are not aligned or resampled to manufacture equality.

Within each paused scene, the observed player position, camera offsets, health, thirst, item count, queue count, world time/age, inventory visibility, door state and zombie coordinates remain constant. **The FPS-derived multiplier still varies.** These are selected observations, not a complete engine/render/mixer snapshot. The door/zombie scene is verified by actual native object observations; camera and line of sight may occlude the objects in the image.

## Unresolved inputs established by this probe

- Pausing world time does not freeze the FPS-derived multiplier.
- Render/UI animation phase and the injected performance overlay are not reset.
- Native ambience, sound-event/mixer phase and callback timing are not reset.
- Exact recording sample boundaries differ; equal event names do not imply equal whole mixer input.
- Complete object, animation, random, renderer and audio state were not restored between trials.

R0's original acceptance explicitly permits a nonrepeating case when differing inputs or unresolved nondeterminism are recorded. This run completes that **qualification measurement**, while establishing that a paused screenshot or world seed alone is insufficient for exact comparisons. It does not close future whole-world replay, candidate pixel equality or candidate PCM equality. Those require stronger state/input capture in R4–R6.

## Evidence and reproduction

- Full raw report: `local/reference/runs/repeatability02/raw-repeatability-report.json`.
- Protocol, native stdout, sound requests and state observations: the same run directory.
- Nine PCM WAVs and independent start records: the same run directory.
- Nine original PNGs: `local/reference/repeatability-cache/Screenshots/repeatability02/`.
- Source: `tools/capture/reference_repeatability.lua`, `run_repeatability.ps1`, `analyze_repeatability.py`.

```powershell
tools/capture/run_repeatability.ps1 -RunName repeatability-new
py tools/capture/analyze_repeatability.py --run-root local/reference/runs/repeatability-new --frames-root local/reference/repeatability-cache/Screenshots/repeatability-new
```

Use a fresh run name and a built capture agent/DSP. Preserve previous raw evidence. The analysis tool's schema describes the actual same-process paused-scene scope; it must not be relabeled an identical whole-world or mixer-state replay.
