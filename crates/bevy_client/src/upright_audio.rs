//! Independent upright-piano synthesis for the household instrument.
use super::RATE;
use std::sync::OnceLock;

const PITCH_MILLIHERTZ: [u32; 8] = [
    261626, 293665, 329628, 349228, 391995, 440000, 493883, 523251,
];

pub(super) fn note_samples(note: u8, gain: u8) -> Vec<i16> {
    static STRINGS: OnceLock<[Vec<i16>; 8]> = OnceLock::new();
    let strings = STRINGS.get_or_init(|| PITCH_MILLIHERTZ.map(strike));
    strings[usize::from(note)]
        .iter()
        .map(|&s| (i32::from(s) * i32::from(gain) / 10) as i16)
        .collect()
}

// A fixed-point sine approximation keeps tuning and PCM stable across captures.
fn sine(phase: u32) -> i32 {
    let x = i64::from((phase >> 15) & 65535);
    let arc = (x * (65536 - x)) >> 15;
    let curved = arc + ((((7373 * arc) >> 15) * (arc - 32768)) >> 15);
    if phase & 0x8000_0000 == 0 {
        curved as i32
    } else {
        -curved as i32
    }
}

fn strike(frequency: u32) -> Vec<i16> {
    let count = RATE as usize * 5 / 4;
    let mut mix = vec![0i32; count];
    // The two unison strings beat slowly. Higher partials sharpen at the
    // strike, then decay faster than the soundboard and fundamentals.
    for (milli_ratio, level, decay) in [
        (1000_u64, 5400, 65533),
        (1002, 2200, 65532),
        (2001, 3400, 65528),
        (3005, 1650, 65524),
        (4012, 970, 65516),
        (6019, 520, 65503),
    ] {
        let increment =
            (((u64::from(frequency) * milli_ratio) << 32) / (u64::from(RATE) * 1_000_000)) as u32;
        let mut phase = 0_u32;
        let mut envelope = i64::from(level) << 16;
        for sample in &mut mix {
            *sample += ((i64::from(sine(phase)) * (envelope >> 16)) >> 15) as i32;
            phase = phase.wrapping_add(increment);
            envelope = (envelope * decay) >> 16;
        }
    }
    super::impact(&mut mix, 0, 140, 280, 5, 84);
    for (i, sample) in mix.iter_mut().enumerate() {
        let attack = i.min(66) as i32;
        let release = (count - 1 - i).min(1600) as i32;
        *sample = (*sample * attack / 66) * release / 1600;
    }
    mix.into_iter()
        .map(|s| s.clamp(-32768, 32767) as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn octave_tracks_pitch_distance_and_damping() {
        for (index, mhz) in PITCH_MILLIHERTZ.into_iter().enumerate() {
            let loud = note_samples(index as u8, 10);
            let quiet = note_samples(index as u8, 4);
            assert!(
                loud.iter()
                    .zip(quiet.iter())
                    .all(|(&a, &b)| i32::from(a) * 4 / 10 == i32::from(b))
            );
            let crossings = loud[12000..24000]
                .windows(2)
                .filter(|s| s[0] <= 0 && s[1] > 0)
                .count();
            assert!((crossings as i32 * 2 - (mhz / 1000) as i32).abs() <= 4);
            let energy =
                |samples: &[i16]| samples.iter().map(|&s| i64::from(s).pow(2)).sum::<i64>();
            assert!(energy(&loud[400..2400]) > 5 * energy(&loud[24000..26000]));
            assert_eq!(loud.last(), Some(&0));
        }
    }
}
