//! Edited 24 kHz mono foley. Only the requested take is expanded and
//! reflected. The resulting PCM is shared by live, HRTF and movie paths.
use super::{Cue, Terrain, upsample_2x};

/// Order in tools/art/bake_foley.py. Foot, material and recorded take
/// are distinct. The same recording can be placed under either shoe.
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
    TimberStair,
    Forest,
}

impl Surface {
    const ALL: [Self; 10] = [
        Self::Wood,
        Self::Paved,
        Self::Earth,
        Self::Gravel,
        Self::Metal,
        Self::Carpet,
        Self::Ceramic,
        Self::Grass,
        Self::TimberStair,
        Self::Forest,
    ];

    const fn takes(self) -> u8 {
        match self {
            Self::Wood | Self::TimberStair | Self::Grass | Self::Forest => 8,
            _ => 4,
        }
    }

    const fn offset(index: usize) -> usize {
        let (mut i, mut n) = (0, 0);
        while i < index {
            n += Self::ALL[i].takes() as usize;
            i += 1;
        }
        n
    }

    // Side affects spatialization, never the PCM cache.
    pub(super) fn sample_key(self, take: u8) -> Cue {
        Cue::Step {
            surface: self,
            right: false,
            take: take % self.takes(),
        }
    }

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
            _ if terrain == Terrain::Forest => Self::Forest,
            _ if matches!(terrain, Terrain::Grass | Terrain::Field) => Self::Grass,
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
            take: u8::from(right),
        }
    }
}

pub(super) fn steps() -> impl Iterator<Item = Cue> {
    Surface::ALL
        .into_iter()
        .flat_map(|surface| (0..surface.takes()).map(move |take| surface.sample_key(take)))
}

pub(super) fn scuffs() -> impl Iterator<Item = Cue> {
    Surface::ALL.into_iter().flat_map(|surface| {
        [false, true].into_iter().flat_map(move |alternate| {
            [false, true].map(move |heel| Cue::Scuff {
                surface,
                heel,
                alternate,
            })
        })
    })
}

#[derive(Default)]
pub(super) struct Footfalls {
    played: [u32; Surface::ALL.len()],
    contacts: u32,
    previous: Option<(u64, f64)>,
    turn: Option<(u64, f64, bool)>,
}

impl Footfalls {
    /// Keep attacks on the heel crossing. The interval between contacts
    /// changes the load, never the time of the sound or the world's RNG.
    pub(super) fn contact(&mut self, cue: &mut Cue, epoch: u64, now: f64) -> f32 {
        if let Cue::Scuff {
            heel, alternate, ..
        } = cue
        {
            // Swap performances on the first contact and keep the
            // pair together. A stationary turn is never a stride.
            if let Some((last, t, other)) = self.turn
                && last == epoch
                && now >= t
            {
                *alternate = if *heel { other } else { !other };
            } else {
                *alternate = false;
            }
            self.turn = Some((epoch, now, *alternate));
            return 1.;
        }
        let Cue::Step { surface, take, .. } = cue else {
            return 1.;
        };
        let previous = self.previous.replace((epoch, now));
        let dt = match previous {
            Some((last, t)) if last == epoch && now > t && now - t < 0.9 => (now - t) as f32,
            _ => {
                if previous.is_some_and(|(last, t)| last != epoch || now < t) {
                    self.played.fill(0);
                }
                self.contacts = 0;
                0.46
            }
        };
        // Each surface has its own short sequence, retained over pauses.
        // For a power-of-two bank an odd stride visits every clip. An even
        // starting slot prevents a repeat across the end of a cycle.
        let serial = &mut self.played[*surface as usize];
        let n = u32::from(surface.takes());
        let round = (*serial / n).wrapping_mul(0x9e37_79b9);
        let stride = (round >> 24) | 1;
        let first = (round >> 16) & !1;
        *take = ((*serial % n * stride + first) % n) as u8;
        *serial = serial.wrapping_add(1);
        let index = self.contacts;
        self.contacts = self.contacts.wrapping_add(1);
        let weight = (0.42 / dt).sqrt().clamp(0.78, 1.09);
        let phase = (index.wrapping_mul(0x9e37_79b9) >> 16) as f32 / 65535.;
        weight * (0.86 + 0.15 * phase)
    }
}

// Canonical PCM16 files emitted by bake_foley. The type checks the pack
// length at compile time. A short bank cannot alias a neighbouring cue.
const WAV: usize = 44;
const STEP: usize = 7_680;
const STEPS: &[u8; WAV + 2 * STEP * Surface::offset(Surface::ALL.len())] =
    include_bytes!("../../../../assets/foley/steps.wav");
const BRUSH: usize = 5760;
const SCUFFS: &[u8; WAV + 2 * BRUSH * 4 * Surface::ALL.len()] =
    include_bytes!("../../../../assets/foley/scuffs.wav");
const DOOR: usize = 11_520;
const DOORS: &[u8; WAV + 2 * DOOR * 2] = include_bytes!("../../../../assets/foley/doors.wav");

/// Looking up a slice never decodes it. Dispatch and playback consult
/// the same map so a cold recording cannot miss the synthesis budget.
pub(super) struct Take(&'static [u8]);

impl Take {
    pub(super) fn pcm(self) -> Vec<i16> {
        let mono: Vec<_> = self
            .0
            .chunks_exact(2)
            .map(|s| i16::from_le_bytes([s[0], s[1]]))
            .collect();
        upsample_2x(&mono)
    }
}

fn take(wav: &'static [u8], frames: usize, slot: usize) -> Take {
    let begin = WAV + 2 * frames * slot;
    Take(&wav[begin..begin + 2 * frames])
}

fn step(surface: Surface, index: u8) -> Take {
    let slot = Surface::offset(surface as usize) + usize::from(index % surface.takes());
    take(STEPS, STEP, slot)
}

/// The ceramic contact is also useful on its own. These millisecond
/// boundaries fall in the silent handles of the edited 24 kHz source.
fn care(ms: std::ops::Range<usize>) -> Take {
    const BYTES_PER_MS: usize = 24 * 2;
    const BANK: &[u8; WAV + BYTES_PER_MS * 6000] =
        include_bytes!("../../../../assets/foley/care.wav");
    Take(&BANK[WAV + ms.start * BYTES_PER_MS..WAV + ms.end * BYTES_PER_MS])
}

const FIELD_FRAMES: usize = 16_320;
const WILDLIFE: &[u8; WAV + 2 * FIELD_FRAMES * 2 * super::Wildlife::ALL.len()] =
    include_bytes!("../../../../assets/foley/wildlife.wav");
const FRAMES: usize = 13_440;
const WATER: &[u8; WAV + 2 * FRAMES * super::Wash::ALL.len()] =
    include_bytes!("../../../../assets/foley/bathroom.wav");
const KITCHEN: &[u8; WAV + 2 * FRAMES * super::Kitchen::ALL.len()] =
    include_bytes!("../../../../assets/foley/kitchen.wav");
const BED: &[u8; WAV + 2 * FRAMES * super::Bedding::ALL.len()] =
    include_bytes!("../../../../assets/foley/bedding.wav");

/// The same object brushes the fingers on the way up and lands on
/// the deck on the way down. Its enclosing furniture can vary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShelfObject {
    Pencil,
    Spool,
    Book,
}

impl ShelfObject {
    // Order of lift and landing pairs after the generic hand sounds.
    const ALL: [Self; 3] = [Self::Pencil, Self::Spool, Self::Book];

    pub(crate) fn for_item(item: super::ItemKind) -> Option<Self> {
        use super::ItemKind as I;
        Some(match item {
            I::Pencil => Self::Pencil,
            I::Spool => Self::Spool,
            I::Notebook
            | I::PictureBook
            | I::ReferenceBook
            | I::PhotoBook
            | I::Paperback
            | I::ReadingGuide => Self::Book,
            _ => return None,
        })
    }
}

// Same order as handled_goods. The sixth adds a landing to the fifth lift.
const TAKES: [Cue; 6] = [
    Cue::BagRustle,
    Cue::ClothRustle,
    Cue::PageTurn,
    Cue::PaperUnwrapCrunch,
    Cue::ShelfHandling,
    Cue::ShelfToBag,
];
pub(super) fn handling() -> impl Iterator<Item = Cue> {
    TAKES
        .into_iter()
        .chain(ShelfObject::ALL.into_iter().flat_map(|object| {
            [false, true].map(|setting_down| Cue::Handle {
                object,
                setting_down,
            })
        }))
}
const HANDS: &[u8; WAV + 2 * FRAMES * (TAKES.len() + 2 * ShelfObject::ALL.len())] =
    include_bytes!("../../../../assets/foley/handling.wav");

pub(super) fn recording(cue: Cue) -> Option<Take> {
    Some(match cue {
        Cue::Step { surface, take, .. } => step(surface, take),
        Cue::Scuff {
            surface,
            heel,
            alternate,
        } => take(
            SCUFFS,
            BRUSH,
            4 * surface as usize + 2 * usize::from(alternate) + usize::from(heel),
        ),
        Cue::ClinicalStep(right) => step(Surface::Ceramic, u8::from(right)),
        Cue::Ambience(kind, section) => kind.section(section),
        Cue::Open | Cue::Close => take(DOORS, DOOR, usize::from(cue == Cue::Close)),
        Cue::Wash(part) => take(WATER, FRAMES, part as usize),
        Cue::Sip => care(0..750),
        Cue::MugSip => care(0..1000),
        Cue::Stoneware => care(750..1000),
        Cue::BrushTeeth => care(1000..2000),
        Cue::SoapLatherBubbles => care(2000..3000),
        Cue::ToiletFlush => care(3000..6000),
        Cue::Wildlife(action, other) => take(
            WILDLIFE,
            FIELD_FRAMES,
            2 * action as usize + usize::from(other),
        ),
        Cue::Bedding(part) => take(BED, FRAMES, part as usize),
        Cue::Kitchen(part) => take(KITCHEN, FRAMES, part as usize),
        Cue::PanSizzle => take(KITCHEN, FRAMES, super::Kitchen::FryB as usize),
        Cue::CutleryClink => take(KITCHEN, FRAMES, super::Kitchen::SpoonB as usize),
        _ => take(HANDS, FRAMES, handling().position(|take| take == cue)?),
    })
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

    fn section(self, section: u8) -> Take {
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
    fn ground_cover_is_audible_only_on_the_exposed_ground() {
        for (terrain, outside) in [
            (Terrain::Forest, Surface::Forest),
            (Terrain::Field, Surface::Grass),
            (Terrain::Grass, Surface::Grass),
        ] {
            assert_eq!(Surface::at(terrain, 0, None), outside);
            assert_eq!(Surface::at(terrain, 0, Some("Gravel")), Surface::Gravel);
            for storey in [-1, 1] {
                assert_eq!(Surface::at(terrain, storey, None), Surface::Wood);
            }
        }
    }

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
    fn stationary_turns_pair_the_recordings_without_advancing_the_stride() {
        let mut seen = std::collections::BTreeSet::new();
        let mut sequence = Footfalls::default();
        let mut control = Footfalls::default();
        for surface in Surface::ALL {
            for (epoch, alternate) in [(1, false), (1, true), (2, false)] {
                for heel in [false, true] {
                    let mut cue = Cue::Scuff {
                        surface,
                        heel,
                        alternate: !alternate,
                    };
                    let now = if alternate { 2. } else { 1. } + if heel { 0.2 } else { 0. };
                    sequence.contact(&mut cue, epoch, now);
                    assert_eq!(
                        cue,
                        Cue::Scuff {
                            surface,
                            heel,
                            alternate
                        }
                    );
                    let pcm = cue.samples();
                    if epoch == 1 {
                        assert!(seen.insert(pcm), "{cue:?}");
                    }
                    assert!(pcm[..1920].iter().any(|s| s.unsigned_abs() > 120));
                    assert!(pcm[0] == 0 && pcm[pcm.len() - 1].unsigned_abs() < 4);
                    assert!(pcm.iter().all(|s| s.unsigned_abs() < 2600));
                }
            }
            for t in [0.8, 1.25] {
                let mut a = surface.step(true);
                let mut b = a;
                assert_eq!(
                    sequence.contact(&mut a, 2, t),
                    control.contact(&mut b, 2, t)
                );
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn both_feet_vary_on_every_floor_without_a_click_or_a_late_contact() {
        let mut seen = std::collections::BTreeSet::new();
        for surface in Surface::ALL {
            let mut sequence = Footfalls::default();
            assert!(surface.takes().is_power_of_two());
            for i in 0..surface.takes() {
                let right = i % 2 != 0;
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
            // Several trips across a threshold, including short walks
            // separated by long stops. No other surface consumes this bank.
            let mut last = None;
            let mut sets = std::collections::BTreeSet::new();
            for trip in 1..=8 {
                let mut takes = Vec::new();
                for i in 0..surface.takes() {
                    let mut cue = surface.step(i % 2 != 0);
                    let now = f64::from(20 * trip) + f64::from(i) * 1.2;
                    sequence.contact(&mut cue, 0, now);
                    let Cue::Step { take, .. } = cue else {
                        unreachable!()
                    };
                    assert_ne!(last, Some(take));
                    last = Some(take);
                    assert!(!takes.contains(&take));
                    takes.push(take);
                    let other = if surface == Surface::Wood {
                        Surface::TimberStair
                    } else {
                        Surface::Wood
                    };
                    sequence.contact(&mut other.step(false), 0, now + 0.2);
                }
                sets.insert(takes);
            }
            assert!(sets.len() > 1);
        }
    }
}
