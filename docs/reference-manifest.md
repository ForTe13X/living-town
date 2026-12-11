# Reference build and environment

The authoritative machine-readable records are ignored local evidence, not copied game content in the repository:

- `local/reference/content-manifest.json`: hashes of all 47,819 files in the running reference environment, 10,241,699,773 bytes. The initial installed inventory had 47,818 files; normal game startup additionally extracted `sqlitejdbc.dll` (989,696 bytes).
- `local/reference/environment-manifest.json`: OS, CPU, memory, GPU/driver, resolution, timezone/culture, effective JVM properties, original launcher and diagnostic arguments, mods/options, Rust/LLVM/target and build-input hashes.
- `local/reference/runs/walkthrough02/launch.json`, `video-final.json`, `audio-final.json`, `capture-timing.csv`: actual capture configuration and timing.
- `local/reference/oracle-manifest.json`, `local/lua_oracle/manifest.json`: reference corpus provenance, repeatability, controlled inputs and stub boundaries.

JAR SHA-256: `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`. The bytecode's initial version constructor contains 42.22; stronger runtime evidence reports **42.22.2 3d39148846** through Core.getVersion and the in-game display. The earlier folder-label uncertainty is resolved for this local runtime.

The original launcher selects bundled Zulu Java 25.0.5 and 3072 MiB heap with Steam integration enabled. Capture deliberately uses offline mode, a separate cache, a 4096 MiB heap, private instrumentation and a pass-through audio tap. These variants are recorded explicitly and must not silently replace the original launcher contract.

The video boundary is the original render thread's default framebuffer FRONT after swap: **1920 × 1080 RGBA8**, with wall-clock VFR timestamps. The native recording contains 6,340 written frames over approximately 489.7 seconds, without dropped queue frames or read failures. H.264 is a viewing copy; PNG screenshots preserve the lossless image evidence.

The audio boundary is a pass-through FMOD master-channel DSP before the OS mix: **32,000 Hz, six channels, float32 PCM**. The finished source WAV contains about 490.176 seconds. Samples can exceed ±1 in this floating-point mixer boundary. The cast downmixes to stereo, attenuates game/voice tracks and limits the viewing mix; that mix is not an exact PCM fixture.

The eight-minute cast trims the source tail, uses 431.232 seconds of authored speech, and includes 110 timed captions. All twelve chapter markers occurred without controller action errors in the accepted run. The character reached zero health; the cast describes the failed retreat rather than claiming a successful recovery.

R0 scene repeatability and observation-effects measurements are separate from candidate equivalence. Their final reports are linked from the execution anchor. Exact whole-game replay, native subsystem replacement and candidate visual/audio equality remain unproven.
