//! Optional round-trip proof using the same encoder, cue clock and mux as play.
use super::*;
use crate::footfall_audio::Cue;

// The movie writes fixed-name sidecars too. Isolate the entire run, even on panic.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Failed to clean up {}: {error}", self.0.display());
        }
    }
}

#[test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
fn decode_one_second_at_both_native_frame_rates() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("survival-lab-movie-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scratch = Scratch(dir);
    for rate in [FrameRate::Fps15, FrameRate::Fps30] {
        let fps = rate as u32;
        let path = scratch.0.join(format!("roundtrip-{fps}.mp4"));
        let clock = path.with_extension("json");
        let (mut movie, output) = MovieCapture::start(&path, 16, 16, true, rate).unwrap();
        movie.has_live_frame = true;
        let sound = Sound::new(Cue::Open, None);
        let onset_slot = u64::from(fps / 3);
        let slots: Vec<_> = (0..u64::from(fps)).collect();
        for &slot in &slots {
            if slot == onset_slot {
                movie.sound(Duration::ZERO, sound);
            }
            let gray = (slot * 220 / u64::from(fps)) as u8 + 12;
            let rgba = [gray, gray, gray, 255].repeat(16 * 16);
            write_readback(&mut movie, slot, rgba, None).unwrap();
        }
        output.finish(true, Some(&clock)).unwrap();
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(&clock).unwrap()).unwrap();
        assert_eq!(receipt["fps"], fps);
        assert_eq!(receipt["fixedClock"], true);
        assert_eq!(receipt["frameSamples"], rate.samples());
        assert_eq!(receipt["frameSlots"], serde_json::json!(slots));
        assert_eq!(receipt["gpuReadbackSlots"], receipt["frameSlots"]);
        assert_eq!(receipt["cues"][0]["sourceSample"], u64::from(RATE / 3));

        let mut probe_cmd = Command::new("ffprobe");
        probe_cmd
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=avg_frame_rate,nb_frames,duration",
                "-of",
                "json",
            ])
            .arg(&path);
        let (probe_status, probe_stdout, probe_stderr) =
            ProcessGuard::run_capture("ffprobe", &mut probe_cmd, Duration::from_secs(30)).unwrap();
        assert!(
            probe_status.success(),
            "ffprobe failed ({probe_status}): {}",
            String::from_utf8_lossy(&probe_stderr)
        );
        let streams: serde_json::Value = serde_json::from_slice(&probe_stdout).unwrap();
        let video = &streams["streams"][0];
        assert_eq!(video["avg_frame_rate"], format!("{fps}/1"));
        assert_eq!(video["duration"], "1.000000");
        assert_eq!(video["nb_frames"], fps.to_string());

        let decode = |args: &[&str]| {
            let mut cmd = ffmpeg();
            cmd.args(["-v", "error", "-i"])
                .arg(&path)
                .args(args)
                .arg("pipe:1");
            let (status, stdout, stderr) =
                ProcessGuard::run_capture("ffmpeg", &mut cmd, Duration::from_secs(30)).unwrap();
            assert!(
                status.success(),
                "ffmpeg decode failed ({status}): {}",
                String::from_utf8_lossy(&stderr)
            );
            stdout
        };
        let pixels = decode(&["-map", "0:v:0", "-f", "rawvideo", "-pix_fmt", "rgb24"]);
        let values: Vec<_> = pixels
            .chunks_exact(16 * 16 * 3)
            .map(|frame| frame[0])
            .collect();
        assert_eq!(values.len(), fps as usize);
        assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
        let mut audio_probe_cmd = Command::new("ffprobe");
        audio_probe_cmd
            .args([
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=sample_rate,channels,channel_layout",
                "-of",
                "json",
            ])
            .arg(&path);
        let (ap_status, ap_stdout, ap_stderr) =
            ProcessGuard::run_capture("ffprobe", &mut audio_probe_cmd, Duration::from_secs(30))
                .unwrap();
        assert!(
            ap_status.success(),
            "ffprobe audio failed ({ap_status}): {}",
            String::from_utf8_lossy(&ap_stderr)
        );
        let a_streams: serde_json::Value = serde_json::from_slice(&ap_stdout).unwrap();
        let a_stream = &a_streams["streams"][0];
        assert_eq!(a_stream["sample_rate"], "48000");
        assert_eq!(a_stream["channels"], 2);
        assert_eq!(a_stream["channel_layout"], "stereo");

        let audio = decode(&["-map", "0:a:0", "-f", "s16le", "-ac", "2", "-ar", "48000"]);
        // Derive the cue time independently of the capture clock. The lossless
        // codec must preserve every sample of the production mix, including
        // gain staging. A second limiter implementation can drift from play.
        let onset = u64::from(RATE / 3);
        let cue = SpatialCue {
            onset,
            spatial: SpatialSound {
                sound,
                world_pos: [0.0; 3],
                pan_hint: 0.0,
                intensity: 1.0,
                gain_l: std::f32::consts::FRAC_1_SQRT_2,
                gain_r: std::f32::consts::FRAC_1_SQRT_2,
            },
        };
        let mut expected = Vec::new();
        mix_slots_stereo(rate, &slots, &[cue], &mut expected).unwrap();
        assert_eq!(audio.len(), RATE as usize * 4);
        assert_eq!(audio.len(), expected.len());
        let mut peak = 0_u16;
        let mut first = None;
        for (i, (frame, source)) in audio
            .chunks_exact(4)
            .zip(expected.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(frame, source, "{fps} fps PCM mismatch at stereo frame {i}");
            assert_eq!(frame[..2], frame[2..], "uncentered sound at frame {i}");
            let amplitude = i16::from_le_bytes([frame[0], frame[1]]).unsigned_abs();
            peak = peak.max(amplitude);
            if amplitude > 0 {
                first.get_or_insert(i as u64);
            }
        }
        let attack = first.expect("door opening should be audible");
        assert!((onset..onset + 48).contains(&attack), "attack at {attack}");
        let dbfs = 20.0 * (f32::from(peak) / 32768.0).log10();
        assert!((dbfs + 6.0).abs() < 0.1, "door peak {dbfs} dBFS");
        eprintln!(
            "{fps} distinct decoded frames, {} exact 48 kHz stereo PCM frames, first cue at {onset}",
            audio.len() / 4
        );
    }
}
