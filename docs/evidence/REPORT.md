# R0–R3 checkpoint evidence

The requested first four of eight milestones are implemented and verified within their original boundaries. The full game is not half ported by feature count: R0–R3 establish the qualified reference, method map, comparison harness and selected matched action/inventory/survival region. R4–R7 retain the world encounter, complete saves, candidate visual/audio equality and integrated release work.

## Implementation and tests

The integrated workspace passes formatting, Clippy with warnings denied, fifteen unit tests and exact differential comparisons in both debug and release. **6,353 vectors across twenty families match with zero setup errors or mismatches.** A deliberately corrupted expected output is detected and reports its first differing field.

Reference generation repeats **5,417 Java vectors** identically across three fresh bundled-Java processes. Private projected classes retain **116 original Code attributes**, verified byte-for-byte. Separately, **936 literal installed-Lua vectors** repeat identically in the installed Kahlua VM. Explicit stubs and semantic cases are documented; this is not dynamic whole-method coverage or full-engine equivalence.

The instruction map covers all **5,125 game classes / 57,918 methods**, with 392 native declarations and 1,975,118 decoded instructions. Instruction extents and direct branch/handler targets validate. Independent javap checks pass for nine classes. Real root selectors cover 25 domains and 220 overloads; all 55 packages have ownership, dependency and inspection status. See [the method/fixture matrix](../coverage/ADMITTED_METHOD_MATRIX.md).

## Reference qualification

The full runtime/content manifest and effective environment are frozen under ignored `local/reference/`. Direct engine observation resolves the reference identity to **42.22.2 / 3d39148846**.

[Six-process observation-effects measurements](observation-effects.md) preserve three raw version-marker differences between uninstrumented and passive-agent runs. Each arm repeats identically; the other twelve query keys agree across all six processes. Active recording effects are not inferred from that passive probe.

[Three-scene raw repeatability measurements](reference-repeatability.md) include nine native PNGs and nine pre-OS PCM clips. All raw image/PCM pair comparisons differ. Selected paused-world scalars remain constant except the FPS multiplier; render/UI phase, overlay, mixer phase and sample boundaries remain explicit unreset inputs. This completes R0's measurement/qualification gate under its stated nonrepeating-case allowance. It does not establish exact scene replay or remove these future R4–R6 dependencies.

## Visual and audio evidence

The accepted original-engine walkthrough uses programmatic in-game control and native framebuffer/mixer capture. No desktop input automation was needed. All twelve chapter markers occurred without controller action errors. The player died after the zombie encounter; the cast describes that failed retreat.

- **Cast:** `local/evidence/survival-lab-reference-cast.mp4`, 480.267 seconds, 1920×1080 H.264, native game sound mixed with English commentary, and default English subtitle track.
- **Voice:** 1,044 authored words, 431.232 seconds of speech, 110 non-overlapping timed captions. Finished-log reconciliation and hashes are in `local/evidence/narration/`.
- **Original source video:** 6,340 VFR frames over 489.667 seconds, zero dropped/readback-failed frames. Timing is wall-clock based, not a manufactured fixed-rate image sequence.
- **Original mixer source:** 490.176 seconds of float32 PCM, six channels, 32 kHz; approximately 94 million nonzero samples. Raw source preserves values beyond ±1; the viewing mix is attenuated/limited.
- **Mix integrity:** measured mean −24.8 dB and peak −2.7 dB. Source timestamps, trim offset, encoding command, stream checks and output SHA-256 are in `local/evidence/walkthrough-manifest.json`.
- **Bevy:** `local/evidence/bevy-final/` contains native Bevy screenshots of the running comparison inspector. It shows a labeled reference image and actually evaluates Rust cases. It does not present original pixels as candidate rendering.

The coordinator inspected the original-video contact sheet, representative drinking/encounter frames, the paused-scene image and final Bevy layout. Audio/sample/level and subtitle/timing integrity were checked programmatically. The report does not claim a human listening review or candidate pixel/PCM identity.

## Recoverable paths

The workspace lives at the local repository root. Its source, tools, contracts and implementation plan are in local Git. Acquired content, projected classes, raw traces and media stay under ignored `local/` or the separate installation. Nothing was published.

Run `.\tools\dev.ps1 -Action Verify` to regenerate and compare the private corpus. Run `-Action Coverage` for the instruction map and `-Action Client` for the inspector. [The execution anchor](../EXEC_PLAN.md) names the next bounded R4 task and preserves all later fidelity requirements.
