//! In-game MP4 capture from the native offscreen camera target.

use super::footfall_audio::{RATE, Sound};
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
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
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
const GPU_TIMEOUT: Duration = Duration::from_secs(4);
const MIN_GPU_POLLS: u16 = 120;

#[derive(Resource)]
pub(crate) struct MovieCapture {
    rate: FrameRate,
    fixed: Option<fixed::CaptureClock>,
    target: Option<Handle<Image>>,
    width: u32,
    height: u32,
    epoch: Option<Duration>,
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
    fn timed_out(&self, now: Duration) -> bool {
        // A save reload can rebuild the region without advancing the render
        // schedule. Only give up after both wall time and render opportunities.
        self.polls >= MIN_GPU_POLLS && now.saturating_sub(self.issued) >= GPU_TIMEOUT
    }
}

impl MovieCapture {
    pub(crate) fn sound(&self, now: Duration, cue: Sound) {
        let offset = if self.fixed.is_some() {
            Some(self.last_slot.map_or(0, |s| s + 1) * self.rate.samples())
        } else {
            self.epoch.map(|epoch| {
                (now.saturating_sub(epoch).as_nanos() * u128::from(RATE) / 1_000_000_000) as u64
            })
        };
        if let Some(offset) = offset {
            self.encoder
                .lock()
                .expect("movie encoder")
                .cues
                .push((offset, cue));
        }
    }

    pub(crate) fn start(
        path: &Path,
        width: u32,
        height: u32,
        fixed: bool,
        rate: FrameRate,
    ) -> Result<(Self, MovieOutput), String> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err("An MP4 capture needs positive even dimensions.".into());
        }
        let encoder = Arc::new(Mutex::new(Encoder::start(
            path, width, height, rate, fixed,
        )?));
        let capture = Self {
            rate,
            fixed: fixed.then(fixed::CaptureClock::default),
            target: None,
            width,
            height,
            epoch: None,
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
    mut movie: ResMut<MovieCapture>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed();
    if movie.fixed.is_none() && now < WARMUP {
        return;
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
    if let Some(request) = movie.pending.front_mut() {
        request.polls = request.polls.saturating_add(1);
        if request.timed_out(now) {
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

/// Reject solid-black startup buffers and uniform flat `ClearColor` sky frames captured before
/// world chunks & lighting settle so live `--record` clips begin directly on crisp rendered frames.
fn is_settled_scene_frame(rgba: &[u8]) -> bool {
    let pixels = rgba.len() / 4;
    if pixels < 64 {
        return true;
    }
    let stride = (pixels / 512).max(1);
    let (mut min_r, mut max_r) = (255u8, 0u8);
    let (mut min_g, mut max_g) = (255u8, 0u8);
    let (mut min_b, mut max_b) = (255u8, 0u8);
    let mut max_luma = 0u16;
    for i in (0..pixels).step_by(stride) {
        let base = i * 4;
        let (r, g, b) = (rgba[base], rgba[base + 1], rgba[base + 2]);
        min_r = min_r.min(r);
        max_r = max_r.max(r);
        min_g = min_g.min(g);
        max_g = max_g.max(g);
        min_b = min_b.min(b);
        max_b = max_b.max(b);
        let luma = (u16::from(r) * 54 + u16::from(g) * 183 + u16::from(b) * 19) >> 8;
        max_luma = max_luma.max(luma);
    }
    let span = (max_r.saturating_sub(min_r))
        .max(max_g.saturating_sub(min_g))
        .max(max_b.saturating_sub(min_b));
    max_luma >= 12 && span >= 18
}

fn write_readback(
    movie: &mut MovieCapture,
    slot: u64,
    data: Vec<u8>,
    timing: Option<FrameTiming>,
) -> Result<(), String> {
    if !movie.has_live_frame {
        let required_settled = if movie.fixed.is_some() { 2 } else { 6 };
        if is_settled_scene_frame(&data) {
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
            encoder.finish()?;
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
                let cues: Vec<_> = encoder.cues.iter().map(|(sample, cue)| {
                    serde_json::json!({"sourceSample":sample,"cue":format!("{:?}",cue.cue),"enclosureBin":cue.enclosure})
                }).collect();
                let timeline = serde_json::json!({"rate":RATE,"fps":encoder.rate as u32,"frameSamples":encoder.rate.samples(),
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

struct Encoder {
    rate: FrameRate,
    fixed: bool,
    readback_slots: Vec<u64>,
    rgba_hashes: Vec<String>,
    frame_timing: Vec<FrameTiming>,
    staged: StagedOutput,
    child: Option<ProcessGuard>,
    frames: u64,
    frame_slots: Vec<u64>,
    cues: Vec<(u64, Sound)>,
}

impl Encoder {
    fn start(
        path: &Path,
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
            .args(["-f", "rawvideo", "-pixel_format", "rgba", "-video_size"])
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
                "veryfast",
                "-crf",
                "21",
                "-threads",
                "2",
                "-tune",
                "zerolatency",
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
            readback_slots: Vec::new(),
            rgba_hashes: Vec::new(),
            frame_timing: Vec::new(),
            staged,
            child: Some(child),
            frames: 0,
            frame_slots: Vec::new(),
            cues: Vec::new(),
        })
    }

    fn write_frame(&mut self, frame: &[u8]) -> Result<(), String> {
        let pipe = self
            .child
            .as_mut()
            .and_then(ProcessGuard::stdin_mut)
            .ok_or("FFmpeg's input pipe is closed.")?;
        pipe.write_all(frame)
            .map_err(|error| format!("FFmpeg stopped accepting rendered frames. {error}"))?;
        self.frames += 1;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        let timeout = self.rate.finalization_timeout(self.frames);
        let mut guard = self.child.take().ok_or("FFmpeg has already stopped.")?;
        let status = guard
            .wait_timeout(timeout)
            .map_err(|err| format!("Video finalization failed. {err}"))?;
        if !status.success() {
            return Err(format!("FFmpeg exited with {status}."));
        }
        if self.frames == 0 {
            return Err("No native frames were written into the movie.".into());
        }
        // Always mux an ALAC audio track (zero-filled PCM when cues is empty) so short or
        // stationary recorded clips never drop their audio stream intermittently (V6-17).
        self.publish_with_sound()?;
        eprintln!(
            "Recorded {} native frames at {} fps to {}.",
            self.frames,
            self.rate as u32,
            self.staged.destination.display()
        );
        Ok(())
    }

    fn publish_with_sound(&self) -> Result<(), String> {
        let staged = StagedOutput::new(&self.staged.destination)?;
        let mut command = ffmpeg();
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(&self.staged.temp)
            .args(["-f", "s16le", "-ar"])
            .arg(RATE.to_string())
            .args([
                "-ac",
                "1",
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
        let result = mix_slots(self.rate, &self.frame_slots, &self.cues, &mut pipe);
        drop(pipe);
        let status = guard
            .wait_timeout(self.rate.finalization_timeout(self.frames))
            .map_err(|err| format!("Game sound finalization failed. {err}"))?;
        let hash = result.map_err(|e| format!("Could not write the game sound. {e}"))?;
        if !status.success() {
            return Err("The game sound mux failed.".into());
        }
        staged.publish()?;
        let mut actions = std::collections::BTreeMap::new();
        for &(_, cue) in &self.cues {
            *actions.entry(cue).or_insert(0u64) += 1;
        }
        eprintln!(
            "Game sound: {} actions, {} samples, PCM FNV-1a {hash:016x}. {actions:?}",
            self.cues.len(),
            self.frames * self.rate.samples()
        );
        Ok(())
    }

    fn stop(&mut self) {
        self.child.take();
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

// Read the same source-clock interval as each video frame. When a synchronous
// reload trims a long hold, both streams skip the same section of elapsed time.
fn mix_slots(
    rate: FrameRate,
    slots: &[u64],
    cues: &[(u64, Sound)],
    target: &mut impl Write,
) -> io::Result<u64> {
    let mut hash = 0xcbf29ce484222325u64;
    let mut oldest = 0usize;
    let frame_samples = rate.samples();
    let mut samples = vec![0i32; frame_samples as usize];
    let mut buffer = Vec::with_capacity(frame_samples as usize * 2);
    for &slot in slots {
        let start = slot * frame_samples;
        while oldest < cues.len() && cues[oldest].0 + cues[oldest].1.samples().len() as u64 <= start
        {
            oldest += 1;
        }
        samples.fill(0);
        for &(onset, cue) in cues[oldest..]
            .iter()
            .take_while(|(t, _)| *t < start + frame_samples)
        {
            let source = cue
                .samples()
                .iter()
                .skip(start.saturating_sub(onset) as usize);
            for (output, input) in samples
                .iter_mut()
                .skip(onset.saturating_sub(start) as usize)
                .zip(source)
            {
                *output += i32::from(*input);
            }
        }
        buffer.clear();
        for &sample in &samples {
            buffer.extend((sample.clamp(-32768, 32767) as i16).to_le_bytes());
        }
        for &byte in &buffer {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        target.write_all(&buffer)?;
    }
    Ok(hash)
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
}

impl Drop for StagedOutput {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temp);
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
    fn audio_respects_subframe_onsets_and_skipped_video_intervals() {
        use super::super::footfall_audio::Cue;
        let mut pcm = Vec::new();
        mix_slots(
            FrameRate::Fps15,
            &[0, 1, 25],
            &[
                (37, Sound::new(Cue::Wood(true), None)),
                (8_000, Sound::new(Cue::Close, None)),
                (
                    25 * FrameRate::Fps15.samples() + 117,
                    Sound::new(Cue::Open, None),
                ),
            ],
            &mut pcm,
        )
        .unwrap();
        let samples = pcm
            .chunks_exact(2)
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .collect::<Vec<_>>();
        assert_eq!(&samples[..37], &[0; 37]);
        assert_eq!(&samples[37..3200], &Cue::Wood(true).samples()[..3163]);
        assert_eq!(&samples[3200..3317], &[0; 117]);
        assert_eq!(&samples[3317..], &Cue::Open.samples()[..1483]);
        assert_ne!(Cue::Wood(true).samples(), Cue::Wood(false).samples());
    }

    #[test]
    fn halves_audio_frames_without_changing_the_mixed_second() {
        use super::super::footfall_audio::Cue;
        let cues = [
            (799, Sound::new(Cue::Open, None)),
            (1603, Sound::new(Cue::Close, None)),
        ];
        let mut slow = Vec::new();
        let mut fast = Vec::new();
        let a = mix_slots(
            FrameRate::Fps15,
            &(0..15).collect::<Vec<_>>(),
            &cues,
            &mut slow,
        )
        .unwrap();
        let b = mix_slots(
            FrameRate::Fps30,
            &(0..30).collect::<Vec<_>>(),
            &cues,
            &mut fast,
        )
        .unwrap();
        assert_eq!(fast.len(), RATE as usize * 2);
        assert_eq!(a, b);
        assert_eq!(slow, fast);
        assert_eq!(FrameRate::Fps30.samples(), 800);
        assert!("60".parse::<FrameRate>().is_err());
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
}
