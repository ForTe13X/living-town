//! Optional round-trip proof using the same encoder, cue clock and mux as play.
use super::*;
use crate::footfall_audio::Cue;

#[test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
fn decode_one_second_at_both_native_frame_rates() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch = std::env::temp_dir();
    for rate in [FrameRate::Fps15, FrameRate::Fps30] {
        let fps = rate as u32;
        let path = scratch.join(format!("survival-lab-movie-{stamp}-{fps}.mp4"));
        let clock = path.with_extension("json");
        let (mut movie, output) = MovieCapture::start(&path, 16, 16, true, rate).unwrap();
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
        let audio = decode(&["-map", "0:a:0", "-f", "s16le"]);
        let mut expected = vec![0i16; RATE as usize];
        let waveform = sound.samples();
        let onset = RATE as usize / 3;
        expected[onset..onset + waveform.len()].copy_from_slice(waveform);
        assert_eq!(
            audio,
            expected
                .into_iter()
                .flat_map(i16::to_le_bytes)
                .collect::<Vec<_>>()
        );
        eprintln!(
            "{fps} distinct decoded frames, {} exact PCM samples, first cue at {onset}",
            audio.len() / 2
        );
        fs::remove_file(path).unwrap();
        fs::remove_file(clock).unwrap();
    }
}
