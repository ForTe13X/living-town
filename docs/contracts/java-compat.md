# Java semantic compatibility boundary

These libraries implement selected numeric/RNG/string boundaries. They do not implement all Java classes, cellular-automaton randomness, ThreadLocalRandom, whole-game saves, rendering or audio.

## Public API

`java_compat::evaluate_vector(family, input)` dispatches `numeric` and `random`; `pz_formats::evaluate_vector(family, input)` dispatches `string_stream` and `string_buffer`. Both return `Result<serde_json::Value, String>`. The outer error is invalid/unsupported harness input; expected Java exceptions are ordinary JSON outputs. Unknown families must not be silently accepted.

Numeric functions are in `java_compat::numeric`: `idiv`, `irem`, `ldiv`, `lrem`; `fmin`, `fmax`, `dmin`, `dmax`; `f2i`, `f2l`, `d2i`, `d2l`; `string_hash`; raw-bit parsing/format helpers. Division returns `ArithmeticException` for zero and Java's wrapping MIN/-1 result. Min/max preserve Java's signed-zero choice and propagate an input NaN rather than Rust's minimum-number semantics. Hashing consumes UTF-16 units, including isolated surrogates.

`java_compat::rng::JavaRandom` exposes seed scrambling, internal-state restoration, next bits/int/bounded-int/long/boolean/float/double/bytes. `PzRandom` wraps the generator with the observed RandAbstract ID counter, no-draw bounds, endpoint swapping, signed-long-to-int bound/span truncation and sequential float interpolation. This injectable JavaRandom wrapper models RandSeeded behavior; it is not a claim that RandStandard/RandLua use this generator.

`pz_formats::strings` has `encode_stream`, `decode_stream`, `encode_buffer`, `decode_buffer`, UTF-8 helpers, and explicit `ByteOrder`. `Decoded` carries Java UTF-16 units and consumed bytes. Stream strings use a big-endian 32-bit Java character count and big-endian UTF-16 units; null becomes empty on load. ByteBuffer strings use the caller's byte order for a signed-short UTF-8 byte count, with replacement `?` on malformed input encoding. Nonpositive signed lengths return empty after consuming the prefix, even if payload bytes remain. UTF-8 decoder replacement grouping handles an encoded surrogate as one malformed subsequence.

## Vector transport

For `numeric`, integer input `a`/`b` values are decimal strings. Float input values are raw hexadecimal bits. Integer outputs are `{bits: eight_or_sixteen_hex_digits}`, float outputs use the same widths, and thrown arithmetic exceptions are `{exception: simple_java_class_name}`. Operations: iadd/isub/imul/idiv/irem/ishl/ishr/iushr, long counterparts, fmin/fmax/dmin/dmax, f2i/f2l/d2i/d2l, string_hash (`units` array).

For `random`, input is `{seed: decimal_string, ops: [...]}` with optional internal `state` and initial `pz_id` (also accepts `pzId`). Operations: nextInt (optional bound), nextLong, nextFloat, nextDouble, nextBoolean, nextBytes (count); pzNextInt/pzNextLong (bound); pzRangeInt/pzRangeLong/pzRangeFloat (min/max). Int/long bounds are decimal strings; float range endpoints are raw-bit hex. Output is `{results:[{op,value}|{op,exception}],state:decimal_string}` and includes `pzId` when a PZ wrapper is used. Int/long results are decimal strings; floats are bits; booleans are JSON bools; bytes are hex. Failures do not reset or redraw the generator.

For either string family, input `{units:[u16...]}` or `{units:null}` produces `{hex,decoded_units}` or `{hex,exception}` if the encoded stream cannot be loaded. Diagnostic decode-only input `{mode:"decode",hex:"..."}` returns `{decoded_units,consumed}` or `{exception}`. ByteBuffer tests may explicitly select `order:"little"`; default is big-endian. The decode-only wrapped array's capacity equals its length; a declared length beyond capacity reproduces `IllegalArgumentException`, not a general claim about every sliced ByteBuffer.

## Evidence and limits

Reference observations: `RandAbstract` bytecode, `GameWindow.WriteString/ReadString` stream overloads, `GameWindow$StringUTF` bytecode; private dumps under the sibling research directory. JDK numeric/Random behavior is compared with the pinned reference JRE, not inferred from Rust tests alone. OpenJDK's UTF-8 malformed grouping was checked against the [JDK 25 implementation](https://github.com/openjdk/jdk/blob/jdk-25-ga/src/java.base/share/classes/sun/nio/cs/UTF_8.java); implementation here uses independently structured unit/byte traversal.

Unit tests cover arithmetic faults, signed zeros/NaN payloads, JavaRandom known seed outputs, no-draw/error-state transitions, both codecs, surrogate replacement, signed-length behavior and truncated headers. Integration evidence belongs to the generated oracle corpus and its comparison report. No library unit test establishes full PZ format or game parity.

Initial measured differential result on 15 November 2026: 3,275 admitted vectors passed with zero differences in both debug and optimized release builds (3,183 numeric, 36 mixed random sequences, 28 stream strings, 28 ByteBuffer strings) from the real Java oracle corpus SHA-256 `e7ec26d68b72fd52c98a64bd5506c7c5d1f69e159fcd963a94e14d8fda8e7335`. Nine focused Rust tests and warning-denying clippy checks also passed. The random initial-ID input alias was corrected after the first comparison; no RNG formula/state divergence was observed in this corpus. The full integrated runner remains an integration-owner check.
