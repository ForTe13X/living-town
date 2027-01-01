//! Edited 24 kHz mono foley. Only the requested take is expanded and
//! reflected. The resulting PCM is shared by live, HRTF and movie paths.
use super::{Cue, Terrain, upsample_2x};

/// Order in tools/art/bake_foley.py. The shoe alternates sides and weight
/// independently. A change of floor does not restart either sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Surface {
    Wood,
    Paved,
    Earth,
    Gravel,
    Metal,
    Carpet,
    Ceramic,
    Grass,
}

impl Surface {
    const ALL: [Self; 8] = [
        Self::Wood,
        Self::Paved,
        Self::Earth,
        Self::Gravel,
        Self::Metal,
        Self::Carpet,
        Self::Ceramic,
        Self::Grass,
    ];

    pub(super) fn town(floor: crate::assembly_view::surfaces::Surface) -> Self {
        use crate::assembly_view::surfaces::Surface as Finish;
        match floor {
            Finish::Terrazzo
            | Finish::KitchenQuarry
            | Finish::ApartmentLobbyTerrazzo
            | Finish::ClinicalSheet
            | Finish::LibraryStairLinoleum => Self::Ceramic,
            Finish::CinemaAisleCarpet | Finish::Carpet => Self::Carpet,
            Finish::ShopConcrete | Finish::Concrete => Self::Paved,
            _ => Self::Wood,
        }
    }

    pub(super) fn at(terrain: Terrain, level: i8, finish: Option<&str>) -> Self {
        match finish {
            Some("Gravel") => Self::Gravel,
            Some("Metal") => Self::Metal,
            Some("Carpet") => Self::Carpet,
            Some("Ceramic") => Self::Ceramic,
            Some("Concrete") => Self::Paved,
            Some("Wood") => Self::Wood,
            _ if level != 0 || terrain == Terrain::Floor => Self::Wood,
            _ if matches!(terrain, Terrain::Grass | Terrain::Forest | Terrain::Field) => {
                Self::Grass
            }
            _ if matches!(
                terrain,
                Terrain::Pavement | Terrain::Road | Terrain::Bridge | Terrain::Rock
            ) =>
            {
                Self::Paved
            }
            _ => Self::Earth,
        }
    }

    pub(crate) fn step(self, right: bool) -> Cue {
        Cue::Step {
            surface: self,
            right,
            second: false,
        }
    }
}

pub(super) fn steps() -> impl Iterator<Item = Cue> {
    Surface::ALL.into_iter().flat_map(|surface| {
        (0..4).map(move |slot| Cue::Step {
            surface,
            right: slot & 1 != 0,
            second: slot & 2 != 0,
        })
    })
}

#[derive(Default)]
pub(super) struct Footfalls {
    contacts: u32,
    previous: Option<(u64, f64)>,
}

impl Footfalls {
    /// Keep attacks on the heel crossing. The interval between contacts
    /// changes the load, never the time of the sound or the world's RNG.
    pub(super) fn contact(&mut self, cue: &mut Cue, epoch: u64, now: f64) -> f32 {
        let Cue::Step { second, .. } = cue else {
            return 1.;
        };
        let dt = match self.previous.replace((epoch, now)) {
            Some((last, t)) if last == epoch && now > t && now - t < 0.9 => (now - t) as f32,
            _ => {
                self.contacts = 0;
                0.46
            }
        };
        // Both shoes get a second take before the next pair of strides.
        let index = self.contacts;
        self.contacts = self.contacts.wrapping_add(1);
        let reverse = (index >> 2).count_ones() & 1 != 0;
        *second = (index & 2 != 0) ^ reverse;
        let weight = (0.42 / dt).sqrt().clamp(0.78, 1.09);
        let phase = (index.wrapping_mul(0x9e37_79b9) >> 16) as f32 / 65535.;
        weight * (0.86 + 0.15 * phase)
    }
}

// Canonical PCM16 files emitted by bake_foley. The type checks the pack
// length at compile time. A short bank cannot alias a neighbouring cue.
const WAV: usize = 44;
const STEP: usize = 7_680;
const STEPS: &[u8; WAV + 2 * STEP * 4 * Surface::ALL.len()] =
    include_bytes!("../../../../assets/foley/steps.wav");
const DOOR: usize = 11_520;
const DOORS: &[u8; WAV + 2 * DOOR * 2] = include_bytes!("../../../../assets/foley/doors.wav");

fn take(wav: &[u8], frames: usize, slot: usize) -> Vec<i16> {
    let begin = WAV + 2 * frames * slot;
    let mono: Vec<_> = wav[begin..begin + 2 * frames]
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect();
    upsample_2x(&mono)
}

pub(super) fn step(surface: Surface, right: bool, second: bool) -> Vec<i16> {
    let slot = surface as usize * 4 + usize::from(second) * 2 + usize::from(right);
    take(STEPS, STEP, slot)
}

pub(super) fn door(closed: bool) -> Vec<i16> {
    take(DOORS, DOOR, usize::from(closed))
}

pub(super) fn wash(part: super::Wash) -> Vec<i16> {
    const FRAMES: usize = 13_440;
    const BANK: &[u8; WAV + 2 * FRAMES * super::Wash::ALL.len()] =
        include_bytes!("../../../../assets/foley/bathroom.wav");
    take(BANK, FRAMES, part as usize)
}

pub(super) fn kitchen(part: super::Kitchen) -> Vec<i16> {
    const FRAMES: usize = 13_440;
    const BANK: &[u8; WAV + 2 * FRAMES * super::Kitchen::ALL.len()] =
        include_bytes!("../../../../assets/foley/kitchen.wav");
    take(BANK, FRAMES, part as usize)
}

/// Same order as handled_goods in the offline edit. The first five
/// sounds are independent. The sixth adds a landing to the same lift.
pub(super) fn handling(cue: Cue) -> Option<Vec<i16>> {
    const TAKES: [Cue; 6] = [
        Cue::BagRustle,
        Cue::ClothRustle,
        Cue::PageTurn,
        Cue::PaperUnwrapCrunch,
        Cue::ShelfHandling,
        Cue::ShelfToBag,
    ];
    const FRAMES: usize = 13_440;
    const BANK: &[u8; WAV + 2 * FRAMES * TAKES.len()] =
        include_bytes!("../../../../assets/foley/handling.wav");
    let slot = TAKES.iter().position(|&take| take == cue)?;
    Some(take(BANK, FRAMES, slot))
}

/// Equal-power handles on the 560 ms pan and water takes overlap for 160 ms.
pub(super) struct SectionClock(f64);

impl SectionClock {
    const HOP: f64 = 0.4;

    pub(super) fn started(now: f64) -> Self {
        Self(now + Self::HOP)
    }

    pub(super) fn due(&mut self, now: f64) -> bool {
        if now + 1.0e-6 < self.0 {
            return false;
        }
        // Maintain cadence across uneven frames. Drop the backlog after a hitch.
        if now - self.0 >= Self::HOP {
            *self = Self::started(now);
        } else {
            self.0 += Self::HOP;
        }
        true
    }
}

/// Four two-second sections in file order. The outside and inside
/// perspectives of rain are the same take at the same playhead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ambience {
    Breeze,
    Dawn,
    Night,
    Rain,
    ShelteredRain,
    Room,
}

impl Ambience {
    const ALL: [Self; 6] = [
        Self::Breeze,
        Self::Dawn,
        Self::Night,
        Self::Rain,
        Self::ShelteredRain,
        Self::Room,
    ];
    pub(crate) const COUNT: u8 = 4;
    pub(crate) const STRIDE: u64 = super::RATE as u64 * 8 / 5;

    pub(super) fn sections() -> impl Iterator<Item = Cue> {
        Self::ALL
            .into_iter()
            .flat_map(|kind| (0..Self::COUNT).map(move |i| Cue::Ambience(kind, i)))
    }

    pub(super) fn pcm(self, section: u8) -> Vec<i16> {
        const FRAMES: usize = 48_000;
        const BANK: &[u8; WAV + 2 * FRAMES * Ambience::ALL.len() * Ambience::COUNT as usize] =
            include_bytes!("../../../../assets/foley/atmosphere.wav");
        let slot = self as usize * usize::from(Self::COUNT) + usize::from(section % Self::COUNT);
        take(BANK, FRAMES, slot)
    }

    fn at(inside: bool, wet: bool, minute: u16) -> Self {
        if inside {
            if wet { Self::ShelteredRain } else { Self::Room }
        } else if wet {
            Self::Rain
        } else if (5 * 60 + 30..=9 * 60 + 30).contains(&minute) {
            Self::Dawn
        } else if !(6 * 60..20 * 60 + 30).contains(&minute) {
            Self::Night
        } else {
            Self::Breeze
        }
    }
}

/// Use absolute audio time. At a low frame rate skip missed sections
/// instead of stacking them. Each pair overlaps by 400 ms at equal power.
#[derive(Default)]
pub(super) struct AirClock(Option<u64>);

impl AirClock {
    pub(super) fn listen(&mut self, world: &super::Sandbox, now: f64) -> Option<Cue> {
        use super::WeatherKind;
        let section = (now * f64::from(super::RATE)).round() as u64 / Ambience::STRIDE;
        if self.0.replace(section) == Some(section) {
            return None;
        }
        let inside = world.is_indoors() && !world.on_service_roof();
        let wet = matches!(world.weather().kind, WeatherKind::Rain | WeatherKind::Storm);
        let minute = world.world_clock().minute_of_day % 1440;
        let kind = Ambience::at(inside, wet, minute);
        Some(Cue::Ambience(
            kind,
            (section % u64::from(Ambience::COUNT)) as u8,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_crosses_the_threshold_and_uses_real_seconds_at_any_tick_rate() {
        for (minute, air) in [
            (60, Ambience::Night),
            (366, Ambience::Dawn),
            (741, Ambience::Breeze),
        ] {
            assert_eq!(Ambience::at(false, false, minute), air);
            assert_eq!(Ambience::at(true, false, minute), Ambience::Room);
            assert_eq!(Ambience::at(false, true, minute), Ambience::Rain);
            assert_eq!(Ambience::at(true, true, minute), Ambience::ShelteredRain);
        }
        let world = super::super::Sandbox::new(42);
        for rate in [15, 24, 30, 60, 144, 240] {
            let mut clock = AirClock::default();
            let mut onsets = Vec::new();
            for i in 0..rate * 8 {
                let now = f64::from(i) / f64::from(rate);
                if let Some(Cue::Ambience(_, section)) = clock.listen(&world, now) {
                    let offset = now - onsets.len() as f64 * 1.6;
                    assert!(offset >= -1e-6 && offset < 1. / f64::from(rate));
                    onsets.push(section);
                }
            }
            assert_eq!(onsets, [0, 1, 2, 3, 0]);
            assert!(clock.listen(&world, 51.).is_some());
            assert!(clock.listen(&world, 51.).is_none());
        }
        let energy = |samples: &[i16]| samples.iter().map(|&s| i64::from(s).pow(2)).sum::<i64>();
        for i in 0..Ambience::COUNT {
            let rain = Cue::Ambience(Ambience::Rain, i).samples();
            let interior = Cue::Ambience(Ambience::ShelteredRain, i).samples();
            assert!(energy(interior) * 4 < energy(rain));
            let room = Cue::Ambience(Ambience::Room, i).samples();
            assert!(energy(room) > 0 && energy(room) < energy(interior));
            assert_eq!(
                rain.len() as u64 - Ambience::STRIDE,
                u64::from(super::super::RATE) * 2 / 5
            );
        }
    }

    #[test]
    fn only_the_time_between_landed_heels_changes_the_load() {
        let mut seq = Footfalls::default();
        let mut strike = |epoch, now| seq.contact(&mut Surface::Wood.step(true), epoch, now);
        let first = strike(0, 0.);
        let slow = strike(0, 0.61);
        let fast = strike(0, 0.91);
        assert!(fast > slow * 1.15 && fast <= 1.11);
        assert_eq!(strike(1, 1.2), first);
        assert_eq!(strike(1, 3.), first);
        assert_eq!(strike(1, 0.), first);
    }

    #[test]
    fn both_feet_vary_on_every_floor_without_a_click_or_a_late_contact() {
        let mut seen = std::collections::BTreeSet::new();
        for surface in Surface::ALL {
            let mut sequence = Footfalls::default();
            for (i, right) in [false, true, false, true].into_iter().enumerate() {
                let mut cue = surface.step(right);
                sequence.contact(&mut cue, 0, i as f64 * 0.45);
                assert!(matches!(cue, Cue::Step { right: side, .. } if side == right));
                let pcm = cue.samples();
                assert!(seen.insert(pcm), "{cue:?} repeated a contact");
                assert!(
                    pcm[..1440].iter().any(|s| s.unsigned_abs() > 400),
                    "{cue:?} late"
                );
                assert!(pcm[0].unsigned_abs() < 4 && pcm[pcm.len() - 1].unsigned_abs() < 4);
                assert!(pcm.iter().all(|s| s.unsigned_abs() < 9000));
                let mut neutral = Cue::Open;
                assert_eq!(sequence.contact(&mut neutral, 0, 0.), 1.);
                assert_eq!(neutral, Cue::Open);
            }
        }
    }
}
