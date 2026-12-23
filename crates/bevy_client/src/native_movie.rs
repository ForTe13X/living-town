//! In-game MP4 capture from the native offscreen camera target.

use super::footfall_audio::{Cue, RATE, Sound, SpatialSound};
use sandbox_world::biomech_v12::{
    AcousticSurfaceKind, FootwearGaitClass, SoundEventKind, SoundEventRecord,
    footwear_surface_acoustic_timbre,
};
#[path = "native_movie/fixed.rs"]
pub(crate) mod fixed;
#[path = "native_movie/trace.rs"]
mod trace;
use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

static AVX2_DETECT_CACHE: AtomicU8 = AtomicU8::new(0);

#[cfg(all(target_arch = "x86_64", has_avx2_asm))]
unsafe extern "C" {
    fn whiteout_avx2_rgba_to_rgb24(src: *const u8, dst: *mut u8, num_pixels: u64);
    #[cfg(test)]
    fn whiteout_avx2_version() -> i32;
}

/// Returns `true` when the CPU supports AVX2, cached in an `AtomicU8` after first probe.
pub(crate) fn avx2_supported() -> bool {
    match AVX2_DETECT_CACHE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            #[cfg(target_arch = "x86_64")]
            let supported = std::arch::is_x86_feature_detected!("avx2");
            #[cfg(not(target_arch = "x86_64"))]
            let supported = false;
            AVX2_DETECT_CACHE.store(if supported { 2 } else { 1 }, Ordering::Relaxed);
            supported
        }
    }
}

fn compact_rgba8_to_rgb24_scalar(rgba: &[u8], rgb: &mut [u8]) {
    for (src, dst) in rgba.chunks_exact(4).zip(rgb.chunks_exact_mut(3)) {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
    }
}

/// Compacts `RGBA8` pixels into packed `RGB24`, using the AVX2 assembly kernel when supported
/// (with `core::arch::x86_64` / scalar fallback when the host lacks AVX2 or `w64devkit`).
pub(crate) fn compact_rgba8_to_rgb24(rgba: &[u8], rgb: &mut Vec<u8>) {
    let num_pixels = rgba.len() / 4;
    rgb.resize(num_pixels * 3, 0);
    if num_pixels == 0 {
        return;
    }
    #[cfg(all(target_arch = "x86_64", has_avx2_asm))]
    if avx2_supported() {
        // SAFETY: `rgba` has at least `num_pixels * 4` readable bytes and `rgb` has exact
        // `num_pixels * 3` writable bytes; the Windows x64 ABI ASM loop guards the tail (`n - 4`).
        unsafe {
            whiteout_avx2_rgba_to_rgb24(rgba.as_ptr(), rgb.as_mut_ptr(), num_pixels as u64);
        }
        return;
    }
    #[cfg(all(target_arch = "x86_64", not(has_avx2_asm)))]
    if avx2_supported() {
        // SAFETY: `avx2_supported()` verified AVX2 feature bit.
        unsafe {
            compact_rgba8_to_rgb24_avx2_intrinsics(rgba, rgb, num_pixels);
        }
        return;
    }
    compact_rgba8_to_rgb24_scalar(rgba, rgb);
}

#[cfg(all(target_arch = "x86_64", not(has_avx2_asm)))]
#[target_feature(enable = "avx2")]
unsafe fn compact_rgba8_to_rgb24_avx2_intrinsics(rgba: &[u8], rgb: &mut [u8], num_pixels: usize) {
    use core::arch::x86_64::*;
    if num_pixels < 12 {
        compact_rgba8_to_rgb24_scalar(rgba, rgb);
        return;
    }
    #[rustfmt::skip]
    let shuf = _mm256_setr_epi8(
        0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, -1, -1, -1, -1,
        0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, -1, -1, -1, -1,
    );
    let mut i = 0usize;
    let safe_limit = num_pixels - 4;
    while i + 8 <= safe_limit {
        unsafe {
            let v = _mm256_loadu_si256(rgba.as_ptr().add(i * 4).cast::<__m256i>());
            let packed = _mm256_shuffle_epi8(v, shuf);
            let lo = _mm256_castsi256_si128(packed);
            let hi = _mm256_extracti128_si256::<1>(packed);
            _mm_storeu_si128(rgb.as_mut_ptr().add(i * 3).cast::<__m128i>(), lo);
            _mm_storeu_si128(rgb.as_mut_ptr().add(i * 3 + 12).cast::<__m128i>(), hi);
        }
        i += 8;
    }
    if i < num_pixels {
        compact_rgba8_to_rgb24_scalar(&rgba[i * 4..], &mut rgb[i * 3..]);
    }
}
pub(crate) use trace::CaptureTracePlugin;
use trace::{FrameTiming, RequestTrace};

use bevy::{
    diagnostic::FrameCount,
    prelude::*,
    render::{
        gpu_readback::{ReadbackComplete, ReadbackOnce},
        render_resource::{TextureFormat, TextureUsages},
        renderer::RenderDevice,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum FrameRate {
    #[default]
    Fps15 = 15,
    Fps30 = 30,
}

impl std::str::FromStr for FrameRate {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "15" => Ok(Self::Fps15),
            "30" => Ok(Self::Fps30),
            _ => Err(format!("--record-fps expects 15 or 30, received {value}")),
        }
    }
}

impl FrameRate {
    fn samples(self) -> u64 {
        u64::from(RATE / self as u32)
    }

    fn finalization_timeout(self, frames: u64) -> Duration {
        let seconds = frames.div_ceil(u64::from(self as u32));
        Duration::from_secs(20 + seconds.min(160))
    }

    fn slot(self, elapsed: Duration) -> u64 {
        let slots = elapsed.as_nanos() * u128::from(self as u32) / 1_000_000_000;
        u64::try_from(slots).unwrap_or(u64::MAX)
    }

    fn step(self, slot: u64) -> Duration {
        if self == Self::Fps15 {
            // Preserve the duration used by archived 15 fps fixed-clock films.
            return Duration::from_secs_f64(1.0 / 15.0);
        }
        let rate = u64::from(self as u32);
        let i = slot % rate;
        Duration::from_nanos((i + 1) * 1_000_000_000 / rate - i * 1_000_000_000 / rate)
    }
}

const WARMUP: Duration = Duration::from_millis(650);
const INITIAL_RING_WAIT_LIMIT: Duration = Duration::from_secs(12);
const GPU_TIMEOUT: Duration = Duration::from_secs(4);
const COLD_GPU_TIMEOUT: Duration = Duration::from_secs(90);
const MIN_GPU_POLLS: u16 = 120;

#[derive(Resource)]
pub(crate) struct MovieCapture {
    rate: FrameRate,
    fixed: Option<fixed::CaptureClock>,
    target: Option<Handle<Image>>,
    width: u32,
    height: u32,
    epoch: Option<Duration>,
    ring_wait_started: Option<Instant>,
    pending: VecDeque<Request>,
    last_slot: Option<u64>,
    previous: Vec<u8>,
    has_live_frame: bool,
    settled_frames: u8,
    encoder: Arc<Mutex<Encoder>>,
}

pub(crate) struct MovieOutput(Arc<Mutex<Encoder>>);

struct Request {
    data: Option<Vec<u8>>,
    trace: Option<RequestTrace>,
    entity: Entity,
    issued: Duration,
    slot: u64,
    polls: u16,
}

impl Request {
    #[cfg(test)]
    fn timed_out(&self, now: Duration) -> bool {
        self.timed_out_with_limit(now, GPU_TIMEOUT)
    }

    fn timed_out_with_limit(&self, now: Duration, limit: Duration) -> bool {
        // A save reload or first cold DX12 PSO compile can stall without advancing the render
        // schedule. Only give up after both wall time and render opportunities.
        self.polls >= MIN_GPU_POLLS && now.saturating_sub(self.issued) >= limit
    }
}

#[derive(Clone, Copy, Debug)]
struct SpatialCue {
    onset: u64,
    spatial: SpatialSound,
}

#[derive(Clone, Debug)]
struct StereoPcmClip {
    onset: u64,
    audible: usize,
    samples_l: Arc<[i16]>,
    samples_r: Arc<[i16]>,
    world_pos: [f32; 3],
    pan_hint: f32,
    enclosure_01: f32,
    fundamental_f0_hz: f32,
}

impl MovieCapture {
    #[allow(dead_code)]
    pub(crate) fn sound(&self, now: Duration, cue: Sound) {
        self.sound_spatial(
            now,
            SpatialSound {
                sound: cue,
                world_pos: [0.0, 0.0, 0.0],
                pan_hint: 0.0,
                intensity: 1.0,
                gain_l: std::f32::consts::FRAC_1_SQRT_2,
                gain_r: std::f32::consts::FRAC_1_SQRT_2,
            },
        );
    }

    fn sound_offset(&self, now: Duration) -> Option<u64> {
        if self.fixed.is_some() {
            Some(self.last_slot.map_or(0, |s| s + 1) * self.rate.samples())
        } else {
            self.epoch.map(|epoch| {
                (now.saturating_sub(epoch).as_nanos() * u128::from(RATE) / 1_000_000_000) as u64
            })
        }
    }

    /// The journal has one voice. Retire the previous reply at the exact
    /// time the live entity left the scene, including when loading a save.
    pub(crate) fn end_dialogue(&self, now: Duration) {
        if let Some(offset) = self.sound_offset(now)
            && let Ok(mut enc) = self.encoder.lock()
            && let Some(clip) = enc.stereo_clips.last_mut()
        {
            clip.audible = clip.audible.min(offset.saturating_sub(clip.onset) as usize);
        }
    }

    pub(crate) fn sound_spatial(&self, now: Duration, spatial: SpatialSound) {
        if let Some(offset) = self.sound_offset(now)
            && let Ok(mut enc) = self.encoder.lock()
        {
            enc.cues.push(SpatialCue {
                onset: offset,
                spatial,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sound_stereo_pcm_48k(
        &self,
        now: Duration,
        samples_left: &[f32],
        samples_right: &[f32],
        world_pos: [f32; 3],
        pan_hint: f32,
        enclosure_01: f32,
        fundamental_f0_hz: f32,
    ) {
        let len = samples_left.len().min(samples_right.len());
        if len == 0 {
            return;
        }
        if let Some(offset) = self.sound_offset(now)
            && let Ok(mut enc) = self.encoder.lock()
        {
            let sl: Arc<[i16]> = samples_left[..len]
                .iter()
                .map(|&v| (v.clamp(-0.999, 0.999) * 32766.0).round() as i16)
                .collect::<Vec<_>>()
                .into();
            let sr: Arc<[i16]> = samples_right[..len]
                .iter()
                .map(|&v| (v.clamp(-0.999, 0.999) * 32766.0).round() as i16)
                .collect::<Vec<_>>()
                .into();
            enc.stereo_clips.push(StereoPcmClip {
                onset: offset,
                audible: len,
                samples_l: sl,
                samples_r: sr,
                world_pos,
                pan_hint,
                enclosure_01,
                fundamental_f0_hz,
            });
        }
    }

    #[allow(dead_code)]
    pub(crate) fn start(
        path: &Path,
        width: u32,
        height: u32,
        fixed: bool,
        rate: FrameRate,
    ) -> Result<(Self, MovieOutput), String> {
        Self::start_with_capture_dir(path, None, width, height, fixed, rate)
    }

    pub(crate) fn start_with_capture_dir(
        path: &Path,
        capture_dir: Option<&Path>,
        width: u32,
        height: u32,
        fixed: bool,
        rate: FrameRate,
    ) -> Result<(Self, MovieOutput), String> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err("An MP4 capture needs positive even dimensions.".into());
        }
        let encoder = Arc::new(Mutex::new(Encoder::start(
            path,
            capture_dir.map(Path::to_path_buf),
            width,
            height,
            rate,
            fixed,
        )?));
        let capture = Self {
            rate,
            fixed: fixed.then(fixed::CaptureClock::default),
            target: None,
            width,
            height,
            epoch: None,
            ring_wait_started: None,
            pending: VecDeque::new(),
            last_slot: None,
            previous: Vec::new(),
            has_live_frame: false,
            settled_frames: 0,
            encoder: Arc::clone(&encoder),
        };
        Ok((capture, MovieOutput(encoder)))
    }

    pub(crate) fn attach(&mut self, handle: Handle<Image>, images: &mut Assets<Image>) {
        let Some(mut image) = images.get_mut(&handle) else {
            return;
        };
        let descriptor = &mut image.texture_descriptor;
        if descriptor.size.width == self.width
            && descriptor.size.height == self.height
            && descriptor.size.depth_or_array_layers == 1
            && matches!(
                descriptor.format,
                TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
            )
        {
            descriptor.usage |= TextureUsages::COPY_SRC;
            self.target = Some(handle);
        }
    }
}

/// Bevy copies the target after rendering. At 30 fps in real time, a bounded
/// queue lets the next slot take its own sample while the previous copy returns.
pub(crate) fn capture_frame(
    mut commands: Commands,
    time: Res<Time<Real>>,
    expedition: Option<Res<crate::Expedition>>,
    mut movie: ResMut<MovieCapture>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed();
    if movie.fixed.is_none() {
        if now < WARMUP {
            return;
        }
        // Wait for world generation and the initial `5x5` chunk ring around the player/vehicle
        // to finish streaming before opening live capture so recordings never start over loading
        // screens or unloaded chunk voids.
        if !movie.has_live_frame {
            let Some(exp) = expedition.as_deref() else {
                return;
            };
            let started = *movie.ring_wait_started.get_or_insert_with(Instant::now);
            if !crate::streaming::initial_chunk_ring_settled(exp)
                && started.elapsed() < INITIAL_RING_WAIT_LIMIT
            {
                return;
            }
        }
    }
    if let Some(clock) = movie.fixed.as_mut() {
        match clock.ready() {
            Ok(true) => {}
            Ok(false) => return,
            Err(msg) => {
                fail(&mut exit, msg);
                return;
            }
        }
    }
    let Some(target) = movie.target.clone() else {
        fail(
            &mut exit,
            "The offscreen RGBA movie target was not initialized.",
        );
        return;
    };
    let timeout_limit = if movie.has_live_frame {
        GPU_TIMEOUT
    } else {
        COLD_GPU_TIMEOUT
    };
    if let Some(request) = movie.pending.front_mut() {
        request.polls = request.polls.saturating_add(1);
        if request.timed_out_with_limit(now, timeout_limit) {
            fail(&mut exit, "Timed out waiting for the rendered movie frame.");
            return;
        }
    }
    let capacity = if movie.rate == FrameRate::Fps30 && movie.fixed.is_none() {
        4
    } else {
        1
    };
    if movie.pending.len() >= capacity {
        return;
    }
    let slot = if movie.fixed.is_some() {
        movie.last_slot.map_or(0, |last| last + 1)
    } else {
        let epoch = *movie.epoch.get_or_insert(now);
        movie.rate.slot(now.saturating_sub(epoch))
    };
    if movie
        .pending
        .back()
        .map(|r| r.slot)
        .or(movie.last_slot)
        .is_some_and(|last| slot <= last)
    {
        return;
    }
    let trace = movie.fixed.as_ref().map(fixed::CaptureClock::request_trace);
    let mut readback = commands.spawn(ReadbackOnce::texture(target));
    readback.observe(receive_frame);
    if let Some(trace) = &trace {
        readback.insert(trace.copy.clone());
    }
    movie.pending.push_back(Request {
        data: None,
        trace,
        entity: readback.id(),
        issued: now,
        slot,
        polls: 0,
    });
}

fn receive_frame(
    mut event: On<ReadbackComplete>,
    mut movie: ResMut<MovieCapture>,
    frame: Res<FrameCount>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    commands.entity(event.entity).try_despawn();
    let (width, height) = (movie.width, movie.height);
    let Some(request) = movie.pending.iter_mut().find(|r| r.entity == event.entity) else {
        return;
    };
    let mut data = std::mem::take(&mut event.data);
    if let Err(error) = unpad(&mut data, width, height) {
        fail(&mut exit, &error);
        return;
    }
    request.data = Some(data);
    // The GPU may return a newer sample first. Encoding always follows its
    // original clock slot, including any elapsed-time holds between requests.
    while let Some((slot, data, trace)) = take_ready_frame(&mut movie.pending) {
        let timing = trace.map(|trace| trace.finish(slot, frame.0));
        if let Err(error) = write_readback(&mut movie, slot, data, timing) {
            fail(&mut exit, &error);
            return;
        }
    }
}

fn take_ready_frame(
    pending: &mut VecDeque<Request>,
) -> Option<(u64, Vec<u8>, Option<RequestTrace>)> {
    let data = pending.front_mut()?.data.take()?;
    let request = pending.pop_front()?;
    Some((request.slot, data, request.trace))
}

/// Reject solid-black startup 3D viewports (even when bright HUD text/cards are already drawn
/// along screen margins!) and uniform flat `ClearColor` sky frames captured before world chunks
/// & lighting settle, so live `--record` clips begin directly on crisp rendered frames.
pub(crate) fn is_settled_scene_frame(rgba: &[u8], width: u32, height: u32) -> bool {
    let expected = (width as usize).saturating_mul(height as usize);
    if expected < 64 || rgba.len() < expected.saturating_mul(4) {
        return true;
    }
    let w = width as usize;
    let h = height as usize;
    // Sample strictly inside the central 3D viewport rectangle (`x in [26%, 74%]`,
    // `y in [20%, 82%]`), excluding the top HUD header/pill, left Daily Life card,
    // right Bag card, and bottom status/controls bar (`#167` `rec2 t02s`).
    let (x0, x1) = if w >= 64 {
        ((w * 26) / 100, ((w * 74) / 100).max((w * 26) / 100 + 1))
    } else {
        (0, w)
    };
    let (y0, y1) = if h >= 64 {
        ((h * 20) / 100, ((h * 82) / 100).max((h * 20) / 100 + 1))
    } else {
        (0, h)
    };
    let roi_w = x1.saturating_sub(x0).max(1);
    let roi_h = y1.saturating_sub(y0).max(1);
    let step_x = (roi_w / 24).max(1);
    let step_y = (roi_h / 16).max(1);

    let (mut min_r, mut max_r) = (255u8, 0u8);
    let (mut min_g, mut max_g) = (255u8, 0u8);
    let (mut min_b, mut max_b) = (255u8, 0u8);
    let mut max_luma = 0u16;
    let mut total = 0usize;
    let mut dead_black = 0usize;
    let mut non_trivial = 0usize;

    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let base = (y * w + x) * 4;
            let (r, g, b) = (rgba[base], rgba[base + 1], rgba[base + 2]);
            min_r = min_r.min(r);
            max_r = max_r.max(r);
            min_g = min_g.min(g);
            max_g = max_g.max(g);
            min_b = min_b.min(b);
            max_b = max_b.max(b);
            let luma = (u16::from(r) * 54 + u16::from(g) * 183 + u16::from(b) * 19) >> 8;
            max_luma = max_luma.max(luma);
            if luma < 4 {
                dead_black += 1;
            }
            if luma >= 8 {
                non_trivial += 1;
            }
            total += 1;
            x += step_x;
        }
        y += step_y;
    }
    if total == 0 {
        return true;
    }
    let span = (max_r.saturating_sub(min_r))
        .max(max_g.saturating_sub(min_g))
        .max(max_b.saturating_sub(min_b));
    max_luma >= 12
        && span >= 18
        && dead_black * 100 <= total * 35
        && non_trivial * 100 >= total * 25
}

fn write_readback(
    movie: &mut MovieCapture,
    slot: u64,
    data: Vec<u8>,
    timing: Option<FrameTiming>,
) -> Result<(), String> {
    if !movie.has_live_frame {
        let required_settled = if movie.fixed.is_some() { 2 } else { 6 };
        if is_settled_scene_frame(&data, movie.width, movie.height) {
            movie.settled_frames = movie.settled_frames.saturating_add(1);
            if movie.settled_frames >= required_settled {
                movie.has_live_frame = true;
            } else {
                movie.epoch = None;
                if let Some(clock) = movie.fixed.as_mut() {
                    clock.acknowledge();
                }
                return Ok(());
            }
        } else {
            movie.settled_frames = 0;
            movie.epoch = None;
            if let Some(clock) = movie.fixed.as_mut() {
                clock.acknowledge();
            }
            return Ok(());
        }
    }
    let effective_slot = if movie.last_slot.is_none() {
        0
    } else if movie.fixed.is_some() {
        movie.last_slot.map_or(0, |last| last + 1)
    } else {
        slot
    };
    let missed = movie
        .last_slot
        .map_or(0, |last| effective_slot.saturating_sub(last + 1));
    let repeats = missed.min(3 * u64::from(movie.rate as u32));
    movie
        .encoder
        .lock()
        .map_err(|_| "The movie encoder lock was lost.".to_string())
        .and_then(|mut writer| {
            // Hold the last image across short stalls. Keep synchronous
            // regeneration from turning into a long freeze in the clip.
            for _ in 0..repeats {
                writer.write_frame(&movie.previous)?;
            }
            writer
                .frame_slots
                .extend(effective_slot - repeats..=effective_slot);
            writer.readback_slots.push(effective_slot);
            if writer.fixed {
                writer
                    .rgba_hashes
                    .push(blake3::hash(&data).to_hex().to_string());
            }
            if let Some(timing) = timing {
                let timing = timing.after(writer.frame_timing.last());
                writer.frame_timing.push(timing);
            }
            writer.write_frame(&data)
        })?;
    movie.last_slot = Some(effective_slot);
    if let Some(clock) = movie.fixed.as_mut() {
        clock.acknowledge();
    }
    movie.previous = data;
    Ok(())
}

fn unpad(data: &mut Vec<u8>, width: u32, height: u32) -> Result<(), String> {
    let row = width as usize * 4;
    let rows = height as usize;
    let row_pitch = RenderDevice::align_copy_bytes_per_row(row);
    if data.len() == row * rows {
        return Ok(());
    }
    if data.len() != row_pitch * rows {
        return Err(format!(
            "Unexpected movie readback size of {} bytes.",
            data.len()
        ));
    }
    for y in 1..rows {
        let src = y * row_pitch;
        data.copy_within(src..src + row, y * row);
    }
    data.truncate(row * rows);
    Ok(())
}

fn fail(exit: &mut MessageWriter<AppExit>, error: &str) {
    eprintln!("Movie capture failed. {error}");
    exit.write(AppExit::error());
}

impl MovieOutput {
    pub(crate) fn finish(self, publish: bool, action_clock: Option<&Path>) -> Result<(), String> {
        let mut encoder = self
            .0
            .lock()
            .map_err(|_| "The movie encoder lock was lost.".to_string())?;
        if publish {
            if let Err(err) = encoder.finish() {
                encoder.stop();
                return Err(err);
            }
            if let Some(path) = action_clock {
                if encoder.fixed {
                    // Hash the unpadded GPU pixels before FFmpeg's chroma conversion and interframe coding.
                    let receipt = serde_json::json!({"algorithm":"BLAKE3-256","format":"RGBA8","fps":encoder.rate as u32,
                        "gpuReadbackSlots":encoder.readback_slots,"frames":encoder.rgba_hashes});
                    let raw_path = path.with_extension("rgba-blake3.json");
                    fs::write(
                        &raw_path,
                        serde_json::to_vec(&receipt).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| format!("{}: {e}", raw_path.display()))?;
                }
                if !encoder.frame_timing.is_empty() {
                    let timing_path = path.with_extension("render-timing.json");
                    let timing = serde_json::json!({"version":1,"frames":encoder.frame_timing});
                    fs::write(
                        &timing_path,
                        serde_json::to_vec(&timing).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| format!("{}: {e}", timing_path.display()))?;
                }
                let cues: Vec<_> = encoder
                    .cues
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "sourceSample": c.onset,
                            "cue": format!("{:?}", c.spatial.sound.cue),
                            "enclosureBin": c.spatial.sound.enclosure,
                            "panHint": c.spatial.pan_hint,
                            "intensity": c.spatial.intensity,
                        })
                    })
                    .collect();
                let timeline = serde_json::json!({"rate":RATE,"channels":2,"fps":encoder.rate as u32,"frameSamples":encoder.rate.samples(),
                    "fixedClock":encoder.fixed,"gpuReadbackSlots":encoder.readback_slots,
                    "frameSlots":encoder.frame_slots,"cues":cues});
                let bytes = serde_json::to_vec(&timeline).map_err(|e| e.to_string())?;
                fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            Ok(())
        } else {
            encoder.stop();
            Ok(())
        }
    }
}

#[derive(Debug)]
struct AudioAudit {
    duration_s: f64,
    events_synthesized: usize,
    peak_linear: f64,
    peak_dbfs: f64,
    rms_left_dbfs: f64,
    rms_right_dbfs: f64,
    max_abs_sample: i32,
    clipped_samples: u64,
    zero_clipping_pass: bool,
}

impl AudioAudit {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "sample_rate_hz": RATE,
            "channels": 2,
            "duration_s": (self.duration_s * 1000.0).round() / 1000.0,
            "events_synthesized": self.events_synthesized,
            "peak_linear": (self.peak_linear * 100_000.0).round() / 100_000.0,
            "peak_dbfs": (self.peak_dbfs * 100.0).round() / 100.0,
            "rms_left_dbfs": (self.rms_left_dbfs * 100.0).round() / 100.0,
            "rms_right_dbfs": (self.rms_right_dbfs * 100.0).round() / 100.0,
            "max_abs_sample": self.max_abs_sample,
            "clipped_samples": self.clipped_samples,
            "zero_clipping": self.zero_clipping_pass,
            "zero_clipping_pass": self.zero_clipping_pass,
        })
    }
}

struct Encoder {
    rate: FrameRate,
    fixed: bool,
    capture_dir: Option<PathBuf>,
    readback_slots: Vec<u64>,
    rgba_hashes: Vec<String>,
    frame_timing: Vec<FrameTiming>,
    rgb24_scratch: Vec<u8>,
    staged: StagedOutput,
    child: Option<ProcessGuard>,
    frames: u64,
    frame_slots: Vec<u64>,
    cues: Vec<SpatialCue>,
    stereo_clips: Vec<StereoPcmClip>,
}

impl Encoder {
    fn start(
        path: &Path,
        capture_dir: Option<PathBuf>,
        width: u32,
        height: u32,
        rate: FrameRate,
        fixed: bool,
    ) -> Result<Self, String> {
        let staged = StagedOutput::new(path)?;
        let mut command = ffmpeg();
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-filter_threads",
                "1",
            ])
            .args(["-f", "rawvideo", "-pixel_format", "rgb24", "-video_size"])
            .arg(format!("{width}x{height}"))
            .arg("-framerate")
            .arg((rate as u32).to_string())
            .args([
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "15",
                "-threads",
                "4",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
                "-y",
            ])
            .arg(&staged.temp)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        let child = ProcessGuard::spawn("FFmpeg from PATH", &mut command)?;
        Ok(Self {
            rate,
            fixed,
            capture_dir,
            readback_slots: Vec::new(),
            rgba_hashes: Vec::new(),
            frame_timing: Vec::new(),
            rgb24_scratch: Vec::with_capacity(width as usize * height as usize * 3),
            staged,
            child: Some(child),
            frames: 0,
            frame_slots: Vec::new(),
            cues: Vec::new(),
            stereo_clips: Vec::new(),
        })
    }

    fn write_frame(&mut self, rgba: &[u8]) -> Result<(), String> {
        compact_rgba8_to_rgb24(rgba, &mut self.rgb24_scratch);
        let pipe = self
            .child
            .as_mut()
            .and_then(ProcessGuard::stdin_mut)
            .ok_or("FFmpeg's input pipe is closed.")?;
        pipe.write_all(&self.rgb24_scratch)
            .map_err(|error| format!("FFmpeg stopped accepting rendered frames. {error}"))?;
        self.frames += 1;
        Ok(())
    }

    fn write_audio_sidecars(
        &self,
        audit: &AudioAudit,
        synthesized_cues: &[SpatialCue],
    ) -> Result<(), String> {
        let duration_s = self.frames as f64 / f64::from(self.rate as u32);
        let events: Vec<SoundEventRecord> = synthesized_cues
            .iter()
            .map(cue_to_sound_event_record)
            .collect();
        // A voice has neither a floor surface nor a gait. Keep dialogue
        // separate so event importers never replay it as a prop impact.
        let dialogue: Vec<_> = self
            .stereo_clips
            .iter()
            .filter(|clip| clip.audible > 0)
            .map(|clip| {
                serde_json::json!({
                    "onset_samples": clip.onset,
                    "samples": clip.audible,
                    "world_pos": clip.world_pos,
                    "pan_hint": clip.pan_hint,
                    "enclosure_01": clip.enclosure_01,
                    "fundamental_hz": clip.fundamental_f0_hz,
                })
            })
            .collect();
        let sound_events_doc = serde_json::json!({
            "sample_rate_hz": RATE,
            "channels": 2,
            "fps": self.rate as u32,
            "duration_s": (duration_s * 1000.0).round() / 1000.0,
            "events": events,
            "dialogue": dialogue,
        });
        let sound_bytes =
            serde_json::to_vec_pretty(&sound_events_doc).map_err(|e| e.to_string())?;
        let audit_bytes = serde_json::to_vec_pretty(&audit.to_json()).map_err(|e| e.to_string())?;

        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(mp4_dir) = self
            .staged
            .destination
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
        {
            dirs.push(mp4_dir.to_path_buf());
        } else {
            dirs.push(PathBuf::from("."));
        }
        if let Some(cap_dir) = &self.capture_dir
            && !dirs.iter().any(|d| d == cap_dir)
        {
            dirs.push(cap_dir.clone());
        }
        for dir in dirs {
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
            let ev_path = dir.join("sound_events.json");
            fs::write(&ev_path, &sound_bytes).map_err(|e| format!("{}: {e}", ev_path.display()))?;
            let audit_path = dir.join("audio_audit.json");
            fs::write(&audit_path, &audit_bytes)
                .map_err(|e| format!("{}: {e}", audit_path.display()))?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        let timeout = self.rate.finalization_timeout(self.frames);
        let mut guard = match self.child.take() {
            Some(guard) => guard,
            None => {
                self.staged.cleanup();
                return Err("FFmpeg has already stopped.".into());
            }
        };
        let status = match guard.wait_timeout(timeout) {
            Ok(status) => status,
            Err(err) => {
                drop(guard);
                self.staged.cleanup();
                return Err(format!("Video finalization failed. {err}"));
            }
        };
        if !status.success() {
            self.staged.cleanup();
            return Err(format!("FFmpeg exited with {status}."));
        }
        if self.frames == 0 {
            self.staged.cleanup();
            return Err("No native frames were written into the movie.".into());
        }
        // Always mux a 48 kHz stereo ALAC audio track and emit sound_events.json + audio_audit.json.
        let (audit, synthesized_cues) = match self.publish_with_sound() {
            Ok(pair) => pair,
            Err(err) => {
                self.staged.cleanup();
                return Err(err);
            }
        };
        self.staged.cleanup();
        self.write_audio_sidecars(&audit, &synthesized_cues)?;
        eprintln!(
            "Recorded {} native frames at {} fps to {}.",
            self.frames,
            self.rate as u32,
            self.staged.destination.display()
        );
        Ok(())
    }

    fn effective_cues(&self) -> Vec<SpatialCue> {
        if !self.cues.is_empty() {
            return self.cues.clone();
        }
        // Stationary `--observe` / quiet establishing captures synthesize a continuous overlapping
        // Hann-windowed spatial stereo room-tone bed (1.4 s grains at 1.0 s stride) so the muxed
        // 48 kHz stereo ALAC track, `sound_events.json`, and `audio_audit.json` stay audible,
        // smooth, and 1:1 synchronized (zero `-120 dBFS` or `-55 dBFS` inaudible clips).
        let total_samples = self.frames.max(1) * self.rate.samples();
        let stride_samples = u64::from(RATE); // every 1.0 s (smooth 0.4 s Hann crossfade)
        let mut out = Vec::new();
        let mut onset = 0u64;
        let mut idx = 0usize;
        while onset < total_samples {
            let pan = if idx.is_multiple_of(2) {
                -0.22_f32
            } else {
                0.22_f32
            };
            let gain = 1.0_f32;
            let gl = gain * (0.5 * (1.0 - pan)).sqrt();
            let gr = gain * (0.5 * (1.0 + pan)).sqrt();
            out.push(SpatialCue {
                onset,
                spatial: SpatialSound {
                    sound: Sound::new(Cue::AmbientWind, Some(2.0)),
                    world_pos: [pan * 2.5, 1.4, -1.0],
                    pan_hint: pan,
                    intensity: 0.32,
                    gain_l: gl,
                    gain_r: gr,
                },
            });
            onset = onset.saturating_add(stride_samples);
            idx += 1;
        }
        out
    }

    fn publish_with_sound(&self) -> Result<(AudioAudit, Vec<SpatialCue>), String> {
        let staged = StagedOutput::new(&self.staged.destination)?;
        let effective = self.effective_cues();
        let mut command = ffmpeg();
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(&self.staged.temp)
            .args(["-f", "s16le", "-ar"])
            .arg(RATE.to_string())
            .args([
                "-ac",
                "2",
                "-i",
                "pipe:0",
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "copy",
                "-c:a",
                "alac",
                "-movflags",
                "+faststart",
                "-y",
            ])
            .arg(&staged.temp)
            .stdin(Stdio::piped());
        let mut guard = ProcessGuard::spawn("the audio mux", &mut command)?;
        let mut pipe = guard.take_stdin().ok_or("Audio mux has no input pipe")?;
        let result = mix_slots_stereo_with_clips(
            self.rate,
            &self.frame_slots,
            &effective,
            &self.stereo_clips,
            &mut pipe,
        );
        drop(pipe);
        let status = guard
            .wait_timeout(self.rate.finalization_timeout(self.frames))
            .map_err(|err| format!("Game sound finalization failed. {err}"))?;
        let (hash, audit) = result.map_err(|e| format!("Could not write the game sound. {e}"))?;
        if !status.success() {
            return Err("The game sound mux failed.".into());
        }
        staged.publish()?;
        let mut actions = std::collections::BTreeMap::new();
        for c in &effective {
            *actions.entry(c.spatial.sound).or_insert(0u64) += 1;
        }
        eprintln!(
            "Game sound: {} actions, {} stereo frames @ {RATE} Hz, peak={:.2} dBFS, clipped={}, PCM FNV-1a {hash:016x}. {actions:?}",
            effective.len(),
            self.frames * self.rate.samples(),
            audit.peak_dbfs,
            audit.clipped_samples,
        );
        Ok((audit, effective))
    }

    fn stop(&mut self) {
        if let Some(mut guard) = self.child.take() {
            guard.stop();
        }
        self.staged.cleanup();
    }
}

pub(super) struct ProcessGuard {
    label: &'static str,
    child: Option<Child>,
}

impl ProcessGuard {
    pub(super) fn spawn(label: &'static str, command: &mut Command) -> Result<Self, String> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let child = command
            .spawn()
            .map_err(|error| format!("Could not start {label}. {error}"))?;
        Ok(Self {
            label,
            child: Some(child),
        })
    }

    fn stdin_mut(&mut self) -> Option<&mut ChildStdin> {
        self.child.as_mut().and_then(|child| child.stdin.as_mut())
    }

    fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.as_mut().and_then(|child| child.stdin.take())
    }

    #[cfg(test)]
    fn id(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    pub(super) fn wait_timeout(&mut self, timeout: Duration) -> Result<ExitStatus, String> {
        let Some(mut child) = self.child.take() else {
            return Err(format!("{} has already stopped.", self.label));
        };
        // Close stdin before waiting so pipe-fed processes see EOF and cannot hang.
        drop(child.stdin.take());
        match wait_for_encoder(&mut child, timeout) {
            Ok(status) => Ok(status),
            Err(err) => {
                reap_child(child);
                Err(err)
            }
        }
    }

    #[cfg(test)]
    pub(super) fn run_capture(
        label: &'static str,
        command: &mut Command,
        timeout: Duration,
    ) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), String> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut guard = Self::spawn(label, command)?;
        let mut child = guard
            .child
            .take()
            .ok_or_else(|| format!("{} has already stopped.", label))?;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let stdout_reader = thread::spawn(move || read_pipe(stdout_pipe));
        let stderr_reader = thread::spawn(move || read_pipe(stderr_pipe));
        let status = match wait_for_encoder(&mut child, timeout) {
            Ok(status) => status,
            Err(err) => {
                reap_child(child);
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(err);
            }
        };
        let stdout = stdout_reader
            .join()
            .map_err(|_| format!("{label} stdout reader panicked."))?
            .map_err(|e| format!("Failed reading {label} stdout: {e}"))?;
        let stderr = stderr_reader
            .join()
            .map_err(|_| format!("{label} stderr reader panicked."))?
            .map_err(|e| format!("Failed reading {label} stderr: {e}"))?;
        Ok((status, stdout, stderr))
    }

    fn stop(&mut self) {
        if let Some(child) = self.child.take() {
            reap_child(child);
        }
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
fn read_pipe(pipe: Option<impl io::Read>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    if let Some(mut reader) = pipe {
        reader.read_to_end(&mut out)?;
    }
    Ok(out)
}

fn reap_child(mut child: Child) {
    drop(child.stdin.take());
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
    }
    let _ = wait_for_encoder(&mut child, Duration::from_secs(2));
}

fn cue_to_sound_event_record(c: &SpatialCue) -> SoundEventRecord {
    let (kind, footwear_class, surface) = match c.spatial.sound.cue {
        Cue::Wood(_) | Cue::Stairs => (
            SoundEventKind::Footstep,
            FootwearGaitClass::FlatDress,
            AcousticSurfaceKind::OakParquet,
        ),
        Cue::Paved(_) | Cue::Ceramic(_) | Cue::ClinicalStep(_) => (
            SoundEventKind::Footstep,
            FootwearGaitClass::MidHeel,
            AcousticSurfaceKind::ParisianFlagstone,
        ),
        Cue::Earth(_) | Cue::Gravel(_) => (
            SoundEventKind::Footstep,
            FootwearGaitClass::BootAnkle,
            AcousticSurfaceKind::AlpineScree,
        ),
        Cue::Metal(_) | Cue::MetalStairs => (
            SoundEventKind::Footstep,
            FootwearGaitClass::BootHeavy,
            AcousticSurfaceKind::GraniteCobble,
        ),
        Cue::Carpet(_) => (
            SoundEventKind::Footstep,
            FootwearGaitClass::SneakerAthletic,
            AcousticSurfaceKind::OakParquet,
        ),
        Cue::Open
        | Cue::Close
        | Cue::ShuttleDoor { .. }
        | Cue::RailDoor { .. }
        | Cue::LoadingShutter { .. }
        | Cue::KilnDoor => (
            SoundEventKind::DoorLatch,
            FootwearGaitClass::FlatDress,
            AcousticSurfaceKind::CastleLimestone,
        ),
        Cue::AirportShuttleRoll
        | Cue::RailRoll
        | Cue::TelevisionOn
        | Cue::TelevisionOff
        | Cue::TelevisionTune
        | Cue::Broadcast(..)
        | Cue::AmbientWind
        | Cue::AmbientDawnBirds
        | Cue::AmbientNightCrickets
        | Cue::AmbientRain { .. }
        | Cue::AdaptiveMusicBed { .. } => (
            SoundEventKind::AmbientBed,
            FootwearGaitClass::FlatDress,
            AcousticSurfaceKind::OakParquet,
        ),
        _ => (
            SoundEventKind::PropImpact,
            FootwearGaitClass::FlatDress,
            AcousticSurfaceKind::OakParquet,
        ),
    };
    let (resonant_hz, decay_rate, _) = footwear_surface_acoustic_timbre(footwear_class, surface);
    SoundEventRecord {
        time_s: ((c.onset as f64 / f64::from(RATE) * 10_000.0).round() / 10_000.0) as f32,
        kind,
        world_pos: c.spatial.world_pos,
        pan_hint: c.spatial.pan_hint.clamp(-1.0, 1.0),
        footwear_class,
        surface,
        enclosure_01: (f32::from(c.spatial.sound.enclosure) / 4.0).clamp(0.0, 1.0),
        intensity: c.spatial.intensity.clamp(0.0, 1.0),
        resonant_hz,
        decay_rate,
    }
}

fn ffmpeg() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("ffmpeg");
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    {
        Command::new("ffmpeg")
    }
}

fn is_ambient_bed_cue(cue: Cue) -> bool {
    matches!(
        cue,
        Cue::AmbientWind
            | Cue::AmbientRain { .. }
            | Cue::AmbientDawnBirds
            | Cue::AmbientNightCrickets
            | Cue::AdaptiveMusicBed { .. }
    )
}

fn mix_slot_into(
    slot: u64,
    frame_samples: u64,
    cues: &[SpatialCue],
    stereo_clips: &[StereoPcmClip],
    oldest: &mut usize,
    left: &mut [f32],
    right: &mut [f32],
) {
    let start = slot * frame_samples;
    while *oldest < cues.len()
        && cues[*oldest].onset + cues[*oldest].spatial.sound.samples().len() as u64 <= start
    {
        *oldest += 1;
    }
    left.fill(0.0);
    right.fill(0.0);
    for &entry in cues[*oldest..]
        .iter()
        .take_while(|c| c.onset < start + frame_samples)
    {
        let source = entry
            .spatial
            .sound
            .samples()
            .iter()
            .skip(start.saturating_sub(entry.onset) as usize);
        let skip_out = entry.onset.saturating_sub(start) as usize;
        let [gl, gr] = entry.spatial.channel_gains();
        for ((out_l, out_r), &input) in left[skip_out..]
            .iter_mut()
            .zip(right[skip_out..].iter_mut())
            .zip(source)
        {
            let v = f32::from(input) / 32768.0;
            *out_l += v * gl;
            *out_r += v * gr;
        }
    }
    for clip in stereo_clips {
        let available = clip.samples_l.len().min(clip.samples_r.len());
        let len = clip.audible.min(available);
        if clip.onset + len as u64 <= start || clip.onset >= start + frame_samples {
            continue;
        }
        let skip_in = start.saturating_sub(clip.onset) as usize;
        let skip_out = clip.onset.saturating_sub(start) as usize;
        for (i, (out_l, out_r)) in
            (skip_in..len).zip(left[skip_out..].iter_mut().zip(&mut right[skip_out..]))
        {
            // Fade the last 6 ms only for an interrupted reply. The normal
            // release and reverb are already part of the synthesised clip.
            let envelope = if len < available {
                ((len - i - 1) as f32 / 288.).min(1.)
            } else {
                1.
            };
            let gain = 0.88 * envelope / 32768.;
            *out_l += f32::from(clip.samples_l[i]) * gain;
            *out_r += f32::from(clip.samples_r[i]) * gain;
        }
    }
}

#[cfg(test)]
fn mix_slots_stereo(
    rate: FrameRate,
    slots: &[u64],
    cues: &[SpatialCue],
    target: &mut impl Write,
) -> io::Result<(u64, AudioAudit)> {
    mix_slots_stereo_with_clips(rate, slots, cues, &[], target)
}

// Read the same source-clock interval as each video frame. Uses a two-pass broadcast gain-staging
// stage (ambient beds normalized to -9.0 dBFS peak, action/foley/voice tracks to -6.0 dBFS peak)
// feeding a soft-clip tanh limiter (ceiling -1.5 dBFS, strictly <= -0.5 dBFS with 0 clipped samples).
fn mix_slots_stereo_with_clips(
    rate: FrameRate,
    slots: &[u64],
    cues: &[SpatialCue],
    stereo_clips: &[StereoPcmClip],
    target: &mut impl Write,
) -> io::Result<(u64, AudioAudit)> {
    const CEILING_DBFS: f32 = -1.5;
    const TARGET_ACTION_PEAK_DBFS: f32 = -6.0;
    const TARGET_AMBIENT_PEAK_DBFS: f32 = -9.0;
    const MIN_MAKEUP_GAIN: f32 = 0.25;
    const MAX_MAKEUP_GAIN: f32 = 256.0;
    const SILENCE_THRESHOLD: f32 = 1e-6;

    let ceiling = 10_f32.powf(CEILING_DBFS / 20.0); // ~0.8414, strictly <= -0.5 dBFS even as raw -> +inf
    let frame_samples = rate.samples();
    let n = frame_samples as usize;
    let mut left = vec![0.0_f32; n];
    let mut right = vec![0.0_f32; n];

    // Pass 1: measure true linear peak across all slots so gain staging is frame-rate invariant.
    let mut raw_peak = 0.0_f32;
    let mut oldest = 0usize;
    for &slot in slots {
        mix_slot_into(
            slot,
            frame_samples,
            cues,
            stereo_clips,
            &mut oldest,
            &mut left,
            &mut right,
        );
        for (&l, &r) in left.iter().zip(right.iter()) {
            raw_peak = raw_peak.max(l.abs()).max(r.abs());
        }
    }

    let ambient_only = stereo_clips.is_empty()
        && !cues.is_empty()
        && cues.iter().all(|c| is_ambient_bed_cue(c.spatial.sound.cue));
    let target_dbfs = if ambient_only {
        TARGET_AMBIENT_PEAK_DBFS
    } else {
        TARGET_ACTION_PEAK_DBFS
    };
    let target_linear = 10_f32.powf(target_dbfs / 20.0);
    let target_pre_tanh = (target_linear / ceiling).clamp(0.0, 0.999).atanh();
    let makeup_gain = if raw_peak > SILENCE_THRESHOLD {
        (target_pre_tanh / raw_peak).clamp(MIN_MAKEUP_GAIN, MAX_MAKEUP_GAIN)
    } else {
        1.0
    };

    // Pass 2: apply gain staging + soft-clip tanh limiter and stream interleaved s16le stereo PCM.
    let mut hash = 0xcbf29ce484222325u64;
    let mut oldest = 0usize;
    let mut buffer = Vec::with_capacity(n * 4);

    let mut max_abs_linear = 0.0_f64;
    let mut sum_sq_l = 0.0_f64;
    let mut sum_sq_r = 0.0_f64;
    let mut total_samples = 0_u64;
    let mut max_abs_sample = 0_i32;
    let mut clipped_samples = 0_u64;

    for &slot in slots {
        mix_slot_into(
            slot,
            frame_samples,
            cues,
            stereo_clips,
            &mut oldest,
            &mut left,
            &mut right,
        );
        buffer.clear();
        for (&raw_l, &raw_r) in left.iter().zip(right.iter()) {
            let lim_l = (raw_l * makeup_gain).tanh() * ceiling;
            let lim_r = (raw_r * makeup_gain).tanh() * ceiling;
            let s_l = (lim_l * 32767.0).round().clamp(-32766.0, 32766.0) as i16;
            let s_r = (lim_r * 32767.0).round().clamp(-32766.0, 32766.0) as i16;
            let abs_l = i32::from(s_l).abs();
            let abs_r = i32::from(s_r).abs();
            max_abs_sample = max_abs_sample.max(abs_l).max(abs_r);
            if abs_l >= 32767 || abs_r >= 32767 {
                clipped_samples += 1;
            }
            let fl = f64::from(s_l) / 32767.0;
            let fr = f64::from(s_r) / 32767.0;
            max_abs_linear = max_abs_linear.max(fl.abs()).max(fr.abs());
            sum_sq_l += fl * fl;
            sum_sq_r += fr * fr;
            total_samples += 1;
            buffer.extend(s_l.to_le_bytes());
            buffer.extend(s_r.to_le_bytes());
        }
        for &byte in &buffer {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        target.write_all(&buffer)?;
    }
    let denom = total_samples.max(1) as f64;
    let rms_l = (sum_sq_l / denom).sqrt();
    let rms_r = (sum_sq_r / denom).sqrt();
    let peak_dbfs = if max_abs_linear > 1e-9 {
        20.0 * max_abs_linear.log10()
    } else {
        -120.0
    };
    let rms_left_dbfs = if rms_l > 1e-9 {
        20.0 * rms_l.log10()
    } else {
        -120.0
    };
    let rms_right_dbfs = if rms_r > 1e-9 {
        20.0 * rms_r.log10()
    } else {
        -120.0
    };
    let audit = AudioAudit {
        duration_s: total_samples as f64 / f64::from(RATE),
        events_synthesized: cues.len() + stereo_clips.len(),
        peak_linear: max_abs_linear,
        peak_dbfs,
        rms_left_dbfs,
        rms_right_dbfs,
        max_abs_sample,
        clipped_samples,
        zero_clipping_pass: clipped_samples == 0 && max_abs_sample < 32767 && peak_dbfs <= -0.5,
    };
    Ok((hash, audit))
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wait_for_encoder(child: &mut Child, timeout: Duration) -> Result<ExitStatus, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("Could not check FFmpeg exit. {error}"))?
        {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "FFmpeg did not finish within {} seconds.",
                timeout.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(15));
    }
}

struct StagedOutput {
    destination: PathBuf,
    temp: PathBuf,
}

impl StagedOutput {
    fn new(path: &Path) -> Result<Self, String> {
        if !path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
        {
            return Err("The recording path must end in .mp4.".into());
        }
        match fs::symlink_metadata(path) {
            Ok(_) => return Err(format!("A recording already exists at {}.", path.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Cannot check {}. {error}", path.display())),
        }
        let parent = path
            .parent()
            .filter(|directory| !directory.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}. {error}", parent.display()))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let temp = parent.join(format!(".movie-{}-{stamp}.partial.mp4", std::process::id()));
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| {
                format!("Cannot stage a recording in {}. {error}", parent.display())
            })?;
        Ok(Self {
            destination: path.to_owned(),
            temp,
        })
    }

    fn publish(&self) -> Result<(), String> {
        // A same-directory hard link publishes the completed file without
        // replacing the named destination, even if another writer won a race.
        fs::hard_link(&self.temp, &self.destination).map_err(|error| {
            format!(
                "Could not publish the finished movie at {}. {error}",
                self.destination.display(),
            )
        })
    }

    /// Remove the staged `.partial.mp4` file immediately (retrying briefly on Windows in case
    /// a freshly reaped FFmpeg handle takes a few milliseconds to close).
    fn cleanup(&self) {
        for attempt in 0..4 {
            match fs::remove_file(&self.temp) {
                Ok(()) => return,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return,
                Err(_) if attempt < 3 => thread::sleep(Duration::from_millis(15)),
                Err(_) => return,
            }
        }
    }
}

impl Drop for StagedOutput {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[cfg(test)]
#[path = "native_movie/codec_test.rs"]
mod codec_test;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finalization_allows_for_the_recorded_duration() {
        assert_eq!(
            FrameRate::Fps15.finalization_timeout(0),
            Duration::from_secs(20)
        );
        assert_eq!(
            FrameRate::Fps15.finalization_timeout(16),
            Duration::from_secs(22)
        );
        assert_eq!(
            FrameRate::Fps30.finalization_timeout(1800),
            Duration::from_secs(80)
        );
        assert_eq!(
            FrameRate::Fps15.finalization_timeout(3600),
            Duration::from_secs(180)
        );
    }

    #[test]
    fn audio_respects_subframe_end_of_interrupted_dialogue() {
        let clip = StereoPcmClip {
            onset: 7,
            audible: 510,
            samples_l: vec![15000; 600].into(),
            samples_r: vec![-5000; 600].into(),
            world_pos: [1., 0., 0.],
            pan_hint: 0.25,
            enclosure_01: 0.4,
            fundamental_f0_hz: 171.,
        };
        let mut left = [0.; 512];
        let mut right = [0.; 512];
        let mut oldest = 0;
        mix_slot_into(
            0,
            512,
            &[],
            std::slice::from_ref(&clip),
            &mut oldest,
            &mut left,
            &mut right,
        );
        assert_eq!(left[6], 0.);
        assert!(left[7] > 0.4 && right[7] < -0.13);
        assert!(left[511] > 0. && left[511] < 0.01);
        mix_slot_into(1, 512, &[], &[clip], &mut oldest, &mut left, &mut right);
        assert!(left[0] > 0.);
        assert!(left[4..].iter().chain(&right[4..]).all(|v| *v == 0.));
    }

    #[test]
    fn audio_respects_subframe_onsets_and_skipped_video_intervals() {
        use super::super::footfall_audio::Cue;
        let mut pcm = Vec::new();
        let centered = |sound: Sound| SpatialSound {
            sound,
            world_pos: [0.0, 0.0, 0.0],
            pan_hint: 0.0,
            intensity: 1.0,
            gain_l: std::f32::consts::FRAC_1_SQRT_2,
            gain_r: std::f32::consts::FRAC_1_SQRT_2,
        };
        let (_, audit) = mix_slots_stereo(
            FrameRate::Fps15,
            &[0, 1, 25],
            &[
                SpatialCue {
                    onset: 37,
                    spatial: centered(Sound::new(Cue::Wood(true), None)),
                },
                SpatialCue {
                    onset: 16_000,
                    spatial: centered(Sound::new(Cue::Close, None)),
                },
                SpatialCue {
                    onset: 25 * FrameRate::Fps15.samples() + 117,
                    spatial: centered(Sound::new(Cue::Open, None)),
                },
            ],
            &mut pcm,
        )
        .unwrap();
        assert!(audit.zero_clipping_pass);
        assert_eq!(audit.clipped_samples, 0);
        assert!(audit.max_abs_sample < 32767);
        assert!(audit.peak_dbfs <= -0.5);
        let samples = pcm
            .chunks_exact(2)
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .collect::<Vec<_>>();
        // Stereo interleaved: 2 i16s per sample frame.
        assert_eq!(&samples[..37 * 2], &[0; 37 * 2]);
        let frame_samps = FrameRate::Fps15.samples() as usize;
        assert_eq!(
            &samples[frame_samps * 4..frame_samps * 4 + 117 * 2],
            &[0; 117 * 2]
        );
        assert!(samples[37 * 2..frame_samps * 4].iter().any(|&v| v != 0));
        assert_ne!(Cue::Wood(true).samples(), Cue::Wood(false).samples());
    }

    #[test]
    fn halves_audio_frames_without_changing_the_mixed_second() {
        use super::super::footfall_audio::Cue;
        let centered = |onset: u64, sound: Sound| SpatialCue {
            onset,
            spatial: SpatialSound {
                sound,
                world_pos: [0.0, 0.0, 0.0],
                pan_hint: 0.0,
                intensity: 1.0,
                gain_l: std::f32::consts::FRAC_1_SQRT_2,
                gain_r: std::f32::consts::FRAC_1_SQRT_2,
            },
        };
        let cues = [
            centered(1599, Sound::new(Cue::Open, None)),
            centered(3203, Sound::new(Cue::Close, None)),
        ];
        let mut slow = Vec::new();
        let mut fast = Vec::new();
        let (a, audit_a) = mix_slots_stereo(
            FrameRate::Fps15,
            &(0..15).collect::<Vec<_>>(),
            &cues,
            &mut slow,
        )
        .unwrap();
        let (b, audit_b) = mix_slots_stereo(
            FrameRate::Fps30,
            &(0..30).collect::<Vec<_>>(),
            &cues,
            &mut fast,
        )
        .unwrap();
        assert_eq!(RATE, 48_000);
        assert_eq!(fast.len(), RATE as usize * 4);
        assert_eq!(a, b);
        assert_eq!(slow, fast);
        assert_eq!(FrameRate::Fps30.samples(), 1_600);
        assert!(audit_a.zero_clipping_pass && audit_b.zero_clipping_pass);
        assert!("60".parse::<FrameRate>().is_err());
    }

    #[test]
    fn avx2_rgba_to_rgb24_compactor_passes_13_odd_tail_sizes_and_preserves_pre_hash() {
        // 13 distinct pixel counts covering empty, sub-12 scalar, 12-edge, odd tails, and full-frame sizes.
        let sizes: [usize; 13] = [0, 1, 2, 3, 7, 8, 9, 11, 12, 13, 19, 25, 1023];
        for (case_idx, &num_pixels) in sizes.iter().enumerate() {
            let mut rgba = vec![0u8; num_pixels * 4];
            for p in 0..num_pixels {
                let base = p * 4;
                rgba[base] = ((p * 17 + case_idx * 3) & 0xff) as u8;
                rgba[base + 1] = ((p * 31 + 11) & 0xff) as u8;
                rgba[base + 2] = ((p * 53 + 29) & 0xff) as u8;
                rgba[base + 3] = 255;
            }
            let pre_hash = blake3::hash(&rgba);
            let mut expected = vec![0u8; num_pixels * 3];
            compact_rgba8_to_rgb24_scalar(&rgba, &mut expected);
            let mut actual = Vec::new();
            compact_rgba8_to_rgb24(&rgba, &mut actual);
            assert_eq!(
                actual, expected,
                "odd-tail RGBA8->RGB24 mismatch at num_pixels={num_pixels}"
            );
            if num_pixels > 0 {
                let post_hash = blake3::hash(&actual);
                assert_ne!(
                    pre_hash, post_hash,
                    "pre-compaction RGBA8 hash must be computed before RGB24 compaction"
                );
            }
        }
        #[cfg(all(target_arch = "x86_64", has_avx2_asm))]
        unsafe {
            assert_eq!(whiteout_avx2_version(), 20261214);
        }
    }

    #[test]
    fn completed_readbacks_keep_their_sample_order() {
        let mut pending: VecDeque<_> = (0..3)
            .map(|slot| Request {
                slot,
                data: None,
                trace: None,
                entity: Entity::PLACEHOLDER,
                issued: Duration::ZERO,
                polls: 0,
            })
            .collect();
        pending[1].data = Some(vec![1]);
        assert!(take_ready_frame(&mut pending).is_none());
        pending[0].data = Some(vec![0]);
        let (slot, pixels, trace) = take_ready_frame(&mut pending).unwrap();
        assert_eq!((slot, pixels), (0, vec![0]));
        assert!(trace.is_none());
        let (slot, pixels, trace) = take_ready_frame(&mut pending).unwrap();
        assert_eq!((slot, pixels), (1, vec![1]));
        assert!(trace.is_none());
        assert!(take_ready_frame(&mut pending).is_none());
    }

    #[test]
    fn unpadding_preserves_texel_order_across_rows() {
        let pitch = RenderDevice::align_copy_bytes_per_row(8);
        let mut frame = vec![0; pitch * 2];
        frame[..8].fill(5);
        frame[pitch..pitch + 8].fill(6);
        unpad(&mut frame, 2, 2).unwrap();
        assert_eq!(frame, [5; 8].into_iter().chain([6; 8]).collect::<Vec<_>>());
        frame.push(0);
        assert!(unpad(&mut frame, 2, 2).is_err());
    }

    #[test]
    fn scheduling_resamples_by_elapsed_time() {
        assert_eq!(FrameRate::Fps15.slot(Duration::ZERO), 0);
        assert_eq!(FrameRate::Fps15.slot(Duration::from_millis(267)), 4);
        assert_eq!(FrameRate::Fps30.slot(Duration::from_millis(267)), 8);
        assert_eq!(FrameRate::Fps15.slot(Duration::from_secs(3)), 45);
        assert_eq!(FrameRate::Fps30.slot(Duration::from_secs(3)), 90);
    }

    #[test]
    fn a_long_synchronous_reload_is_not_a_gpu_timeout() {
        let mut request = Request {
            data: None,
            trace: None,
            entity: Entity::PLACEHOLDER,
            issued: Duration::from_secs(1),
            slot: 0,
            polls: 2,
        };
        assert!(!request.timed_out(Duration::from_secs(12)));
        request.polls = MIN_GPU_POLLS;
        assert!(!request.timed_out(Duration::from_secs(4)));
        assert!(request.timed_out(Duration::from_secs(12)));
    }

    fn long_sleep_command() -> Command {
        #[cfg(windows)]
        {
            let mut cmd = Command::new("ping");
            cmd.args(["-n", "30", "127.0.0.1"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd
        }
        #[cfg(not(windows))]
        {
            let mut cmd = Command::new("sleep");
            cmd.arg("30")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd
        }
    }

    fn stdin_eof_command() -> Command {
        #[cfg(windows)]
        {
            let mut cmd = Command::new("sort");
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd
        }
        #[cfg(not(windows))]
        {
            let mut cmd = Command::new("cat");
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd
        }
    }

    #[cfg(windows)]
    fn process_is_alive(pid: u32) -> bool {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        if let Ok((_, stdout, _)) =
            ProcessGuard::run_capture("tasklist", &mut cmd, Duration::from_secs(5))
        {
            let text = String::from_utf8_lossy(&stdout);
            text.contains(&pid.to_string())
        } else {
            false
        }
    }

    #[test]
    fn process_guard_closes_stdin_before_wait_timeout() {
        let mut cmd = stdin_eof_command();
        let mut guard = ProcessGuard::spawn("stdin-eof", &mut cmd).unwrap();
        if let Some(pipe) = guard.stdin_mut() {
            pipe.write_all(b"line\n").unwrap();
        }
        let status = guard.wait_timeout(Duration::from_secs(5)).unwrap();
        assert!(status.success());
    }

    #[test]
    fn process_guard_kills_and_reaps_on_timeout_and_drop() {
        let mut cmd = long_sleep_command();
        let mut guard = ProcessGuard::spawn("sleep-timeout", &mut cmd).unwrap();
        let pid_timeout = guard.id().unwrap();
        let started = Instant::now();
        let err = guard.wait_timeout(Duration::from_millis(80)).unwrap_err();
        assert!(err.contains("did not finish"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5));
        #[cfg(windows)]
        assert!(!process_is_alive(pid_timeout));

        let pid_drop = {
            let mut cmd = long_sleep_command();
            let guard = ProcessGuard::spawn("sleep-drop", &mut cmd).unwrap();
            guard.id().unwrap()
        };
        #[cfg(windows)]
        assert!(!process_is_alive(pid_drop));
        let _ = pid_drop;
        let _ = pid_timeout;
    }

    #[test]
    fn stereo_limiter_keeps_extreme_multi_source_peaks_under_minus_half_dbfs_with_zero_clipping() {
        let mut loud = Vec::new();
        let slots: Vec<u64> = (0..15).collect();
        let cues: Vec<SpatialCue> = (0..12)
            .map(|i| SpatialCue {
                onset: 4_800,
                spatial: SpatialSound {
                    sound: Sound::new(Cue::Open, Some(4.0)),
                    world_pos: [i as f32 * 0.1, 0.0, 0.0],
                    pan_hint: 0.0,
                    intensity: 1.0,
                    gain_l: 1.0,
                    gain_r: 1.0,
                },
            })
            .collect();
        let (_, audit) = mix_slots_stereo(FrameRate::Fps15, &slots, &cues, &mut loud)
            .expect("mix extreme stereo cues");
        assert!(audit.zero_clipping_pass, "audit failed: {audit:?}");
        assert_eq!(audit.clipped_samples, 0);
        assert!(audit.max_abs_sample < 32767);
        assert!(audit.peak_dbfs <= -0.5, "peak_dbfs={}", audit.peak_dbfs);
    }

    #[test]
    fn gain_staging_normalizes_ambient_and_action_captures_into_audible_range_without_clipping() {
        let slots: Vec<u64> = (0..60).collect(); // 2.0 s @ 30 fps
        let ambient_cues = [
            SpatialCue {
                onset: 0,
                spatial: SpatialSound {
                    sound: Sound::new(Cue::AmbientWind, Some(2.0)),
                    world_pos: [-0.55, 1.4, -1.0],
                    pan_hint: -0.22,
                    intensity: 0.32,
                    gain_l: (0.5 * 1.22_f32).sqrt(),
                    gain_r: (0.5 * 0.78_f32).sqrt(),
                },
            },
            SpatialCue {
                onset: u64::from(RATE),
                spatial: SpatialSound {
                    sound: Sound::new(Cue::AmbientWind, Some(2.0)),
                    world_pos: [0.55, 1.4, -1.0],
                    pan_hint: 0.22,
                    intensity: 0.32,
                    gain_l: (0.5 * 0.78_f32).sqrt(),
                    gain_r: (0.5 * 1.22_f32).sqrt(),
                },
            },
        ];
        let mut amb_pcm = Vec::new();
        let (_, amb_audit) =
            mix_slots_stereo(FrameRate::Fps30, &slots, &ambient_cues, &mut amb_pcm)
                .expect("mix ambient bed");
        assert!(amb_audit.zero_clipping_pass, "ambient audit: {amb_audit:?}");
        assert_eq!(amb_audit.clipped_samples, 0);
        assert!(
            (-12.0..=-3.0).contains(&amb_audit.peak_dbfs),
            "ambient peak_dbfs={} outside [-12, -3]",
            amb_audit.peak_dbfs
        );
        assert!(
            amb_audit.max_abs_sample >= 8_000 && amb_audit.max_abs_sample < 32_767,
            "ambient max_abs_sample={}",
            amb_audit.max_abs_sample
        );

        let dawn_cues = [SpatialCue {
            onset: 0,
            spatial: SpatialSound {
                sound: Sound::new(Cue::AmbientDawnBirds, None),
                world_pos: [0.0, 1.5, 0.0],
                pan_hint: 0.0,
                intensity: 1.0,
                gain_l: std::f32::consts::FRAC_1_SQRT_2,
                gain_r: std::f32::consts::FRAC_1_SQRT_2,
            },
        }];
        let mut dawn_pcm = Vec::new();
        let (_, dawn_audit) = mix_slots_stereo(FrameRate::Fps30, &slots, &dawn_cues, &mut dawn_pcm)
            .expect("mix dawn birds");
        assert!(dawn_audit.zero_clipping_pass);
        assert!(
            (-12.0..=-3.0).contains(&dawn_audit.peak_dbfs),
            "dawn peak_dbfs={}",
            dawn_audit.peak_dbfs
        );

        let action_cues = [SpatialCue {
            onset: 1_200,
            spatial: SpatialSound {
                sound: Sound::new(Cue::Wood(true), Some(0.5)),
                world_pos: [0.2, 0.0, 0.0],
                pan_hint: 0.1,
                intensity: 0.8,
                gain_l: 0.65,
                gain_r: 0.72,
            },
        }];
        let mut act_pcm = Vec::new();
        let (_, act_audit) = mix_slots_stereo(FrameRate::Fps30, &slots, &action_cues, &mut act_pcm)
            .expect("mix action cue");
        assert!(act_audit.zero_clipping_pass);
        assert!(
            (-12.0..=-3.0).contains(&act_audit.peak_dbfs),
            "action peak_dbfs={}",
            act_audit.peak_dbfs
        );

        let mut silent_pcm = Vec::new();
        let (_, silent_audit) =
            mix_slots_stereo(FrameRate::Fps30, &slots, &[], &mut silent_pcm).expect("mix silence");
        assert!(silent_audit.zero_clipping_pass);
        assert_eq!(silent_audit.max_abs_sample, 0);
    }

    #[test]
    fn settled_scene_frame_rejects_black_viewport_behind_bright_hud_and_flat_clear_color() {
        let (w, h) = (320u32, 200u32);

        // 1. Pitch-black 3D viewport with bright HUD text/cards along top, left, right, and bottom
        // margins (reproducing `#167` `rec2_drive_t02s.png`): MUST BE REJECTED.
        let mut hud_only = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let in_hud_margin = !(32..170).contains(&y) || !(72..248).contains(&x);
                let base = ((y * w + x) * 4) as usize;
                if in_hud_margin {
                    hud_only[base] = 220;
                    hud_only[base + 1] = 210;
                    hud_only[base + 2] = 185;
                }
                hud_only[base + 3] = 255;
            }
        }
        assert!(
            !is_settled_scene_frame(&hud_only, w, h),
            "pitch-black 3D viewport behind bright HUD must not pass settled-frame check"
        );

        // 2. Uniform flat ClearColor teal frame: MUST BE REJECTED (`span < 18`).
        let mut flat_clear = vec![0u8; (w * h * 4) as usize];
        for px in flat_clear.chunks_exact_mut(4) {
            px.copy_from_slice(&[34, 62, 62, 255]);
        }
        assert!(
            !is_settled_scene_frame(&flat_clear, w, h),
            "uniform flat ClearColor buffer must not pass settled-frame check"
        );

        // 3. Lit 3D scene with textured variation across the interior viewport: MUST PASS.
        let mut live_scene = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let base = ((y * w + x) * 4) as usize;
                let r = (45 + ((x * 3 + y) % 90)) as u8;
                let g = (55 + ((x + y * 2) % 85)) as u8;
                let b = (40 + ((x + y) % 60)) as u8;
                live_scene[base..base + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
        assert!(
            is_settled_scene_frame(&live_scene, w, h),
            "lit 3D scene viewport should pass settled-frame check"
        );
    }

    #[test]
    fn staged_output_cleanup_removes_partial_mp4_on_drop() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let target = std::env::temp_dir().join(format!("survival-lab-partial-test-{stamp}.mp4"));
        let temp_path = {
            let staged = StagedOutput::new(&target).expect("stage output");
            assert!(
                staged.temp.exists(),
                "staged .partial.mp4 should be created"
            );
            staged.temp.clone()
        };
        assert!(
            !temp_path.exists(),
            "dropping StagedOutput without publishing must delete {}",
            temp_path.display()
        );
    }
}
