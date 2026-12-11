# Walkthrough narration and factual boundaries

The cast is authored English commentary for a continuous eight-minute original-game reference walkthrough. It explicitly distinguishes the native Java game from the partial Rust/Bevy implementation, identifies scripted inputs and the tutorial setup without promising invulnerability, and does not turn requested actions into claimed successes.

The synthesis tool reads the run's local `stdout.log` for chapter markers, action errors, movement traces, thirst changes and the finished marker. Those observations choose authored wording. No raw log, capture, asset, filesystem path or private identifier is sent to the TTS service; only the authored narration text is submitted. The private manifest retains the local facts and log hash.

## Reproduce

The preinstalled Edge TTS 7.2.8 failed with HTTP 403. The current 7.3.1 package worked without authentication changes or custom service-header workarounds. Install it under an ignored local dependency directory rather than changing global Python packages:

```powershell
py -m pip install --target local/tts-runtime edge-tts==7.3.1
$env:PYTHONPATH = (Resolve-Path local/tts-runtime).Path
py tools/capture/narrate_walkthrough.py --run-root local/reference/runs/FINAL_RUN --output-root local/evidence/narration --require-finished
```

This uses [Edge TTS](https://github.com/rany2/edge-tts), `en-US-GuyNeural`, ffmpeg and ffprobe. Base rate is -8%; a chapter is resynthesized faster only when needed to fit its actual time slot. Text/voice/rate-keyed cached MP3 files and word boundaries allow final-log reconciliation without regenerating unchanged chapters.

Outputs are individual chapter MP3s and word marks, `narration.wav` (48 kHz mono PCM16, exactly 480 seconds), `narration.mp3`, `captions.srt`, `captions.json` and `narration-manifest.json`. The manifest includes voice/version, clip durations, complete authored text, hashes, log-derived facts, and whether the log was complete. The integration owner mixes narration with native game audio and encodes the video.

## Timeline and validation

Chapter starts follow the capture controller: 0, 30, 65, 100, 135, 175, 215, 260, 310, 365, 410 and 450 seconds. Voice begins 1.2 seconds after each chapter marker. When native video status exists, the tool automatically shifts voice/captions by controller start minus video start; `--timeline-offset` can explicitly override a reviewed alignment and `--timeline-seconds` sets an alternate measured length. The first pass produced 1,079 words, 432.072 seconds of actual speech and 114 subtitle segments on a 480-second timeline. That pass was explicitly provisional because the game sequence was still running and later had a diagnostic restart. Final narration must use the selected final run and `--require-finished`, which also checks that all twelve chapter markers exist.

The tool verifies each speech clip fits before the next chapter, checks nonempty audio/word boundaries, probes the final duration and records hashes. Captions use returned word offsets rather than invented uniform timing. Final checks should confirm increasing subtitle times within the video, no overlapping speech clips, nonzero speech energy and a completed reference log. Audio loudness and final mixed-video review belong to the integration evidence.

The final `walkthrough02` cast was reconciled against the finished log with all twelve chapters and no `action_error` markers. It has **1,044 authored words, 431.232 seconds of speech, 110 non-overlapping captions and a 480-second PCM timeline**, shifted by **-0.479 seconds** to match the native video origin. The last caption ends at 478.298624 seconds. PCM mean volume is -20.7 dB and peak -0.7 dB before the integration mix. Final WAV SHA-256 is `4e44cd14272845eccaec95eb499dfab34100d09b825a1c1326a5f7c4dece6039`.

This run's inspection reports health zero and inventory count zero after the threat. The cast explicitly describes a failed retreat rather than narrating recovery or successful shelter arrival. It calls the tutorial a starting scenario, not a guarantee of survival. Final assets and a validation report live under ignored `local/evidence/narration/`.

## Factual wording rules

- A chapter marker confirms the chapter was reached, not that every queued action completed.
- Any `action_error` makes that chapter explicitly an attempt, without a success claim.
- The kitchen movement sentence requires a measured coordinate change; the drinking state sentence requires an observed thirst drop.
- Doors, zombies, food consumption and save requests are described as controlled experiments or attempts unless stronger scene/state evidence is available. No unlogged save interchange is claimed.
- The native footage is never presented as Rust gameplay. Selected method/codec parity does not become full-game, save-file, pixel or audio-sample equivalence.
- Failures and partial mutations remain part of the story rather than being narrated away.
