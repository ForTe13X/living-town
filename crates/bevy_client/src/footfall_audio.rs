//! Original action sounds. Both live playback and the movie use the same samples.
use super::{Expedition, native_movie::MovieCapture};
use bevy::prelude::*;
use sandbox_world::television::TelevisionChannel;
use sandbox_world::{
    Sandbox, WorldSource,
    inhabitants::{Activity, Resident},
    stock::ItemKind,
};
use std::{collections::BTreeMap, sync::OnceLock};
use worldgen::{
    BuildingKind, Point, PropSlot, Terrain, regional::ClinicalAlcove, storeys::StoreyPosition,
};

#[derive(Message)]
pub(crate) struct ResidentFootfall(pub Cue);

/// Retain the simulation's last custody observation independently of camera cutaways.
#[derive(Default)]
pub(crate) struct ClinicalContacts(BTreeMap<u64, ClinicalObservation>);

#[derive(Clone, Copy)]
struct ClinicalObservation {
    at: StoreyPosition,
    source: Option<StoreyPosition>,
    item: Option<ItemKind>,
}

impl ClinicalContacts {
    pub(crate) fn observe(
        &mut self,
        world: &Sandbox,
        residents: &[Resident],
        sequential: bool,
    ) -> Vec<Cue> {
        let old = std::mem::take(&mut self.0);
        let mut cues = Vec::new();
        let WorldSource::Region(region) = world.worldgen() else {
            return cues;
        };
        if region.version() < worldgen::regional::CLINICAL_ALCOVE_REGION_GENERATOR_VERSION
            || world.active_building_kind() != Some(BuildingKind::Hospital)
        {
            return cues;
        }
        let Some(b) = world.active_building_plan() else {
            return cues;
        };
        let listener = StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        };
        for r in residents {
            let Some(counter) = r.clinical_counter else {
                continue;
            };
            let Some(a) = region
                .clinical_alcoves(b.id)
                .iter()
                .find(|a| a.level == counter.level && a.counters[0].point == counter.point)
            else {
                continue;
            };
            let new = ClinicalObservation {
                at: r.at,
                source: r.clinical_source,
                item: r.carrying,
            };
            self.0.insert(r.id, new);
            if sequential
                && let Some(&before) = old.get(&r.id)
                && let Some(cue) = clinical_cue(a, listener, before, new, r.activity)
            {
                cues.push(cue);
            }
        }
        cues
    }
}

fn clinical_cue(
    a: &ClinicalAlcove,
    listener: StoreyPosition,
    old: ClinicalObservation,
    new: ClinicalObservation,
    action: Activity,
) -> Option<Cue> {
    let at = new.at.point;
    let distance = |p: Point, q: Point| p.x.abs_diff(q.x) + p.y.abs_diff(q.y);
    if listener.level != a.level
        || old.at.level != a.level
        || new.at.level != a.level
        || distance(listener.point, at) > 6
    {
        return None;
    }
    if old.at != new.at {
        return (action == Activity::Walking && distance(old.at.point, at) == 1)
            .then_some(Cue::ClinicalStep((at.x ^ at.y) & 1 != 0));
    }
    if action != Activity::Working {
        return None;
    }
    let front = |s: PropSlot| {
        let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(s.facing)];
        Point::new(s.point.x + x, s.point.y + y)
    };
    let (item, source, picked_up) = match (old.item, old.source, new.item, new.source) {
        (None, None, Some(item), Some(s)) => (item, s, true),
        (Some(item), Some(s), None, None) => (item, s, false),
        _ => return None,
    };
    let shelf = a
        .shelves
        .iter()
        .find(|s| source.level == a.level && s.point == source.point)?;
    if at != front(*shelf) && (picked_up || at != front(a.counters[0])) {
        return None;
    }
    match item {
        ItemKind::Bandage => Some(Cue::ClinicalPacket),
        ItemKind::Antiseptic => Some(Cue::ClinicalBottle),
        _ => None,
    }
}

/// Compare successive observations of the same resident in the same section.
/// Sitting down is a transfer onto furniture. Getting up lands on the floor.
pub(crate) fn household_step(
    world: &Sandbox,
    person: &Resident,
    previous: Point,
    carpet: impl FnOnce() -> bool,
) -> Option<Cue> {
    let at = person.at.point;
    let listener = world.player();
    if world.generation_version() < worldgen::regional::SEATING_GROUP_REGION_GENERATOR_VERSION
        || !matches!(
            world.active_building_kind(),
            Some(BuildingKind::House | BuildingKind::Apartment)
        )
        || person.occupation != "Resident"
        || person.at.level != world.player_level()
        || person.seated_at.is_some()
        || previous.x.abs_diff(at.x) + previous.y.abs_diff(at.y) != 1
        || listener.x.abs_diff(at.x) + listener.y.abs_diff(at.y) > 6
    {
        return None;
    }
    let alternate = (at.x ^ at.y) & 1 != 0;
    Some(
        Cue::step(world.tile(at).terrain, person.at.level, alternate)
            .on_surface(carpet().then_some("Carpet"), alternate),
    )
}

#[path = "upright_audio.rs"]
mod upright;

pub(crate) const RATE: u32 = 24_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cue {
    Wood(bool),
    Paved(bool),
    Earth(bool),
    Gravel(bool),
    Metal(bool),
    Carpet(bool),
    Ceramic(bool),
    Open,
    Close,
    ShuttleDoor { opening: bool },
    AirportShuttleRoll,
    RailDoor { opening: bool },
    RailRoll,
    LoadingShutter { opening: bool },
    Stretcher { indoor: bool },
    Stairs,
    MetalStairs,
    TelevisionOn,
    TelevisionOff,
    TelevisionTune,
    Broadcast(TelevisionChannel, u8),
    ClinicalStep(bool),
    ClinicalPacket,
    ClinicalBottle,
    BankPaper,
    BankCoins,
    WetWheel,
    ClayBoard,
    KilnDoor,
    Stoneware,
    ShelfToBag,
    ShelfHandling,
    LaundryDrive { dry: bool },
    LibraryPress,
    OilseedDrive,
    ConstructionDrive { mixer: bool },
    WoodShelf,
    BagRustle,
    LiftPlanter,
    SetPlanter,
    Curtain { closing: bool },
    Typing,
    UprightPiano { note: u8, gain: u8 },
    // Stride 5 (v13c): Routine domestic foley, social/UI chimes & Hann-windowed circadian ambience.
    AlarmChime,
    CoffeeBrew,
    MokaPour,
    PanSizzle,
    CutleryClink,
    MugSip,
    BrushTeeth,
    ShowerSpray,
    ToiletFlush,
    ClothRustle,
    PageTurn,
    HandheldBlip,
    UiTick,
    UiConfirm,
    TradeChime,
    DialogueMurmur,
    AmbientRain { indoor: bool },
    AmbientDawnBirds,
    AmbientWind,
    AmbientNightCrickets,
}

impl Cue {
    pub(crate) fn step(terrain: Terrain, level: i8, alternate: bool) -> Self {
        if level != 0 || terrain == Terrain::Floor {
            return Self::Wood(alternate);
        }
        match terrain {
            Terrain::Pavement | Terrain::Road | Terrain::Bridge | Terrain::Rock => {
                Self::Paved(alternate)
            }
            _ => Self::Earth(alternate),
        }
    }

    pub(crate) fn samples(self) -> &'static [i16] {
        static BANK: OnceLock<BTreeMap<Cue, Vec<i16>>> = OnceLock::new();
        &BANK.get_or_init(|| cues().map(|cue| (cue, synthesize(cue))).collect())[&self]
    }

    pub(crate) fn on_surface(self, surface: Option<&str>, alternate: bool) -> Self {
        match surface {
            Some("Gravel") => Self::Gravel(alternate),
            Some("Metal") => Self::Metal(alternate),
            Some("Carpet") => Self::Carpet(alternate),
            Some("Ceramic") => Self::Ceramic(alternate),
            Some("Concrete") => Self::Paved(alternate),
            Some("Wood") => Self::Wood(alternate),
            _ => self,
        }
    }
}

const ALL: [Cue; 68] = [
    Cue::Wood(false),
    Cue::Wood(true),
    Cue::Paved(false),
    Cue::Paved(true),
    Cue::Earth(false),
    Cue::Earth(true),
    Cue::Gravel(false),
    Cue::Gravel(true),
    Cue::Metal(false),
    Cue::Metal(true),
    Cue::Carpet(false),
    Cue::Carpet(true),
    Cue::Ceramic(false),
    Cue::Ceramic(true),
    Cue::Open,
    Cue::Close,
    Cue::ShuttleDoor { opening: true },
    Cue::ShuttleDoor { opening: false },
    Cue::AirportShuttleRoll,
    Cue::RailDoor { opening: true },
    Cue::RailDoor { opening: false },
    Cue::RailRoll,
    Cue::LoadingShutter { opening: true },
    Cue::LoadingShutter { opening: false },
    Cue::Stretcher { indoor: false },
    Cue::Stretcher { indoor: true },
    Cue::Stairs,
    Cue::MetalStairs,
    Cue::TelevisionOn,
    Cue::TelevisionOff,
    Cue::TelevisionTune,
    Cue::ClinicalStep(false),
    Cue::ClinicalStep(true),
    Cue::ClinicalPacket,
    Cue::ClinicalBottle,
    Cue::BankPaper,
    Cue::BankCoins,
    Cue::WetWheel,
    Cue::ClayBoard,
    Cue::KilnDoor,
    Cue::Stoneware,
    Cue::ShelfToBag,
    Cue::ShelfHandling,
    Cue::LaundryDrive { dry: false },
    Cue::LaundryDrive { dry: true },
    Cue::LibraryPress,
    Cue::OilseedDrive,
    Cue::ConstructionDrive { mixer: false },
    Cue::ConstructionDrive { mixer: true },
    Cue::WoodShelf,
    Cue::BagRustle,
    Cue::LiftPlanter,
    Cue::SetPlanter,
    Cue::Curtain { closing: false },
    Cue::Curtain { closing: true },
    Cue::Typing,
    Cue::AlarmChime,
    Cue::CoffeeBrew,
    Cue::MokaPour,
    Cue::PanSizzle,
    Cue::CutleryClink,
    Cue::MugSip,
    Cue::BrushTeeth,
    Cue::ShowerSpray,
    Cue::ToiletFlush,
    Cue::ClothRustle,
    Cue::PageTurn,
    Cue::HandheldBlip,
];

const DRY_ONLY_EXTRAS: [Cue; 9] = [
    Cue::UiTick,
    Cue::UiConfirm,
    Cue::TradeChime,
    Cue::DialogueMurmur,
    Cue::AmbientRain { indoor: false },
    Cue::AmbientRain { indoor: true },
    Cue::AmbientDawnBirds,
    Cue::AmbientWind,
    Cue::AmbientNightCrickets,
];

fn cues() -> impl Iterator<Item = Cue> {
    ALL.into_iter()
        .chain(DRY_ONLY_EXTRAS)
        .chain(
            [
                TelevisionChannel::Weather,
                TelevisionChannel::Local,
                TelevisionChannel::Music,
            ]
            .into_iter()
            .flat_map(|station| (1..=10).map(move |gain| Cue::Broadcast(station, gain))),
        )
        .chain((0..8).flat_map(|note| (1..=10).map(move |gain| Cue::UprightPiano { note, gain })))
}

fn is_dry_only(cue: Cue) -> bool {
    matches!(
        cue,
        Cue::Broadcast(_, _)
            | Cue::UprightPiano { .. }
            | Cue::UiTick
            | Cue::UiConfirm
            | Cue::TradeChime
            | Cue::DialogueMurmur
            | Cue::AmbientRain { .. }
            | Cue::AmbientDawnBirds
            | Cue::AmbientWind
            | Cue::AmbientNightCrickets
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Sound {
    pub(crate) cue: Cue,
    pub(crate) enclosure: u8,
}
impl Sound {
    pub(crate) fn new(cue: Cue, inside: Option<f32>) -> Self {
        Self {
            cue,
            enclosure: if is_dry_only(cue) {
                0
            } else {
                (inside.unwrap_or(0.).clamp(0., 1.) * 4.).round() as u8
            },
        }
    }
    pub(crate) fn samples(self) -> &'static [i16] {
        if self.enclosure == 0 || is_dry_only(self.cue) {
            return self.cue.samples();
        }
        static ROOMS: OnceLock<BTreeMap<Sound, Vec<i16>>> = OnceLock::new();
        ROOMS
            .get_or_init(|| {
                ALL.into_iter()
                    .flat_map(|cue| {
                        (1..=4).map(move |enclosure| {
                            let sound = Self { cue, enclosure };
                            (sound, early_reflections(cue.samples(), enclosure))
                        })
                    })
                    .collect()
            })
            .get(&self)
            .map_or_else(|| self.cue.samples(), Vec::as_slice)
    }
}
// These 17, 41 and 66 ms first reflections are an original room treatment.
// The raw impact and its onset are retained even at full enclosure.
fn early_reflections(dry: &[i16], bin: u8) -> Vec<i16> {
    let mut mix = vec![0i32; dry.len() + 1584];
    for (delay, gain) in [
        (0, 256),
        (408, 9 * i32::from(bin)),
        (984, 5 * i32::from(bin)),
        (1584, 3 * i32::from(bin)),
    ] {
        for (target, sample) in mix[delay..].iter_mut().zip(dry) {
            *target += i32::from(*sample) * gain / 256;
        }
    }
    mix.into_iter()
        .map(|s| s.clamp(i16::MIN as i32, i16::MAX as i32) as i16)
        .collect()
}

// Each impact combines a damped contact resonance and filtered friction noise.
// Integer envelopes keep replacement samples reproducible across game runs.
fn impact(out: &mut [i32], start: usize, length: usize, frequency: u32, gain: i32, grit: i32) {
    let mut noise = frequency.wrapping_mul(2654435761);
    let mut smooth = 0;
    for (i, sample) in out.iter_mut().skip(start).take(length).enumerate() {
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        smooth = (smooth * 3 + (noise >> 16) as i32 - 32768) / 4;
        let phase = (i as u32 * frequency * 2 % RATE) as i32;
        let triangle = ((phase - RATE as i32 / 2).abs() * 4 - RATE as i32) / 2;
        let env = ((length - i) * 256 / length) as i32;
        let attack = (i as i32).min(36);
        let wave = (triangle * (100 - grit) + smooth * grit) / 100;
        *sample += ((i64::from(wave) * i64::from(gain * attack) * i64::from(env * env))
            / (100 * 36 * 65536)) as i32;
    }
}

fn synthesize(cue: Cue) -> Vec<i16> {
    if let Cue::Broadcast(station, gain) = cue {
        return super::television::station_audio(station, gain);
    }
    if let Cue::UprightPiano { note, gain } = cue {
        return upright::note_samples(note, gain);
    }
    let mut out = vec![
        0;
        if matches!(
            cue,
            Cue::AmbientRain { .. }
                | Cue::AmbientDawnBirds
                | Cue::AmbientWind
                | Cue::AmbientNightCrickets
        ) {
            33_600
        } else if matches!(cue, Cue::RailRoll | Cue::AirportShuttleRoll) {
            32_000
        } else if matches!(
            cue,
            Cue::ShowerSpray | Cue::ToiletFlush | Cue::CoffeeBrew | Cue::PanSizzle
        ) {
            24_000
        } else if matches!(cue, Cue::LaundryDrive { .. }) {
            21_600
        } else if matches!(
            cue,
            Cue::LibraryPress | Cue::OilseedDrive | Cue::ConstructionDrive { .. }
        ) {
            25_200
        } else if matches!(cue, Cue::RailDoor { .. } | Cue::MokaPour | Cue::BrushTeeth) {
            16_000
        } else if matches!(cue, Cue::LoadingShutter { .. } | Cue::ShuttleDoor { .. }) {
            15000
        } else if matches!(
            cue,
            Cue::ShelfToBag
                | Cue::ShelfHandling
                | Cue::Curtain { .. }
                | Cue::AlarmChime
                | Cue::TradeChime
        ) {
            11_200
        } else if matches!(
            cue,
            Cue::Stretcher { .. }
                | Cue::Stairs
                | Cue::MetalStairs
                | Cue::ClothRustle
                | Cue::DialogueMurmur
        ) {
            9500
        } else {
            5200
        }
    ];
    match cue {
        Cue::ConstructionDrive { mixer } => {
            let length = out.len();
            let rise = if mixer { 34 } else { 56 };
            let mut phase = 0u32;
            for (i, sample) in out.iter_mut().enumerate() {
                phase = (phase + 25 + i.min(4_800) as u32 * rise / 4_800) % RATE;
                let fundamental = (phase as i32 - RATE as i32 / 2).abs() / 11 - 545;
                let fade = i.min((length - 1 - i) / 3).min(1_500) as i32;
                *sample = fundamental * fade / 1_500;
            }
            impact(&mut out, 0, 2_050, 167, 17, 45);
            for (at, pitch) in [(5_800, 77), (11_400, 66), (17_600, 73)] {
                impact(&mut out, at, 3_350, pitch, if mixer { 5 } else { 16 }, 84);
            }
        }
        Cue::OilseedDrive => {
            let length = out.len();
            let mut shaft = 0u32;
            for (i, sample) in out.iter_mut().enumerate() {
                let spinup = i.min(6_200) as u32;
                shaft = (shaft + 27 + spinup * 43 / 6_200) % RATE;
                let motor = (shaft as i32 - RATE as i32 / 2).abs() / 6 - 1000;
                let ribs = ((shaft * 3 % RATE) as i32 - RATE as i32 / 2).abs() / 17 - 352;
                let fade = i.min((length - 1 - i) / 2).min(1_800) as i32;
                *sample = (motor + ribs) * fade / 1_800;
            }
            impact(&mut out, 0, 1_640, 324, 18, 42);
            impact(&mut out, 6_120, 8_400, 74, 11, 81);
        }
        Cue::LibraryPress => {
            for (index, sample) in out.iter_mut().enumerate().skip(900).take(21_500) {
                let elapsed = index - 900;
                let phase = (elapsed as u32 * 143 + (elapsed as u32 / 24) * 11) % RATE;
                let pulse = (phase as i32 - RATE as i32 / 2).abs() / 13 - 455;
                let fade = elapsed.min(21_499 - elapsed).min(950) as i32;
                *sample = pulse * fade / 950;
            }
            impact(&mut out, 0, 1_280, 531, 11, 27);
            impact(&mut out, 10_600, 3_400, 183, 12, 58);
            impact(&mut out, 21_900, 2_200, 206, 11, 51);
        }
        Cue::LaundryDrive { dry } => {
            let mut phase = 0_u32;
            let mut noise = 0x6614_a2b5_u32;
            let mut airflow = 0_i32;
            let length = out.len();
            let target_hz = if dry { 92 } else { 62 };
            for (i, sample) in out.iter_mut().enumerate() {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                airflow = (11 * airflow + (noise >> 16) as i32 - 32_768) / 12;
                phase = (phase + 32 + target_hz * (i as u32).min(5_400) / 5_400) % RATE;
                let motor = (phase as i32 - RATE as i32 / 2).abs() / 9 - 667;
                let air = airflow / if dry { 14 } else { 29 };
                let window = i.min(length - 1 - i).min(1_440) as i32;
                *sample = (motor + air) * window / 1_440;
            }
            impact(&mut out, 0, 1_680, 191, 25, 55);
            if !dry {
                impact(&mut out, 5_680, 7_600, 206, 13, 94);
            }
        }
        Cue::RailDoor { opening } => {
            let (first, second, machine) = if opening {
                (830, 660, 800)
            } else {
                (660, 830, 4100)
            };
            impact(&mut out, 120, 2100, first, 12, 3);
            impact(&mut out, 2360, 2380, second, 11, 3);
            impact(&mut out, machine, 8000, 214, 12, 66);
            impact(&mut out, machine + 4120, 2250, 113, 10, 74);
        }
        Cue::RailRoll => {
            let n = out.len();
            let mut noise = 0xc4e1_c5d7_u32;
            let mut low = 0_i32;
            for (index, sample) in out.iter_mut().enumerate() {
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                low = (15 * low + (noise >> 16) as i32 - 32768) / 16;
                let phase = (index as u32 * 42 % RATE) as i32;
                let traction = (phase - RATE as i32 / 2).abs() / 14 - 424;
                let fade = index.min(n - 1 - index).min(950) as i32;
                *sample = (traction + low / 13) * fade / 950;
            }
            for at in [2800, 5530, 15680, 18410, 27870, 30600] {
                impact(&mut out, at, 1800, 96, 8, 58);
            }
        }
        Cue::ShuttleDoor { opening } => {
            let (contact, hiss) = if opening { (650, 900) } else { (5650, 320) };
            impact(&mut out, contact, 1830, 210, 25, 46);
            impact(&mut out, hiss, 6600, 358, 26, 99);
            impact(&mut out, hiss + 3400, 4900, 620, 12, 98);
            if !opening {
                impact(&mut out, 6820, 1440, 126, 19, 54);
            }
        }
        Cue::AirportShuttleRoll => {
            let n = out.len();
            let mut seed = 0x4d05_89ec_u32;
            let mut tire = 0;
            for (index, sample) in out.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                tire = (7 * tire + (seed >> 16) as i32 - 32768) / 8;
                let crank = (index as u32 * 73 % RATE) as i32;
                let motor = ((crank - RATE as i32 / 2).abs() - 6000) / 19;
                let fade = index.min(n - 1 - index).min(720) as i32;
                *sample = (motor + tire / 12) * fade / 720;
            }
        }
        Cue::TelevisionOn | Cue::TelevisionOff | Cue::TelevisionTune => {
            let (hz, grit) = match cue {
                Cue::TelevisionOn => (185, 74),
                Cue::TelevisionOff => (103, 52),
                _ => (725, 88),
            };
            impact(&mut out, 0, 570, 1190, 32, 77);
            impact(&mut out, 430, 2350, hz, 25, grit);
        }
        Cue::Broadcast(_, _) | Cue::UprightPiano { .. } => unreachable!(),
        Cue::Typing => {
            for (start, hz) in [(0, 870), (1140, 630), (2580, 760)] {
                impact(&mut out, start, 310, hz, 13, 78);
                impact(&mut out, start + 270, 230, hz + 420, 6, 62);
            }
        }
        Cue::ClinicalStep(alt) => {
            // Soft sole on a washable floor, with separate heel and toe contacts.
            impact(&mut out, 0, 1710, 128 + 9 * u32::from(alt), 16, 64);
            impact(&mut out, 530 + 75 * usize::from(alt), 930, 309, 7, 78);
        }
        Cue::ClinicalPacket => {
            // A small wrapped dressing brushes the hand and its support.
            for (start, length, hz, gain) in
                [(0, 860, 247, 9), (400, 1030, 359, 12), (1260, 800, 203, 6)]
            {
                impact(&mut out, start, length, hz, gain, 97);
            }
        }
        Cue::WetWheel => {
            for (start, hz, gain) in [(0, 73, 15), (1460, 89, 20), (2720, 78, 12)] {
                impact(&mut out, start, 2240, hz, gain, 81);
            }
        }
        Cue::ClayBoard => {
            impact(&mut out, 0, 1490, 126, 19, 64);
            impact(&mut out, 180, 710, 247, 11, 89);
        }
        Cue::KilnDoor => {
            impact(&mut out, 0, 1920, 143, 30, 69);
            impact(&mut out, 1030, 3010, 87, 29, 27);
            impact(&mut out, 1190, 1860, 537, 10, 20);
        }
        Cue::Stoneware => {
            impact(&mut out, 0, 2340, 1097, 17, 8);
            impact(&mut out, 42, 3570, 2167, 9, 5);
            impact(&mut out, 290, 840, 144, 10, 56);
        }
        Cue::Curtain { closing } => {
            // Cloth slides along the rod; the bunched rings meet at the end of opening.
            for (start, hz, gain) in [
                (0, 313, 7),
                (1400, 367, 15),
                (3020, 430, 13),
                (4540, 290, 8),
            ] {
                impact(&mut out, start, 2450, hz, gain, 98);
            }
            let ring_contacts: &[usize] = if closing {
                &[420, 920, 1750]
            } else {
                &[4450, 5170, 5550]
            };
            for &start in ring_contacts {
                impact(&mut out, start, 470, 1429, 7, 34);
            }
        }
        Cue::WoodShelf => {
            impact(&mut out, 0, 1320, 192, 16, 68);
            impact(&mut out, 170, 1100, 511, 9, 57);
            impact(&mut out, 990, 1690, 279, 11, 89);
        }
        Cue::BagRustle => {
            impact(&mut out, 0, 1370, 391, 12, 98);
            impact(&mut out, 1080, 2100, 267, 14, 97);
            impact(&mut out, 2780, 1210, 184, 7, 93);
        }
        Cue::ShelfToBag | Cue::ShelfHandling => {
            // Cloth and paper friction accompanies either transfer. Only stowing a unit
            // in the player's bag has a closing impact in the measured shelf action.
            for (start, length, hz, gain) in [
                (0, 1850, 197, 14),
                (1160, 2100, 423, 16),
                (3440, 1950, 289, 17),
                (6020, 2230, 367, 12),
            ] {
                impact(&mut out, start, length, hz, gain, 97);
            }
            if cue == Cue::ShelfToBag {
                impact(&mut out, 8680, 2080, 112, 15, 66);
                impact(&mut out, 8880, 1240, 455, 9, 90);
            }
        }
        Cue::LiftPlanter | Cue::SetPlanter => {
            let (first, second) = if cue == Cue::LiftPlanter {
                (340, 487)
            } else {
                (417, 222)
            };
            impact(&mut out, 0, 880, first, 11, 45);
            impact(&mut out, 940, 1520, second, 15, 27);
        }
        Cue::BankPaper => {
            impact(&mut out, 0, 1320, 420, 16, 96);
            impact(&mut out, 1080, 1510, 315, 12, 93);
        }
        Cue::BankCoins => {
            impact(&mut out, 0, 2100, 164, 24, 38);
            impact(&mut out, 90, 1900, 2357, 15, 8);
            impact(&mut out, 860, 2140, 1779, 10, 12);
        }
        Cue::ClinicalBottle => {
            impact(&mut out, 0, 1070, 157, 13, 43);
            impact(&mut out, 32, 2290, 1469, 9, 6);
            impact(&mut out, 130, 1180, 2183, 4, 9);
        }
        Cue::Wood(alt) | Cue::Paved(alt) | Cue::Earth(alt) => {
            let (hz, grit, length) = match cue {
                Cue::Wood(_) => (74, 24, 3400),
                Cue::Paved(_) => (155, 68, 2100),
                _ => (52, 91, 2550),
            };
            impact(&mut out, 0, length, hz + 9 * u32::from(alt), 47, grit);
            impact(
                &mut out,
                750 + 90 * usize::from(alt),
                1500,
                hz + 72,
                19,
                grit + 3,
            );
        }
        Cue::Open => {
            impact(&mut out, 0, 1050, 695, 55, 32);
            impact(&mut out, 1170, 3400, 245, 33, 68);
        }
        Cue::Gravel(alt) => {
            // The sole compresses the loose surface, then displaces several grains.
            let shift = 13 * u32::from(alt);
            impact(&mut out, 0, 2450, 71 + shift, 36, 85);
            for (at, hz) in [(180, 345), (481, 557), (816, 417), (1194, 687)] {
                impact(&mut out, at, 620, hz + shift, 13, 91);
            }
        }
        Cue::Metal(alt) | Cue::Ceramic(alt) => {
            let (hz, ring, duration) = if matches!(cue, Cue::Metal(_)) {
                (238, 737, 3930)
            } else {
                (191, 892, 1540)
            };
            impact(&mut out, 0, 1900, hz + 11 * u32::from(alt), 43, 48);
            impact(&mut out, 95, duration, ring + 17 * u32::from(alt), 17, 9);
        }
        Cue::Carpet(alt) => {
            impact(&mut out, 0, 1670, 48 + 5 * u32::from(alt), 24, 65);
            impact(&mut out, 630, 920, 114, 11, 78);
        }
        Cue::MetalStairs => {
            for (i, hz) in [228, 261, 237].into_iter().enumerate() {
                impact(&mut out, 2950 * i, 2050, hz, 41, 44);
                impact(&mut out, 2950 * i + 90, 3150, hz * 3 + 17, 16, 12);
            }
        }
        Cue::Close => {
            impact(&mut out, 0, 4000, 84, 72, 20);
            impact(&mut out, 680, 1200, 572, 51, 39);
        }
        Cue::LoadingShutter { opening } => {
            impact(&mut out, 0, 3100, 88, 39, 24);
            for (index, pitch) in [142, 129, 154, 136, 147, 123, 150, 131, 143, 126, 139, 117]
                .into_iter()
                .enumerate()
            {
                impact(&mut out, 400 + 1030 * index, 1800, pitch, 24, 38);
                impact(&mut out, 420 + 1030 * index, 2100, 4 * pitch, 9, 20);
            }
            impact(
                &mut out,
                12800,
                2200,
                if opening { 131 } else { 76 },
                49,
                27,
            );
        }
        Cue::Stairs => {
            for (i, hz) in [96, 81, 103].into_iter().enumerate() {
                impact(&mut out, 2950 * i, 3100, hz, 47, 29);
            }
        }
        Cue::Stretcher { indoor } => {
            let roughness = if indoor { 12 } else { 29 };
            for (i, pitch) in [111, 128, 108, 123, 98, 126].into_iter().enumerate() {
                impact(&mut out, i * 1120, 2400, pitch, 20, roughness);
            }
            impact(&mut out, 7230, 1770, 330, 20, 15);
        }
        Cue::AlarmChime => {
            // Soft warm twin bedside alarm tone (E5 -> G#5 -> B5 gentle bell).
            for (at, hz) in [(0, 659), (2_800, 831), (5_600, 988)] {
                impact(&mut out, at, 3_600, hz, 20, 8);
            }
        }
        Cue::CoffeeBrew => {
            // Rhythmic warm percolator drips + gentle carafe steam murmur.
            for (i, hz) in [410, 495, 380, 520, 440, 560, 405].into_iter().enumerate() {
                impact(&mut out, i * 3_100, 2_200, hz, 17, 74);
            }
        }
        Cue::MokaPour => {
            // Bright aluminum lid tap + rising liquid stream into ceramic mug.
            impact(&mut out, 0, 1_400, 1_180, 18, 22);
            for i in 0..7 {
                impact(
                    &mut out,
                    1_800 + i * 1_900,
                    2_400,
                    360 + i as u32 * 55,
                    16,
                    78,
                );
            }
        }
        Cue::PanSizzle => {
            // Crisp filtered skillet crackle + warm cast-iron hiss envelope.
            let mut rng = 0x51A2_7E11_u32;
            let len = out.len();
            let mut prev = 0i32;
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                let hp = (white - prev) / 2;
                prev = white;
                let env = (i.min(len - 1 - i).min(3_200) as f32 / 3_200.0).clamp(0.0, 1.0);
                let pop = if (rng & 0x1ff) == 0 { 2_200 } else { 0 };
                *s = ((hp as f32 * 0.048 + pop as f32) * env) as i32;
            }
        }
        Cue::CutleryClink => {
            // Bright porcelain plate + stainless fork harmonic clink.
            impact(&mut out, 0, 2_400, 2_340, 18, 12);
            impact(&mut out, 1_900, 2_100, 1_860, 14, 14);
        }
        Cue::MugSip => {
            // Soft ceramic set-down + warm sip breath.
            impact(&mut out, 0, 1_800, 620, 15, 34);
            impact(&mut out, 2_100, 2_400, 290, 12, 82);
        }
        Cue::BrushTeeth => {
            // Rhythmic crisp bristle scrub strokes.
            for i in 0..5 {
                let hz = if i % 2 == 0 { 520 } else { 610 };
                impact(&mut out, i * 2_900, 2_300, hz, 16, 88);
            }
        }
        Cue::ShowerSpray => {
            // Smooth Hann-windowed warm shower water spray.
            let mut rng = 0x93C1_40B7_u32;
            let mut lp = 0i32;
            let len = out.len();
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * 3 + white) / 4;
                let bp = (white - lp) / 2 + lp / 4;
                let env = (i.min(len - 1 - i).min(4_200) as f32 / 4_200.0).clamp(0.0, 1.0);
                *s = (bp as f32 * 0.082 * env) as i32;
            }
        }
        Cue::ToiletFlush => {
            // Chrome lever click + downward swirling water flush.
            impact(&mut out, 0, 1_100, 940, 20, 32);
            let mut rng = 0x47E3_2189_u32;
            let mut lp = 0i32;
            let len = out.len();
            for (i, s) in out.iter_mut().enumerate().skip(1_400) {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * 5 + white) / 6;
                let t = (i - 1_400) as f32 / (len - 1_400) as f32;
                let env = (t * 4.0).min(1.0) * (1.0 - t).powf(0.75);
                *s += (lp as f32 * 0.11 * env) as i32;
            }
        }
        Cue::ClothRustle => {
            for (i, hz) in [240, 310, 265].into_iter().enumerate() {
                impact(&mut out, i * 2_600, 3_200, hz, 16, 92);
            }
        }
        Cue::PageTurn => {
            impact(&mut out, 0, 3_600, 480, 14, 94);
        }
        Cue::HandheldBlip => {
            impact(&mut out, 0, 1_200, 880, 13, 6);
            impact(&mut out, 1_450, 1_400, 1_175, 13, 6);
        }
        Cue::UiTick => {
            impact(&mut out, 0, 1_100, 1_240, 14, 10);
        }
        Cue::UiConfirm => {
            impact(&mut out, 0, 1_800, 587, 16, 8);
            impact(&mut out, 1_500, 2_200, 880, 16, 8);
        }
        Cue::TradeChime => {
            // Classic warm brass shop bell + coin clink.
            impact(&mut out, 0, 5_400, 1_568, 22, 6);
            impact(&mut out, 1_600, 3_800, 2_093, 18, 8);
            impact(&mut out, 4_200, 2_400, 2_637, 13, 18);
        }
        Cue::DialogueMurmur => {
            // Soft friendly two-syllable speech tone.
            impact(&mut out, 0, 2_800, 310, 16, 22);
            impact(&mut out, 3_100, 3_000, 370, 15, 20);
        }
        Cue::AmbientRain { indoor } => {
            // Gentle Hann-windowed rain patter (softer & low-passed indoors behind glass).
            let mut rng = if indoor {
                0x62D1_1089_u32
            } else {
                0x81B2_3F05_u32
            };
            let mut lp = 0i32;
            let len = out.len();
            let gain = if indoor { 0.022_f32 } else { 0.036_f32 };
            let smooth_k = if indoor { 7 } else { 3 };
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * smooth_k + white) / (smooth_k + 1);
                let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (len as f32 - 1.0)).cos());
                *s = (lp as f32 * gain * w) as i32;
            }
        }
        Cue::AmbientDawnBirds => {
            // Subtle distant morning bird chirps under a gentle Hann bed.
            let len = out.len();
            for &(start, dur, f0, f1) in &[
                (4_800usize, 2_800usize, 2_450.0_f32, 3_150.0_f32),
                (9_600, 2_200, 2_900.0, 2_380.0),
                (21_000, 3_000, 2_600.0, 3_350.0),
            ] {
                let mut ph = 0.0_f32;
                for j in 0..dur.min(len.saturating_sub(start)) {
                    let u = j as f32 / dur as f32;
                    let hz = f0 + (f1 - f0) * (u * std::f32::consts::PI).sin();
                    ph += std::f32::consts::TAU * hz / RATE as f32;
                    let env = (u * std::f32::consts::PI).sin().powi(2);
                    out[start + j] += (ph.sin() * 680.0 * env) as i32;
                }
            }
        }
        Cue::AmbientWind => {
            // Very soft low-passed breeze bed outdoors.
            let mut rng = 0x33A9_F012_u32;
            let mut lp = 0i32;
            let len = out.len();
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * 14 + white) / 15;
                let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (len as f32 - 1.0)).cos());
                *s = (lp as f32 * 0.024 * w) as i32;
            }
        }
        Cue::AmbientNightCrickets => {
            // Subtle soft evening cricket pulses (4.1 kHz carrier modulated at 18 Hz).
            let len = out.len();
            for &(start, dur) in &[(4_000usize, 8_000usize), (17_500, 9_500)] {
                for j in 0..dur.min(len.saturating_sub(start)) {
                    let u = j as f32 / dur as f32;
                    let t = j as f32 / RATE as f32;
                    let env = (u * std::f32::consts::PI).sin();
                    let pulse = ((t * 18.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5).powi(2);
                    let tone = (t * 4_120.0 * std::f32::consts::TAU).sin();
                    out[start + j] += (tone * pulse * env * 440.0) as i32;
                }
            }
        }
    }
    out.into_iter()
        .map(|v| v.clamp(-32768, 32767) as i16)
        .collect()
}

fn wave(samples: &[i16]) -> AudioSource {
    let len = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + len as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(len.to_le_bytes());
    wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    AudioSource { bytes: wav.into() }
}

#[derive(Resource)]
pub(crate) struct Sounds(BTreeMap<Sound, Handle<AudioSource>>);

pub(crate) fn setup(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    commands.insert_resource(Sounds(
        cues()
            .flat_map(|cue| {
                let max = if is_dry_only(cue) { 0 } else { 4 };
                (0..=max).map(move |enclosure| Sound { cue, enclosure })
            })
            .map(|sound| (sound, assets.add(wave(sound.samples()))))
            .collect(),
    ));
}

#[derive(Default)]
pub(crate) struct LivingSoundscape {
    last_atomic: Option<sandbox_world::routines::atomic::AtomicKind>,
    last_media: Option<sandbox_world::routines::atomic::MediaChannel>,
    last_foley_tick: Option<u64>,
    last_ambience_tick: Option<u64>,
}

impl LivingSoundscape {
    fn observe(&mut self, expedition: &mut Expedition) {
        use sandbox_world::{
            WeatherKind,
            agents::AgentId,
            routines::atomic::{AtomicKind, MediaChannel},
        };
        let tick = expedition.world.inhabitant_tick();
        let (atomic, media) =
            expedition
                .world
                .agent_routine(AgentId(0))
                .map_or((None, None), |r| {
                    (
                        r.active_atomic.as_ref().map(|a| a.kind),
                        Some(r.media.channel),
                    )
                });

        let atomic_changed = atomic != self.last_atomic;
        let foley_due = self
            .last_foley_tick
            .is_none_or(|prev| tick.saturating_sub(prev) >= 2);
        if (atomic_changed || foley_due)
            && let Some(kind) = atomic
        {
            let cue = match kind {
                AtomicKind::WakeUp if atomic_changed => Some(Cue::AlarmChime),
                AtomicKind::UseToilet if atomic_changed => Some(Cue::ToiletFlush),
                AtomicKind::TakeShower => Some(Cue::ShowerSpray),
                AtomicKind::BrushTeeth => Some(Cue::BrushTeeth),
                AtomicKind::MakeCoffeeElectric => Some(Cue::CoffeeBrew),
                AtomicKind::MakeCoffeeMokaPot => Some(Cue::MokaPour),
                AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => {
                    Some(Cue::PanSizzle)
                }
                AtomicKind::EatMeal | AtomicKind::LunchBreak => Some(Cue::CutleryClink),
                AtomicKind::DrinkTea | AtomicKind::DrinkWater => Some(Cue::MugSip),
                AtomicKind::ChangeClothes if atomic_changed => Some(Cue::ClothRustle),
                _ => None,
            };
            if let Some(cue) = cue {
                super::sound(expedition, cue);
                self.last_foley_tick = Some(tick);
            }
        }
        self.last_atomic = atomic;

        let media_changed = media != self.last_media;
        if (media_changed || foley_due)
            && let Some(ch) = media
        {
            let cue = match ch {
                MediaChannel::Reading(_) => Some(Cue::PageTurn),
                MediaChannel::HandheldGame(_) => Some(Cue::HandheldBlip),
                _ => None,
            };
            if let Some(cue) = cue {
                super::sound(expedition, cue);
                self.last_foley_tick = Some(tick);
            }
        }
        self.last_media = media;

        // Subtle circadian & weather ambience grain every 3 ticks (~1.95 s, zero overlap buildup).
        if self
            .last_ambience_tick
            .is_none_or(|prev| tick.saturating_sub(prev) >= 3)
        {
            self.last_ambience_tick = Some(tick);
            let indoors = expedition.world.active_building_plan().is_some();
            let weather = expedition.world.weather().kind;
            let minute = expedition.world.world_clock().minute_of_day % 1440;
            let amb = if matches!(weather, WeatherKind::Rain | WeatherKind::Storm) {
                Some(Cue::AmbientRain { indoor: indoors })
            } else if !indoors && (5 * 60 + 30..=9 * 60 + 30).contains(&minute) {
                Some(Cue::AmbientDawnBirds)
            } else if !indoors && !(6 * 60..20 * 60 + 30).contains(&minute) {
                Some(Cue::AmbientNightCrickets)
            } else if !indoors {
                Some(Cue::AmbientWind)
            } else {
                None
            };
            if let Some(cue) = amb {
                super::sound(expedition, cue);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch(
    mut commands: Commands,
    mut expedition: ResMut<Expedition>,
    mut residents: MessageReader<ResidentFootfall>,
    mut queued_cues: MessageReader<crate::SoundCueMessage>,
    bank: Option<Res<Sounds>>,
    movie: Option<Res<MovieCapture>>,
    time: Res<Time<Real>>,
    mut contacts: Local<(
        Option<u64>,
        super::pottery::Contacts,
        super::home_activity::PianoListener,
        LivingSoundscape,
    )>,
) {
    let (broadcast_tick, pottery, piano, soundscape) = &mut *contacts;
    pottery.observe(&mut expedition);
    piano.listen(&mut expedition);
    super::television::broadcast(&mut expedition, broadcast_tick);
    soundscape.observe(&mut expedition);
    for contact in residents.read() {
        super::sound(&mut expedition, contact.0);
    }
    for queued in queued_cues.read() {
        super::sound(&mut expedition, queued.0);
    }
    for cue in expedition.sounds.drain(..) {
        if let Some(bank) = &bank
            && let Some(handle) = bank.0.get(&cue)
        {
            commands.spawn((AudioPlayer(handle.clone()), PlaybackSettings::DESPAWN));
        }
        if let Some(movie) = &movie {
            movie.sound(time.elapsed(), cue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clinical_steps_and_parcels_follow_one_signed_transfer() {
        let world = worldgen::regional::RegionalWorld::with_version(42, 61).unwrap();
        let a = world
            .hospitals()
            .find_map(|h| world.clinical_alcoves(h.id).first())
            .unwrap();
        let position = |p| StoreyPosition {
            point: p,
            level: a.level,
        };
        let front = |s: PropSlot| {
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(s.facing)];
            position(Point::new(s.point.x + dx, s.point.y + dy))
        };
        let source = a.shelves[0];
        let pickup = front(source);
        let destination = front(a.counters[0]);
        for (item, cue) in [
            (ItemKind::Bandage, Cue::ClinicalPacket),
            (ItemKind::Antiseptic, Cue::ClinicalBottle),
        ] {
            let empty = ClinicalObservation {
                at: pickup,
                source: None,
                item: None,
            };
            let held = ClinicalObservation {
                at: pickup,
                source: Some(position(source.point)),
                item: Some(item),
            };
            let arrived = ClinicalObservation {
                at: destination,
                ..held
            };
            let released = ClinicalObservation {
                at: destination,
                ..empty
            };
            assert_eq!(
                clinical_cue(a, pickup, empty, held, Activity::Working),
                Some(cue)
            );
            assert_eq!(
                clinical_cue(a, destination, arrived, released, Activity::Working),
                Some(cue)
            );
            assert_eq!(
                clinical_cue(a, pickup, held, empty, Activity::Working),
                Some(cue)
            );
            assert_eq!(clinical_cue(a, pickup, held, held, Activity::Waiting), None);
            assert_eq!(
                clinical_cue(a, destination, released, arrived, Activity::Working),
                None
            );
            let far = position(Point::new(pickup.point.x + 7, pickup.point.y));
            assert_eq!(clinical_cue(a, far, empty, held, Activity::Working), None);
            assert_eq!(
                clinical_cue(
                    a,
                    StoreyPosition {
                        level: a.level - 1,
                        ..pickup
                    },
                    empty,
                    held,
                    Activity::Working
                ),
                None
            );
            let next = ClinicalObservation {
                at: position(Point::new(pickup.point.x, pickup.point.y + 1)),
                ..held
            };
            assert!(matches!(
                clinical_cue(a, pickup, held, next, Activity::Walking),
                Some(Cue::ClinicalStep(_))
            ));
            assert_eq!(clinical_cue(a, pickup, held, held, Activity::Walking), None);
            assert_eq!(clinical_cue(a, pickup, held, next, Activity::Working), None);
            assert!(cue.samples().iter().any(|&s| s != 0));
            assert!(Sound::new(cue, Some(1.)).samples().len() > cue.samples().len());
        }
        assert_ne!(Cue::ClinicalPacket.samples(), Cue::ClinicalBottle.samples());
        let energy = |cue: Cue| {
            cue.samples()
                .iter()
                .map(|&s| i64::from(s).pow(2))
                .sum::<i64>()
        };
        assert!(energy(Cue::ClinicalStep(false)) < energy(Cue::Ceramic(false)));
    }
    #[test]
    fn nearby_household_contacts_follow_the_landing_surface() {
        let stand = Point::new(-115749, 290298);
        let previous = Point::new(stand.x - 1, stand.y);
        let version = worldgen::regional::SEATING_GROUP_REGION_GENERATOR_VERSION;
        for generation in [version - 1, version] {
            let region =
                worldgen::regional::RegionalWorld::with_version(170219, generation).unwrap();
            let mut world = Sandbox::from_region_at(region, stand).unwrap();
            world.advance_inhabitants();
            let mut person = world.inhabitants().pop().unwrap();
            person.at.point = stand;
            person.seated_at = None;
            let alternate = (stand.x ^ stand.y) & 1 != 0;
            assert_eq!(
                household_step(&world, &person, previous, || true),
                (generation == version).then_some(Cue::Carpet(alternate))
            );
            assert_eq!(
                household_step(&world, &person, previous, || false),
                (generation == version).then_some(Cue::Wood(alternate))
            );
            assert_eq!(household_step(&world, &person, stand, || false), None);
            person.seated_at = Some(person.at);
            assert_eq!(household_step(&world, &person, previous, || true), None);
            person.seated_at = None;
            person.at.level += 1;
            assert_eq!(household_step(&world, &person, previous, || false), None);
        }
    }
    #[test]
    fn enclosure_leaves_the_attack_intact_and_adds_the_first_reflection_at_17_ms() {
        let dry = Sound::new(Cue::Open, None);
        let wet = Sound::new(Cue::Open, Some(1.));
        assert_eq!(dry.samples(), Cue::Open.samples());
        assert_eq!(wet.enclosure, 4);
        assert_eq!(&wet.samples()[..408], &dry.samples()[..408]);
        for i in 408..984 {
            assert_eq!(
                i32::from(wet.samples()[i]),
                i32::from(dry.samples()[i]) + i32::from(dry.samples()[i - 408]) * 36 / 256
            );
        }
        assert_eq!(wet.samples().len(), dry.samples().len() + 1584);
        assert_eq!(Sound::new(Cue::Open, Some(0.49)).enclosure, 2);
    }

    #[test]
    fn v13c_routine_foley_ui_and_ambience_cues_are_bounded_non_silent_and_safe() {
        let foley = [
            Cue::AlarmChime,
            Cue::CoffeeBrew,
            Cue::MokaPour,
            Cue::PanSizzle,
            Cue::CutleryClink,
            Cue::MugSip,
            Cue::BrushTeeth,
            Cue::ShowerSpray,
            Cue::ToiletFlush,
            Cue::ClothRustle,
            Cue::PageTurn,
            Cue::HandheldBlip,
        ];
        for cue in foley {
            let dry = Sound::new(cue, None).samples();
            let wet = Sound::new(cue, Some(1.0)).samples();
            let peak = dry.iter().map(|&s| i32::from(s).abs()).max().unwrap_or(0);
            assert!(peak > 100 && peak < 18_000, "{cue:?} peak={peak}");
            assert_eq!(wet.len(), dry.len() + 1584, "{cue:?} wet len");
        }
        for cue in DRY_ONLY_EXTRAS {
            let s = Sound::new(cue, Some(1.0));
            assert_eq!(s.enclosure, 0, "{cue:?} must remain dry-only");
            let pcm = s.samples();
            let peak = pcm.iter().map(|&v| i32::from(v).abs()).max().unwrap_or(0);
            let max_allowed = if matches!(
                cue,
                Cue::AmbientRain { .. }
                    | Cue::AmbientDawnBirds
                    | Cue::AmbientWind
                    | Cue::AmbientNightCrickets
            ) {
                1_600
            } else {
                12_000
            };
            assert!(peak > 40 && peak <= max_allowed, "{cue:?} peak={peak}");
        }
    }
}
