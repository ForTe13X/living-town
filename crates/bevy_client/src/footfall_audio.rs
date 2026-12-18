//! Original action sounds. Both live playback and the movie use the same samples.
use super::{Expedition, native_movie::MovieCapture};
use bevy::prelude::*;
use sandbox_world::WeatherKind;
use sandbox_world::acoustics_3d::{
    self, AcousticMaterial, AcousticObvh, AcousticSourceInput, AdaptiveMusicStemMix,
    CocktailPartyMixClip, CocktailPartyVoiceMixer, CocktailSpeakerInput, CoupledApertureReverbBus,
    CoupledRoomSpec, DopplerPassbyParams, DopplerVehicleKind, DopplerVehiclePassbyClip,
    HrtfPinnaElevationFilter, InteriorTransitionDspBus, ListenerPose, OnePoleLpf, SAMPLE_RATE_HZ,
    SourceAcousticState, SpatialDialogueVoiceClip, StereoFdnReverb, Vec3 as AcVec3,
    VenueAcousticClass, VenueMixerPreset, elevation_deg_from_vertical_offset,
    synthesize_doppler_vehicle_passby_48k,
};
#[cfg(test)]
use sandbox_world::inhabitants::Temperament;
use sandbox_world::resident_dna::ResidentDNA;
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

#[rustfmt::skip]
mod upright_host {
    pub(super) const RATE: u32 = 24_000;
    pub(super) fn impact(
        out: &mut [i32],
        start: usize,
        length: usize,
        frequency: u32,
        gain: i32,
        grit: i32,
    ) {
        super::impact_at_rate(out, start, length, frequency, gain, grit, RATE);
    }
    #[path = "../../upright_audio.rs"]
    mod upright;
    pub(super) fn note_samples(note: u8, gain: u8) -> Vec<i16> {
        upright::note_samples(note, gain)
    }
}

pub(crate) const RATE: u32 = 48_000;
const RATE_SCALE: usize = (RATE / 24_000) as usize;
const STOW_ONSET: usize = 8680;
pub(crate) const STOW_DELAY: f32 = (STOW_ONSET * RATE_SCALE) as f32 / RATE as f32;

#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct SpatialSound {
    pub(crate) sound: Sound,
    pub(crate) world_pos: [f32; 3],
    pub(crate) pan_hint: f32,
    pub(crate) intensity: f32,
    pub(crate) gain_l: f32,
    pub(crate) gain_r: f32,
}

// The pairs share the same early reflection feed, including in the live
// shop. The film's mastering and limiter are downstream of these gains.
impl SpatialSound {
    pub(crate) fn channel_gains(&self) -> [f32; 2] {
        let cross = 0.06 * f32::from(self.sound.enclosure);
        [
            self.gain_l + self.gain_r * cross,
            self.gain_r + self.gain_l * cross,
        ]
    }
}

#[derive(Component, PartialEq)]
pub(crate) enum CounterSource {
    Paper(Vec3),
    Loaf,
}

#[derive(Default)]
struct Counter {
    paper: Option<Vec3>,
    loaf: Option<Vec3>,
}
impl Counter {
    fn observe(
        &mut self,
        tag: &CounterSource,
        transform: &GlobalTransform,
        visibility: &Visibility,
    ) {
        if *visibility == Visibility::Hidden {
            return;
        }
        match *tag {
            CounterSource::Paper(mouth) => self.paper = Some(transform.transform_point(mouth)),
            CounterSource::Loaf => self.loaf = Some(transform.translation()),
        }
    }

    fn source(&self, cue: Cue) -> Option<Vec3> {
        match cue {
            Cue::ShelfToBag | Cue::BagRustle => self.paper,
            Cue::ShelfHandling | Cue::ClothRustle => self.loaf,
            _ => None,
        }
        .filter(|v| v.is_finite())
    }
}

pub(crate) fn movie_cues(
    mut resolved: MessageReader<SpatialSound>,
    movie: Option<Res<MovieCapture>>,
    time: Res<Time<Real>>,
) {
    if let Some(movie) = movie {
        for &cue in resolved.read() {
            movie.sound_spatial(time.elapsed(), cue);
        }
    } else {
        resolved.clear();
    }
}

/// Computes `(pan_hint, attenuation, gain_l, gain_r)` from world positions and listener right axis.
pub(crate) fn spatial_pan_gains(
    source_pos: Vec3,
    listener_pos: Vec3,
    listener_right: Vec3,
) -> (f32, f32, f32, f32) {
    let delta = source_pos - listener_pos;
    let dist = delta.length() + 0.65;
    let right_xz = Vec3::new(listener_right.x, 0.0, listener_right.z).normalize_or(Vec3::X);
    let pan = ((delta.x * right_xz.x + delta.z * right_xz.z) / (dist + 0.5)).clamp(-0.88, 0.88);
    let att = (2.2 / (dist * 0.85 + 0.6)).min(1.0);
    let gl = att * (0.5 * (1.0 - pan)).sqrt();
    let gr = att * (0.5 * (1.0 + pan)).sqrt();
    (pan, att, gl, gr)
}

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
    ShuttleDoor {
        opening: bool,
    },
    AirportShuttleRoll,
    RailDoor {
        opening: bool,
    },
    RailRoll,
    LoadingShutter {
        opening: bool,
    },
    Stretcher {
        indoor: bool,
    },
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
    LaundryDrive {
        dry: bool,
    },
    LibraryPress,
    OilseedDrive,
    ConstructionDrive {
        mixer: bool,
    },
    WoodShelf,
    BagRustle,
    LiftPlanter,
    SetPlanter,
    Curtain {
        closing: bool,
    },
    Typing,
    UprightPiano {
        note: u8,
        gain: u8,
    },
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
    AmbientRain {
        indoor: bool,
    },
    AmbientDawnBirds,
    AmbientWind,
    AmbientNightCrickets,
    /// `v50` procedural `48 kHz` 5-stem harmonic adaptive music bed routed through `VenueMixerPreset`
    /// LPF + 4-channel Hadamard FDN reverb (`venue_idx: 0..8`, `mood_idx: 0..4`).
    AdaptiveMusicBed {
        venue_idx: u8,
        mood_idx: u8,
    },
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
        pcm_bank().pcm(self, 0)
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
        .chain((0..8u8).flat_map(|venue_idx| {
            (0..4u8).map(move |mood_idx| Cue::AdaptiveMusicBed {
                venue_idx,
                mood_idx,
            })
        }))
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
            | Cue::AdaptiveMusicBed { .. }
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
        if self.enclosure == 0 {
            return self.cue.samples();
        }
        pcm_bank().pcm(self.cue, self.enclosure)
    }
}

// Index the finite repertoire once. The first bag sound should never
// synthesize the piano, all the broadcasts and every possible room.
#[derive(Default)]
struct Samples {
    dry: OnceLock<Vec<i16>>,
    rooms: [OnceLock<Vec<i16>>; 4],
}

struct SampleBank(BTreeMap<Cue, Samples>);

impl SampleBank {
    fn empty() -> Self {
        Self(cues().map(|cue| (cue, Samples::default())).collect())
    }
    fn pcm(&self, cue: Cue, enclosure: u8) -> &[i16] {
        let slot = &self.0[&cue];
        let dry = slot.dry.get_or_init(|| synthesize(cue));
        if !(1..=4).contains(&enclosure) || is_dry_only(cue) {
            return dry;
        }
        slot.rooms[usize::from(enclosure - 1)].get_or_init(|| early_reflections(dry, enclosure))
    }
}

fn pcm_bank() -> &'static SampleBank {
    static BANK: OnceLock<SampleBank> = OnceLock::new();
    BANK.get_or_init(SampleBank::empty)
}

// These 17, 41 and 66 ms first reflections are an original room treatment.
// The raw impact and its onset are retained even at full enclosure.
pub(crate) const REFLECTION_17MS_SAMPLES: usize = (RATE as usize * 17) / 1000;
pub(crate) const REFLECTION_41MS_SAMPLES: usize = (RATE as usize * 41) / 1000;
pub(crate) const REFLECTION_66MS_SAMPLES: usize = (RATE as usize * 66) / 1000;

fn early_reflections(dry: &[i16], bin: u8) -> Vec<i16> {
    let mut mix = vec![0i32; dry.len() + REFLECTION_66MS_SAMPLES];
    for (delay, gain) in [
        (0, 256),
        (REFLECTION_17MS_SAMPLES, 9 * i32::from(bin)),
        (REFLECTION_41MS_SAMPLES, 5 * i32::from(bin)),
        (REFLECTION_66MS_SAMPLES, 3 * i32::from(bin)),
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
fn impact_at_rate(
    out: &mut [i32],
    start: usize,
    length: usize,
    frequency: u32,
    gain: i32,
    grit: i32,
    rate: u32,
) {
    if length == 0 {
        return;
    }
    let attack_len = 36 * (rate / 24_000).max(1) as i32;
    let mut noise = frequency.wrapping_mul(2654435761);
    let mut smooth = 0;
    for (i, sample) in out.iter_mut().skip(start).take(length).enumerate() {
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        smooth = (smooth * 3 + (noise >> 16) as i32 - 32768) / 4;
        let phase = (i as u32 * frequency * 2 % rate) as i32;
        let triangle = ((phase - rate as i32 / 2).abs() * 4 - rate as i32) / 2;
        let env = ((length - i) * 256 / length) as i32;
        let attack = (i as i32).min(attack_len);
        let wave = (triangle * (100 - grit) + smooth * grit) / 100;
        *sample += ((i64::from(wave) * i64::from(gain * attack) * i64::from(env * env))
            / (100 * i64::from(attack_len) * 65536)) as i32;
    }
}

fn impact(out: &mut [i32], start: usize, length: usize, frequency: u32, gain: i32, grit: i32) {
    impact_at_rate(
        out,
        start * RATE_SCALE,
        length * RATE_SCALE,
        frequency,
        gain,
        grit,
        RATE,
    );
}

fn upsample_2x(src: &[i16]) -> Vec<i16> {
    if src.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(src.len() * 2);
    for w in src.windows(2) {
        out.push(w[0]);
        out.push(((i32::from(w[0]) + i32::from(w[1])) / 2) as i16);
    }
    if let Some(&last) = src.last() {
        out.push(last);
        out.push(last / 2);
    }
    out
}

// A moving fold has a sustained body. A train of short impact attacks
// sounds like taps, especially with the first room reflection. Sweep two
// low passes with pressure, then subtract the slower movement. Drive the
// grain envelope from the same fibres as the sound so they move together.
fn friction(out: &mut [i32], strokes: &[(u32, usize, usize, f32, f32)]) {
    const MS: usize = RATE as usize / 1000;
    for &(mut seed, start, length, brightness, level) in strokes {
        let (mut fast, mut body, mut bass, mut texture) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
        let len = length * MS;
        let from = start * MS;
        for (i, sample) in out[from..from + len].iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed >> 16) as f32 - 32768.0;
            let t = i as f32 / (len - 1) as f32;
            let h = (t / 0.35).min((1.0 - t) / 0.65);
            let pressure = h * h * (3.0 - 2.0 * h);
            let k = brightness * (0.66 + 0.34 * pressure);
            fast += k * (white - fast);
            body += k * (fast - body);
            bass += 0.26 * k * (body - bass);
            texture += 0.004 * (white - texture);
            let grain = 0.58 + (texture.abs() * 0.00055).min(1.25);
            *sample += ((body - bass) * level * pressure * grain) as i32;
        }
    }
}

fn synthesize(cue: Cue) -> Vec<i16> {
    if let Cue::Broadcast(station, gain) = cue {
        return super::television::station_audio(station, gain);
    }
    if let Cue::UprightPiano { note, gain } = cue {
        let pcm_24k = upright_host::note_samples(note, gain);
        return upsample_2x(&pcm_24k);
    }
    if let Cue::AdaptiveMusicBed {
        venue_idx,
        mood_idx,
    } = cue
    {
        return synthesize_adaptive_music_bed(venue_idx, mood_idx);
    }
    let mut out = vec![
        0;
        RATE_SCALE
            * if matches!(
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
            let ramp = 4_800 * RATE_SCALE;
            let fade_len = 1_500 * RATE_SCALE;
            for (i, sample) in out.iter_mut().enumerate() {
                phase = (phase + 25 + i.min(ramp) as u32 * rise / ramp as u32) % RATE;
                let fundamental = (phase as i32 - RATE as i32 / 2).abs() / 11 - 545;
                let fade = i.min((length - 1 - i) / 3).min(fade_len) as i32;
                *sample = fundamental * fade / fade_len as i32;
            }
            impact(&mut out, 0, 2_050, 167, 17, 45);
            for (at, pitch) in [(5_800, 77), (11_400, 66), (17_600, 73)] {
                impact(&mut out, at, 3_350, pitch, if mixer { 5 } else { 16 }, 84);
            }
        }
        Cue::OilseedDrive => {
            let length = out.len();
            let mut shaft = 0u32;
            let spin_lim = 6_200 * RATE_SCALE;
            let fade_lim = 1_800 * RATE_SCALE;
            for (i, sample) in out.iter_mut().enumerate() {
                let spinup = i.min(spin_lim) as u32;
                shaft = (shaft + 27 + spinup * 43 / spin_lim as u32) % RATE;
                let motor = (shaft as i32 - RATE as i32 / 2).abs() / 6 - 1000;
                let ribs = ((shaft * 3 % RATE) as i32 - RATE as i32 / 2).abs() / 17 - 352;
                let fade = i.min((length - 1 - i) / 2).min(fade_lim) as i32;
                *sample = (motor + ribs) * fade / fade_lim as i32;
            }
            impact(&mut out, 0, 1_640, 324, 18, 42);
            impact(&mut out, 6_120, 8_400, 74, 11, 81);
        }
        Cue::LibraryPress => {
            let skip_n = 900 * RATE_SCALE;
            let take_n = 21_500 * RATE_SCALE;
            let fade_lim = 950 * RATE_SCALE;
            for (index, sample) in out.iter_mut().enumerate().skip(skip_n).take(take_n) {
                let elapsed = index - skip_n;
                let phase = (elapsed as u32 * 143
                    + (elapsed as u32 / (24 * RATE_SCALE as u32)) * 11)
                    % RATE;
                let pulse = (phase as i32 - RATE as i32 / 2).abs() / 13 - 455;
                let fade = elapsed.min(take_n - 1 - elapsed).min(fade_lim) as i32;
                *sample = pulse * fade / fade_lim as i32;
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
            let ramp = 5_400 * RATE_SCALE as u32;
            let win_lim = 1_440 * RATE_SCALE;
            for (i, sample) in out.iter_mut().enumerate() {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                airflow = (11 * airflow + (noise >> 16) as i32 - 32_768) / 12;
                phase = (phase + 32 + target_hz * (i as u32).min(ramp) / ramp) % RATE;
                let motor = (phase as i32 - RATE as i32 / 2).abs() / 9 - 667;
                let air = airflow / if dry { 14 } else { 29 };
                let window = i.min(length - 1 - i).min(win_lim) as i32;
                *sample = (motor + air) * window / win_lim as i32;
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
            let fade_lim = 950 * RATE_SCALE;
            for (index, sample) in out.iter_mut().enumerate() {
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                low = (15 * low + (noise >> 16) as i32 - 32768) / 16;
                let phase = (index as u32 * 42 % RATE) as i32;
                let traction = (phase - RATE as i32 / 2).abs() / 14 - 424;
                let fade = index.min(n - 1 - index).min(fade_lim) as i32;
                *sample = (traction + low / 13) * fade / fade_lim as i32;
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
            let fade_lim = 720 * RATE_SCALE;
            for (index, sample) in out.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                tire = (7 * tire + (seed >> 16) as i32 - 32768) / 8;
                let crank = (index as u32 * 73 % RATE) as i32;
                let motor = ((crank - RATE as i32 / 2).abs() - 6000) / 19;
                let fade = index.min(n - 1 - index).min(fade_lim) as i32;
                *sample = (motor + tire / 12) * fade / fade_lim as i32;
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
        Cue::Broadcast(_, _) | Cue::UprightPiano { .. } | Cue::AdaptiveMusicBed { .. } => {
            unreachable!()
        }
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
        // Seed, onset and length in milliseconds, filter coefficient, gain.
        // Brief irregular creases over the longer fold of the paper.
        Cue::BagRustle => friction(
            &mut out,
            &[
                (110, 0, 156, 0.158, 0.15),
                (120, 18, 75, 0.42, 0.055),
                (4, 38, 12, 0.74, 0.055),
                (192, 53, 37, 0.57, 0.044),
                (787, 69, 9, 0.5, 0.083),
                (212, 81, 123, 0.28, 0.08),
                (283, 86, 23, 0.43, 0.076),
                (94, 127, 23, 0.6, 0.048),
                (225, 149, 49, 0.41, 0.04),
            ],
        ),
        Cue::ShelfToBag | Cue::ShelfHandling => {
            // The hand takes the load, then slides away. Only a unit
            // stowed in the bag makes the final impact.
            friction(
                &mut out,
                &[
                    (143, 0, 117, 0.053, 0.298),
                    (178, 6, 194, 0.18, 0.137),
                    (237, 20, 87, 0.041, 0.32),
                    (239, 76, 210, 0.12, 0.114),
                    (961, 77, 34, 0.4, 0.043),
                    (24, 146, 50, 0.4, 0.039),
                    (316, 185, 142, 0.23, 0.045),
                ],
            );
            if cue == Cue::ShelfToBag {
                impact(&mut out, STOW_ONSET, 2080, 112, 15, 66);
                impact(&mut out, STOW_ONSET + 200, 1240, 455, 9, 90);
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
            let fade_lim = 3_200 * RATE_SCALE;
            let mut prev = 0i32;
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                let hp = (white - prev) / 2;
                prev = white;
                let env =
                    (i.min(len - 1 - i).min(fade_lim) as f32 / fade_lim as f32).clamp(0.0, 1.0);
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
            let fade_lim = 4_200 * RATE_SCALE;
            for (i, s) in out.iter_mut().enumerate() {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * 3 + white) / 4;
                let bp = (white - lp) / 2 + lp / 4;
                let env =
                    (i.min(len - 1 - i).min(fade_lim) as f32 / fade_lim as f32).clamp(0.0, 1.0);
                *s = (bp as f32 * 0.082 * env) as i32;
            }
        }
        Cue::ToiletFlush => {
            // Chrome lever click + downward swirling water flush.
            impact(&mut out, 0, 1_100, 940, 20, 32);
            let mut rng = 0x47E3_2189_u32;
            let mut lp = 0i32;
            let len = out.len();
            let start = 1_400 * RATE_SCALE;
            for (i, s) in out.iter_mut().enumerate().skip(start) {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = ((rng >> 16) as i32) - 32_768;
                lp = (lp * 5 + white) / 6;
                let t = (i - start) as f32 / (len - start) as f32;
                let env = (t * 4.0).min(1.0) * (1.0 - t).powf(0.75);
                *s += (lp as f32 * 0.11 * env) as i32;
            }
        }
        // Broad, darker sleeve sweep with a weaker trailing stroke.
        Cue::ClothRustle => friction(
            &mut out,
            &[
                (218, 0, 286, 0.12, 0.121),
                (319, 49, 186, 0.19, 0.047),
                (687, 176, 183, 0.066, 0.09),
            ],
        ),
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
                (
                    4_800usize * RATE_SCALE,
                    2_800usize * RATE_SCALE,
                    2_450.0_f32,
                    3_150.0_f32,
                ),
                (9_600 * RATE_SCALE, 2_200 * RATE_SCALE, 2_900.0, 2_380.0),
                (21_000 * RATE_SCALE, 3_000 * RATE_SCALE, 2_600.0, 3_350.0),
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
            for &(start, dur) in &[
                (4_000usize * RATE_SCALE, 8_000usize * RATE_SCALE),
                (17_500 * RATE_SCALE, 9_500 * RATE_SCALE),
            ] {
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

fn wave_stereo(samples: &[i16], gains: [f32; 2]) -> AudioSource {
    let channels: u16 = 2;
    let byte_rate = RATE * u32::from(channels) * 2;
    let block_align = channels * 2;
    let len = samples.len() as u32 * u32::from(channels) * 2;
    let mut wav = Vec::with_capacity(44 + len as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend(byte_rate.to_le_bytes());
    wav.extend(block_align.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(len.to_le_bytes());
    if gains == [1.; 2] {
        for &s in samples {
            let b = s.to_le_bytes();
            wav.extend(b);
            wav.extend(b);
        }
    } else {
        for &s in samples {
            for gain in gains {
                let n = (f32::from(s) * gain).round() as i16;
                wav.extend(n.to_le_bytes());
            }
        }
    }
    AudioSource { bytes: wav.into() }
}

/// Encode true stereo `48 kHz` linear `f32` channels (`[-1, 1]`) into a 16-bit PCM `AudioSource` (`0` clipping).
pub fn wave_stereo_lr(left: &[f32], right: &[f32]) -> AudioSource {
    let n = left.len().min(right.len());
    let channels: u16 = 2;
    let byte_rate = RATE * u32::from(channels) * 2;
    let block_align = channels * 2;
    let len = n as u32 * u32::from(channels) * 2;
    let mut wav = Vec::with_capacity(44 + len as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend(byte_rate.to_le_bytes());
    wav.extend(block_align.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(len.to_le_bytes());
    for (&l, &r) in left[..n].iter().zip(&right[..n]) {
        let sl = (l.clamp(-0.999, 0.999) * 32766.0).round() as i16;
        let sr = (r.clamp(-0.999, 0.999) * 32766.0).round() as i16;
        wav.extend(sl.to_le_bytes());
        wav.extend(sr.to_le_bytes());
    }
    AudioSource { bytes: wav.into() }
}

fn fnv1a_utterance_sig(npc_stable_id: u64, utterance: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ npc_stable_id.rotate_left(17);
    for b in utterance.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h.max(1)
}

#[derive(Resource, Default)]
pub(crate) struct Sounds(BTreeMap<Sound, Handle<AudioSource>>);

/// Synthesize a click-free Hann-windowed `48 kHz` adaptive 5-stem music grain routed through the
/// exact [`VenueAcousticClass`] Hadamard FDN reverb + LPF mixer (`0` clipping, `<= 1_550` i16 peak
/// preserving `-9.0 dBFS` dual-GPU capture headroom).
pub fn synthesize_adaptive_music_bed(venue_idx: u8, mood_idx: u8) -> Vec<i16> {
    let venue = VenueAcousticClass::ALL[usize::from(venue_idx) % VenueAcousticClass::ALL.len()];
    let (hour, weather, shock) = match mood_idx % 4 {
        0 => (6.2_f32, WeatherKind::Clear, 0.0_f32),
        1 => (13.0_f32, WeatherKind::Clear, 0.0_f32),
        2 => (20.5_f32, WeatherKind::Overcast, 0.0_f32),
        _ => (17.5_f32, WeatherKind::Storm, 0.85_f32),
    };
    let preset = venue.preset();
    let mix = AdaptiveMusicStemMix::evaluate_for_venue(hour, weather, shock, venue, None);
    let len = 33_600 * RATE_SCALE; // 1.40 s @ 48 kHz
    let mut reverb = StereoFdnReverb::new();
    let mut lpf_l = OnePoleLpf::default();
    let mut lpf_r = OnePoleLpf::default();
    let mut out = Vec::with_capacity(len);
    let denom = (len.saturating_sub(1)).max(1) as f32;
    for i in 0..len {
        let phase_s = i as f64 / f64::from(SAMPLE_RATE_HZ);
        let (l, r) = mix.render_stereo_frame(phase_s, preset, &mut reverb, &mut lpf_l, &mut lpf_r);
        let mono = 0.5 * (l + r);
        let hann = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / denom).cos());
        // Keep ambient music bed smoothly bounded (<= 1_550 peak, 0 clipping) alongside foley/voices.
        let sample = (mono * hann * 3_600.0).round().clamp(-1_550.0, 1_550.0) as i16;
        out.push(sample);
    }
    out
}

/// Map live `Expedition` venue / procedural interior / building kind onto exact `VenueAcousticClass`.
pub fn classify_live_venue(expedition: &Expedition) -> VenueAcousticClass {
    use crate::assembly_view::proc_interior::ProcInteriorPreset;
    if let Some(cfg) = expedition.proc_interior {
        return match cfg.preset {
            ProcInteriorPreset::AlpineRefuge
            | ProcInteriorPreset::AlpinePilgrim
            | ProcInteriorPreset::GlacialLake => VenueAcousticClass::AlpineGlacier,
            ProcInteriorPreset::BearKitchen
            | ProcInteriorPreset::BurgerFrontier
            | ProcInteriorPreset::BasaltHearth => VenueAcousticClass::TavernPub,
            ProcInteriorPreset::LegendSanctuary
            | ProcInteriorPreset::ViceroyVault
            | ProcInteriorPreset::GlacierCellar => VenueAcousticClass::CathedralCastle,
            ProcInteriorPreset::AtelierEmporium
            | ProcInteriorPreset::CellistCube
            | ProcInteriorPreset::TinkererLoft => VenueAcousticClass::Atelier,
            ProcInteriorPreset::KonbiniInterior | ProcInteriorPreset::NuclearTwin => {
                VenueAcousticClass::MarketHall
            }
            ProcInteriorPreset::RailwayArchReuse => VenueAcousticClass::SubwayTransit,
            ProcInteriorPreset::DesertRiad => VenueAcousticClass::Domestic,
            ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::CharacterCast => {
                VenueAcousticClass::CivicPlaza
            }
        };
    }
    match expedition.world.active_building_kind() {
        Some(
            BuildingKind::House
            | BuildingKind::Apartment
            | BuildingKind::Hotel
            | BuildingKind::Motel,
        ) => VenueAcousticClass::Domestic,
        Some(BuildingKind::Shop) => VenueAcousticClass::MarketHall,
        Some(BuildingKind::Workshop) => VenueAcousticClass::Atelier,
        Some(BuildingKind::Civic) => VenueAcousticClass::CathedralCastle,
        Some(BuildingKind::Hospital) => VenueAcousticClass::MarketHall,
        Some(BuildingKind::Outpost(_)) => VenueAcousticClass::TavernPub,
        None => {
            if expedition.world.player_level() < 0 {
                VenueAcousticClass::SubwayTransit
            } else {
                VenueAcousticClass::CivicPlaza
            }
        }
    }
}

pub(crate) fn venue_index(venue: VenueAcousticClass) -> u8 {
    match venue {
        VenueAcousticClass::Domestic => 0,
        VenueAcousticClass::TavernPub => 1,
        VenueAcousticClass::Atelier => 2,
        VenueAcousticClass::MarketHall => 3,
        VenueAcousticClass::CivicPlaza => 4,
        VenueAcousticClass::CathedralCastle => 5,
        VenueAcousticClass::SubwayTransit => 6,
        VenueAcousticClass::AlpineGlacier => 7,
    }
}

pub(crate) fn music_mood_index(hour: f32, weather: WeatherKind, supply_shock_01: f32) -> u8 {
    if supply_shock_01 > 0.35 || matches!(weather, WeatherKind::Storm) {
        3
    } else if (5.0..=9.5).contains(&hour) {
        0
    } else if (9.5..18.0).contains(&hour) {
        1
    } else {
        2
    }
}

/// Live `v49`–`v50` 3D positional room-acoustics & adaptive multi-stem venue mixer bridging
/// `sandbox_world::acoustics_3d` (`VenueAcousticClass`, `VenueMixerPreset`, `AdaptiveMusicStemMix`,
/// Sabine/Eyring RT60, occlusion, and binaural ILD/ITD) into Bevy playback & `MovieCapture`.
#[derive(Resource)]
pub struct LiveAcoustics3dState {
    indoor_wood_room: AcousticObvh,
    indoor_stone_hall: AcousticObvh,
    outdoor_plaza: AcousticObvh,
    venue_obvhs: [AcousticObvh; 8],
    pub active_venue: VenueAcousticClass,
    pub active_preset: VenueMixerPreset,
    pub active_music_mix: AdaptiveMusicStemMix,
    pub active_room_label: String,
    pub latest_state: SourceAcousticState,
    pub transition_bus: InteriorTransitionDspBus,
    controls_remaining_s: f32,
    pub doorway_transitions_count: u32,
    pub latest_voice_clip: Option<SpatialDialogueVoiceClip>,
    pub last_voiced_utterance_sig: u64,
    pub dialogue_voices_synthesized: u32,
    pub cocktail_mixer: CocktailPartyVoiceMixer,
    pub latest_cocktail_clip: Option<CocktailPartyMixClip>,
    pub cocktail_mixes_synthesized: u32,
    pub latest_doppler_clip: Option<DopplerVehiclePassbyClip>,
    pub doppler_passbys_synthesized: u32,
    pub last_doppler_contract_key: u64,
    // `v53` Priority `3` (`T5`): Vertical HRTF pinna elevation notch (`-40..+45 deg`: `-2.60 m`
    // root cellar vs `0 m` plaza vs `+3.20 m` hayloft) & two-room Eyring coupled-aperture reverb!
    pub hrtf_filter: HrtfPinnaElevationFilter,
    pub coupled_cellar_bus: CoupledApertureReverbBus,
    pub coupled_cathedral_bus: CoupledApertureReverbBus,
    pub latest_pinna_elevation_deg: f32,
    pub latest_pinna_notch_hz: f32,
    pub latest_coupled_early_rt60_s: f32,
    pub latest_coupled_late_rt60_s: f32,
    pub latest_coupled_kappa: f32,
}

impl Default for LiveAcoustics3dState {
    fn default() -> Self {
        let indoor_wood_room = acoustics_3d::build_interior_room_obvh(
            [0.0, 0.0],
            0.0,
            5.5,
            3.2,
            5.0,
            AcousticMaterial::Wood,
            AcousticMaterial::Wood,
            true,
        );
        let indoor_stone_hall = acoustics_3d::build_interior_room_obvh(
            [0.0, 0.0],
            0.0,
            7.5,
            4.4,
            7.0,
            AcousticMaterial::Stone,
            AcousticMaterial::Stone,
            true,
        );
        let outdoor_plaza = acoustics_3d::build_plaza_to_tavern_scene();
        let venue_obvhs = VenueAcousticClass::ALL.map(VenueAcousticClass::build_obvh);
        let init_pose =
            ListenerPose::looking_along(AcVec3::new(-4.5, 1.55, 0.0), AcVec3::new(1.0, 0.0, 0.0));
        let latest_state = outdoor_plaza.evaluate_source(
            init_pose,
            AcousticSourceInput {
                source_id: 0,
                position: AcVec3::new(-2.0, 1.4, 0.5),
                gain: 1.0,
            },
        );
        let active_venue = VenueAcousticClass::CivicPlaza;
        let active_preset = active_venue
            .preset()
            .blend_with_live_state(&latest_state, 0.45);
        let active_music_mix = AdaptiveMusicStemMix::evaluate_for_venue(
            12.0,
            WeatherKind::Clear,
            0.0,
            active_venue,
            Some(active_preset.enclosure_factor),
        );
        let mut transition_bus = InteriorTransitionDspBus::new(active_venue);
        transition_bus.set_target_occlusion_db(latest_state.occlusion_db);
        transition_bus.update_music_context(12.0, WeatherKind::Clear, 0.0);
        let hrtf_filter = HrtfPinnaElevationFilter::new(0.0, 0.0);
        let coupled_cellar_bus = CoupledApertureReverbBus::new(
            CoupledRoomSpec::STONE_ROOT_CELLAR,
            CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM,
            0.95,
        );
        let coupled_cathedral_bus = CoupledApertureReverbBus::new(
            CoupledRoomSpec::CATHEDRAL_HALL,
            CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM,
            2.10,
        );
        let init_notch = hrtf_filter.notch_center_hz;
        let init_early = coupled_cellar_bus.rt60_early_s;
        let init_late = coupled_cellar_bus.rt60_coupled_late_s;
        let init_kappa = coupled_cellar_bus.kappa;
        Self {
            indoor_wood_room,
            indoor_stone_hall,
            outdoor_plaza,
            venue_obvhs,
            active_venue,
            active_preset,
            active_music_mix,
            active_room_label: "Outdoor Plaza".to_string(),
            latest_state,
            transition_bus,
            controls_remaining_s: 0.35,
            doorway_transitions_count: 0,
            latest_voice_clip: None,
            last_voiced_utterance_sig: 0,
            dialogue_voices_synthesized: 0,
            cocktail_mixer: CocktailPartyVoiceMixer::new(),
            latest_cocktail_clip: None,
            cocktail_mixes_synthesized: 0,
            latest_doppler_clip: None,
            doppler_passbys_synthesized: 0,
            last_doppler_contract_key: 0,
            hrtf_filter,
            coupled_cellar_bus,
            coupled_cathedral_bus,
            latest_pinna_elevation_deg: 0.0,
            latest_pinna_notch_hz: init_notch,
            latest_coupled_early_rt60_s: init_early,
            latest_coupled_late_rt60_s: init_late,
            latest_coupled_kappa: init_kappa,
        }
    }
}

impl LiveAcoustics3dState {
    /// Evaluate real `acoustics_3d` Sabine/Eyring RT60, occlusion, and binaural cues for an
    /// active indoor or outdoor room and source offset relative to the listener.
    pub fn evaluate_live_acoustics_for_cue(
        &mut self,
        indoors: bool,
        stone_interior: bool,
        listener_pos: Vec3,
        listener_fwd: Vec3,
        source_pos: Vec3,
    ) -> SourceAcousticState {
        let (obvh, label, base_listener, venue) = match (indoors, stone_interior) {
            (true, true) => (
                &self.indoor_stone_hall,
                "Stone Hall",
                AcVec3::new(0.0, 1.55, 0.8),
                VenueAcousticClass::MarketHall,
            ),
            (true, false) => (
                &self.indoor_wood_room,
                "Timber Interior",
                AcVec3::new(0.0, 1.55, 0.5),
                VenueAcousticClass::Domestic,
            ),
            (false, _) => (
                &self.outdoor_plaza,
                "Outdoor Plaza",
                AcVec3::new(-4.5, 1.55, 0.0),
                VenueAcousticClass::CivicPlaza,
            ),
        };
        let rel = source_pos - listener_pos;
        let src_ac = AcVec3::new(
            base_listener.x + rel.x.clamp(-6.5, 6.5),
            (base_listener.y + rel.y.clamp(-1.2, 2.2)).max(0.2),
            base_listener.z + rel.z.clamp(-6.5, 6.5),
        );
        let fwd_ac = AcVec3::new(listener_fwd.x, listener_fwd.y, listener_fwd.z);
        let pose = ListenerPose::looking_along(base_listener, fwd_ac);
        let st = obvh.evaluate_source(
            pose,
            AcousticSourceInput {
                source_id: 1,
                position: src_ac,
                gain: 1.0,
            },
        );
        self.active_venue = venue;
        self.active_preset = venue.preset().blend_with_live_state(&st, 0.50);
        if self.active_room_label != label {
            self.active_room_label = label.to_string();
        }
        self.latest_state = st;
        self.update_vertical_hrtf_and_coupled_aperture(rel, listener_fwd, venue, true);
        st
    }

    /// Evaluate full `v50` `VenueAcousticClass` OBVH raytracing, blended [`VenueMixerPreset`] DSP
    /// parameters, and normalized 5-stem [`AdaptiveMusicStemMix`] for the active world venue.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_live_venue_acoustics_and_music(
        &mut self,
        venue: VenueAcousticClass,
        listener_pos: Vec3,
        listener_fwd: Vec3,
        source_pos: Vec3,
        world_hour: f32,
        weather: WeatherKind,
        supply_shock_01: f32,
    ) -> (SourceAcousticState, VenueMixerPreset, AdaptiveMusicStemMix) {
        let v_idx = usize::from(venue_index(venue));
        let obvh = &self.venue_obvhs[v_idx];
        let base_listener = match venue {
            VenueAcousticClass::CivicPlaza => AcVec3::new(-4.5, 1.55, 0.0),
            VenueAcousticClass::AlpineGlacier => AcVec3::new(0.0, 1.60, 0.0),
            _ => AcVec3::new(0.0, 1.55, 0.6),
        };
        let rel = source_pos - listener_pos;
        let src_ac = AcVec3::new(
            base_listener.x + rel.x.clamp(-6.5, 6.5),
            (base_listener.y + rel.y.clamp(-1.2, 2.2)).max(0.2),
            base_listener.z + rel.z.clamp(-6.5, 6.5),
        );
        let fwd_ac = AcVec3::new(listener_fwd.x, listener_fwd.y, listener_fwd.z);
        let pose = ListenerPose::looking_along(base_listener, fwd_ac);
        let st = obvh.evaluate_source(
            pose,
            AcousticSourceInput {
                source_id: 1,
                position: src_ac,
                gain: 1.0,
            },
        );
        let prev_venue = self.active_venue;
        if venue != prev_venue {
            self.transition_bus.begin_transition(venue, 0.38);
            self.doorway_transitions_count = self.doorway_transitions_count.saturating_add(1);
        }
        self.transition_bus.set_target_occlusion_db(st.occlusion_db);
        self.transition_bus
            .update_music_context(world_hour, weather, supply_shock_01);
        // Cues in the same frame all hear the same doorway position.
        self.controls_remaining_s = if venue != prev_venue {
            0.38 + 0.35
        } else {
            self.controls_remaining_s.max(0.35)
        };
        self.active_venue = venue;
        self.active_preset = venue.preset().blend_with_live_state(&st, 0.50);
        self.publish_controls();
        let label = venue.label();
        if self.active_room_label != label {
            self.active_room_label = label.to_string();
        }
        self.latest_state = st;
        self.update_vertical_hrtf_and_coupled_aperture(rel, listener_fwd, venue, true);
        (st, self.active_preset, self.active_music_mix)
    }

    /// Retune the live vertical [`HrtfPinnaElevationFilter`] (`-40..+45 deg`: `-2.60 m` root
    /// cellar vs `0.0 m` street vs `+3.20 m` barn hayloft) and update the active two-room
    /// [`CoupledApertureReverbBus`] (`STONE_ROOT_CELLAR` or `CATHEDRAL_HALL` <-> `DAMPED_HOMESTEAD_ROOM`).
    pub fn update_vertical_hrtf_and_coupled_aperture(
        &mut self,
        rel_source: Vec3,
        listener_fwd: Vec3,
        venue: VenueAcousticClass,
        aperture_open: bool,
    ) {
        let horiz = Vec2::new(rel_source.x, rel_source.z).length().max(0.35);
        let elev_deg = elevation_deg_from_vertical_offset(rel_source.y, horiz);
        let fwd_xz = Vec2::new(listener_fwd.x, listener_fwd.z).normalize_or_zero();
        let right_xz = Vec2::new(-fwd_xz.y, fwd_xz.x);
        let rel_xz = Vec2::new(rel_source.x, rel_source.z);
        let az_rad = if rel_xz.length_squared() > 1.0e-4 && fwd_xz.length_squared() > 1.0e-4 {
            rel_xz.dot(right_xz).atan2(rel_xz.dot(fwd_xz))
        } else {
            0.0
        };
        self.hrtf_filter.set_direction(elev_deg, az_rad);
        self.latest_pinna_elevation_deg = self.hrtf_filter.elevation_deg;
        self.latest_pinna_notch_hz = self.hrtf_filter.notch_center_hz;

        let is_cathedral = matches!(
            venue,
            VenueAcousticClass::CathedralCastle | VenueAcousticClass::SubwayTransit
        );
        if is_cathedral {
            self.coupled_cathedral_bus
                .set_aperture_area(if aperture_open { 2.10 } else { 0.15 });
            self.latest_coupled_early_rt60_s = self.coupled_cathedral_bus.rt60_early_s;
            self.latest_coupled_late_rt60_s = self.coupled_cathedral_bus.rt60_coupled_late_s;
            self.latest_coupled_kappa = self.coupled_cathedral_bus.kappa;
        } else {
            let cellar_ap = if !aperture_open {
                0.08
            } else if rel_source.y <= -1.2 {
                1.35
            } else {
                0.95
            };
            self.coupled_cellar_bus.set_aperture_area(cellar_ap);
            self.latest_coupled_early_rt60_s = self.coupled_cellar_bus.rt60_early_s;
            self.latest_coupled_late_rt60_s = self.coupled_cellar_bus.rt60_coupled_late_s;
            self.latest_coupled_kappa = self.coupled_cellar_bus.kappa;
        }
    }

    /// Process a stereo `48 kHz` audio frame through the live vertical pinna notch filter and
    /// active coupled-aperture diffraction reverb bus (`0` clicks, `0` clipping, `0` NaN/denormals).
    #[inline]
    pub fn process_vertical_hrtf_and_coupled_stereo(
        &mut self,
        in_l: f32,
        in_r: f32,
        coupled_wet_mix: f32,
    ) -> (f32, f32) {
        let (hl, hr) = self.hrtf_filter.process_stereo(in_l, in_r);
        let wet = coupled_wet_mix.clamp(0.0, 0.65);
        if wet <= 1.0e-4 {
            return (hl.clamp(-0.99, 0.99), hr.clamp(-0.99, 0.99));
        }
        let (cl, cr) = if matches!(
            self.active_venue,
            VenueAcousticClass::CathedralCastle | VenueAcousticClass::SubwayTransit
        ) {
            self.coupled_cathedral_bus.process_stereo(hl, hr)
        } else {
            self.coupled_cellar_bus.process_stereo(hl, hr)
        };
        let dry = 1.0 - wet * 0.45;
        (
            (hl * dry + cl * wet).clamp(-0.99, 0.99),
            (hr * dry + cr * wet).clamp(-0.99, 0.99),
        )
    }

    /// Concise HRTF pinna notch & coupled-aperture RT60 summary for Tab `5/5` HUD.
    pub fn hrtf_coupled_hud_summary(&self) -> String {
        format!(
            "HRTF {:+.0}deg->{:.2}kHz | Coupled RT60 {:.2}s/{:.2}s (k={:.2})",
            self.latest_pinna_elevation_deg,
            self.latest_pinna_notch_hz / 1000.0,
            self.latest_coupled_early_rt60_s,
            self.latest_coupled_late_rt60_s,
            self.latest_coupled_kappa,
        )
    }

    fn publish_controls(&mut self) {
        let snapshot = self.transition_bus.snapshot();
        self.active_preset.direct_lpf_hz = snapshot.direct_lpf_hz;
        self.active_preset.reflection_damping_hz = snapshot.reflection_damping_hz;
        self.active_preset.early_reflection_gain = snapshot.early_reflection_gain;
        self.active_preset.rt60_s = snapshot.rt60_s;
        self.active_preset.reverb_wet_gain = snapshot.reverb_wet_gain;
        self.active_preset.enclosure_factor = snapshot.enclosure_factor;
        self.active_music_mix = snapshot.stem_mix;
    }

    fn advance_room(&mut self, dt: f32) {
        if self.controls_remaining_s > 0.0 && dt.is_finite() && dt > 0.0 {
            let elapsed = self.controls_remaining_s.min(dt);
            self.transition_bus.advance_controls(elapsed);
            self.controls_remaining_s -= elapsed;
            self.publish_controls();
        }
    }

    /// Synthesize spatialized `48 kHz` stereo procedural formant dialogue speech coupled to
    /// [`ResidentDNA`], live `24`-channel ARKit FACS jaw/lip weights, and 3D OBVH room acoustics.
    #[allow(clippy::too_many_arguments)]
    pub fn synthesize_live_dialogue_voice(
        &mut self,
        dna: &ResidentDNA,
        utterance: &str,
        venue: VenueAcousticClass,
        listener_pos: Vec3,
        listener_fwd: Vec3,
        speaker_pos: Vec3,
    ) -> &SpatialDialogueVoiceClip {
        let v_idx = usize::from(venue_index(venue));
        let obvh = &self.venue_obvhs[v_idx];
        let base_listener = match venue {
            VenueAcousticClass::CivicPlaza => AcVec3::new(-4.5, 1.55, 0.0),
            VenueAcousticClass::AlpineGlacier => AcVec3::new(0.0, 1.60, 0.0),
            _ => AcVec3::new(0.0, 1.55, 0.6),
        };
        let rel = speaker_pos - listener_pos;
        let raw_x = base_listener.x + rel.x.clamp(-6.5, 6.5);
        // Keep outdoor `CivicPlaza` interlocutors on the open plaza side (`x <= -0.65`) of
        // `build_plaza_to_tavern_scene()` (`x = 0.0` masonry facade) rather than behind the wall.
        let clamped_x = if venue == VenueAcousticClass::CivicPlaza {
            (base_listener.x + rel.x.clamp(-4.5, 3.85)).min(-0.65)
        } else {
            raw_x
        };
        let src_ac = AcVec3::new(
            clamped_x,
            (base_listener.y + rel.y.clamp(-1.2, 2.2)).max(0.2),
            base_listener.z + rel.z.clamp(-6.5, 6.5),
        );
        let fwd_ac = AcVec3::new(listener_fwd.x, listener_fwd.y, listener_fwd.z);
        let pose = ListenerPose::looking_along(base_listener, fwd_ac);
        let clip =
            acoustics_3d::synthesize_spatial_dialogue_voice_48k(dna, utterance, obvh, pose, src_ac);
        self.dialogue_voices_synthesized = self.dialogue_voices_synthesized.saturating_add(1);
        self.latest_voice_clip.insert(clip)
    }

    /// Synthesize a multi-speaker (`2..=6` voices) `48 kHz` cocktail-party mix with `-8.50 dB`
    /// focus-speaker sidechain ducking (`max_gain_step <= 0.005`, `0` clicks/clipping).
    pub fn synthesize_live_cocktail_party_mix(
        &mut self,
        speakers: &[(ResidentDNA, String, Vec3, bool, f32)],
        venue: VenueAcousticClass,
        listener_pos: Vec3,
        listener_fwd: Vec3,
    ) -> &CocktailPartyMixClip {
        let v_idx = usize::from(venue_index(venue));
        let obvh = &self.venue_obvhs[v_idx];
        let base_listener = match venue {
            VenueAcousticClass::CivicPlaza => AcVec3::new(-4.5, 1.55, 0.0),
            VenueAcousticClass::AlpineGlacier => AcVec3::new(0.0, 1.60, 0.0),
            _ => AcVec3::new(0.0, 1.55, 0.6),
        };
        let inputs: Vec<CocktailSpeakerInput> = speakers
            .iter()
            .take(6)
            .map(|(dna, utt, pos, is_focus, offset_s)| {
                let rel = *pos - listener_pos;
                let sx = if venue == VenueAcousticClass::CivicPlaza {
                    (base_listener.x + rel.x.clamp(-4.5, 3.85)).min(-0.65)
                } else {
                    base_listener.x + rel.x.clamp(-6.5, 6.5)
                };
                CocktailSpeakerInput {
                    dna: *dna,
                    utterance: utt.clone(),
                    speaker_pos: AcVec3::new(
                        sx,
                        (base_listener.y + rel.y.clamp(-1.2, 2.2)).max(0.2),
                        base_listener.z + rel.z.clamp(-6.5, 6.5),
                    ),
                    is_focus_speaker: *is_focus,
                    start_offset_s: *offset_s,
                }
            })
            .collect();
        let fwd_ac = AcVec3::new(listener_fwd.x, listener_fwd.y, listener_fwd.z);
        let pose = ListenerPose::looking_along(base_listener, fwd_ac);
        let clip = self.cocktail_mixer.mix_voices_48k(&inputs, obvh, pose);
        self.cocktail_mixes_synthesized = self.cocktail_mixes_synthesized.saturating_add(1);
        self.latest_cocktail_clip.insert(clip)
    }

    /// Synthesize a physical `48 kHz` Doppler vehicle pass-by (`RegionalFreightTruck`,
    /// `RuralFarmTractor`, `DeliveryUtilityVan`, `TouringSedan`, `f_app / f_rec >= 1.06`, `0` clip).
    pub fn synthesize_live_doppler_passby(
        &mut self,
        vehicle_kind: DopplerVehicleKind,
        start_rel: Vec3,
        velocity_mps: Vec3,
        duration_s: f32,
        seed: u64,
        venue: VenueAcousticClass,
        listener_fwd: Vec3,
    ) -> &DopplerVehiclePassbyClip {
        let v_idx = usize::from(venue_index(venue));
        let obvh = &self.venue_obvhs[v_idx];
        let base_listener = match venue {
            VenueAcousticClass::CivicPlaza => AcVec3::new(-4.5, 1.55, 0.0),
            VenueAcousticClass::AlpineGlacier => AcVec3::new(0.0, 1.60, 0.0),
            _ => AcVec3::new(0.0, 1.55, 0.6),
        };
        let params = DopplerPassbyParams {
            vehicle_kind,
            start_pos: AcVec3::new(
                base_listener.x + start_rel.x,
                (base_listener.y + start_rel.y).max(0.45),
                base_listener.z + start_rel.z,
            ),
            velocity_mps: AcVec3::new(velocity_mps.x, velocity_mps.y, velocity_mps.z),
            duration_s,
            custom_fundamental_hz: None,
            seed,
        };
        let fwd_ac = AcVec3::new(listener_fwd.x, listener_fwd.y, listener_fwd.z);
        let pose = ListenerPose::looking_along(base_listener, fwd_ac);
        let clip = synthesize_doppler_vehicle_passby_48k(params, obvh, pose);
        self.doppler_passbys_synthesized = self.doppler_passbys_synthesized.saturating_add(1);
        self.latest_doppler_clip.insert(clip)
    }

    /// Concise telemetry badge for Tab `5/5` HUD showing dominant adaptive music stem and LPF.
    pub fn music_hud_summary(&self) -> String {
        let m = self.active_music_mix;
        let (stem_name, stem_val) = [
            ("Amb", m.ambient_bed),
            ("Hearth", m.hearth_melody),
            ("Comm", m.commerce_pulse),
            ("Shock", m.tension_shock),
            ("Dawn", m.dawn_chorus),
        ]
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or(("Amb", m.ambient_bed));
        format!(
            "{}({:.0}%) LPF {:.1}kHz",
            stem_name,
            stem_val * 100.0,
            m.master_lpf_hz / 1000.0
        )
    }
}

/// Apply live `v50` [`VenueMixerPreset`] (RT60/reverb/LPF/early-reflection scaling) plus
/// raytraced [`SourceAcousticState`] occlusion & binaural ILD cues onto a dispatched [`Sound`].
pub(crate) fn apply_venue_mixer_to_enclosure_and_gains(
    base_sound: Sound,
    state: &SourceAcousticState,
    preset: &VenueMixerPreset,
    base_gl: f32,
    base_gr: f32,
    base_att: f32,
) -> (Sound, f32, f32, f32, f32) {
    if is_dry_only(base_sound.cue) {
        let vol = if matches!(base_sound.cue, Cue::AdaptiveMusicBed { .. }) {
            (0.62 + 0.24 * preset.reverb_wet_gain.clamp(0.0, 0.85)).clamp(0.45, 0.88)
        } else {
            1.0
        };
        return (
            Sound {
                cue: base_sound.cue,
                enclosure: 0,
            },
            vol,
            base_gl,
            base_gr,
            base_att,
        );
    }
    let rt60_norm = ((preset.rt60_s - 0.20) / 2.25).clamp(0.0, 1.0);
    let ac_bin =
        ((preset.enclosure_factor * 0.45 + preset.reverb_wet_gain * 0.35 + rt60_norm * 0.30)
            .clamp(0.0, 1.0)
            * 4.0)
            .round() as u8;
    let enclosure = if preset.enclosure_factor > 0.30 || state.enclosure_factor > 0.35 {
        base_sound.enclosure.max(ac_bin).min(4)
    } else {
        base_sound.enclosure.min(4)
    };
    // Combine raytraced wall occlusion with venue LPF air-warmth rolloff (zero harsh clipping).
    let lpf_warmth = 0.82 + 0.18 * (preset.direct_lpf_hz / 18_000.0).clamp(0.25, 1.0);
    let occ_scale = (state.direct_gain * lpf_warmth).clamp(0.32, 1.0);
    let live_volume = (occ_scale
        * (0.76
            + 0.16 * preset.reverb_wet_gain.clamp(0.0, 0.85)
            + 0.08 * preset.early_reflection_gain))
        .clamp(0.30, 1.0);
    let gl = (base_gl * 0.72 + (state.ild_left * occ_scale) * 0.28).clamp(0.0, 1.0);
    let gr = (base_gr * 0.72 + (state.ild_right * occ_scale) * 0.28).clamp(0.0, 1.0);
    let att = (base_att * occ_scale).clamp(0.15, 1.0);
    (
        Sound {
            cue: base_sound.cue,
            enclosure,
        },
        live_volume,
        gl,
        gr,
        att,
    )
}

/// Apply live `sandbox_world::acoustics_3d` room enclosure/reverb, occlusion attenuation, and
/// binaural ILD cues onto a dispatched [`Sound`] without clipping or silencing dry UI/ambience.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn apply_acoustics_to_enclosure_and_gains(
    base_sound: Sound,
    state: &SourceAcousticState,
    base_gl: f32,
    base_gr: f32,
    base_att: f32,
) -> (Sound, f32, f32, f32, f32) {
    let enclosure = if is_dry_only(base_sound.cue) {
        0
    } else {
        let ac_bin =
            ((state.enclosure_factor * 0.65 + state.reverb_wet_gain * 0.55).clamp(0.0, 1.0) * 4.0)
                .round() as u8;
        if state.enclosure_factor > 0.35 {
            base_sound.enclosure.max(ac_bin).min(4)
        } else {
            base_sound.enclosure.min(4)
        }
    };
    let occ_scale = if is_dry_only(base_sound.cue) {
        1.0
    } else {
        state.direct_gain.clamp(0.35, 1.0)
    };
    let live_volume =
        (occ_scale * (0.78 + 0.22 * state.reverb_wet_gain.clamp(0.0, 1.0))).clamp(0.30, 1.0);
    let gl = (base_gl * 0.72 + (state.ild_left * occ_scale) * 0.28).clamp(0.0, 1.0);
    let gr = (base_gr * 0.72 + (state.ild_right * occ_scale) * 0.28).clamp(0.0, 1.0);
    let att = (base_att * occ_scale).clamp(0.15, 1.0);
    (
        Sound {
            cue: base_sound.cue,
            enclosure,
        },
        live_volume,
        gl,
        gr,
        att,
    )
}

pub(crate) fn setup(mut commands: Commands) {
    // Populate AudioSources lazily on first cue playback so cold startup stays < 5 s (zero ~450-WAV startup stall).
    commands.insert_resource(Sounds::default());
}

#[derive(Default)]
pub(crate) struct LivingSoundscape {
    last_atomic: Option<sandbox_world::routines::atomic::AtomicKind>,
    last_media: Option<sandbox_world::routines::atomic::MediaChannel>,
    last_foley_tick: Option<u64>,
    last_ambience_tick: Option<u64>,
    last_music_tick: Option<u64>,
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

        // Adaptive multi-stem 48 kHz music bed routed through live VenueAcousticClass FDN + LPF
        // every 4 ticks (~2.6 s, zero buildup, preserving -9.0 dBFS dual-GPU capture parity).
        if self
            .last_music_tick
            .is_none_or(|prev| tick.saturating_sub(prev) >= 4)
        {
            self.last_music_tick = Some(tick);
            let venue = classify_live_venue(expedition);
            let hour = f32::from(expedition.world.world_clock().minute_of_day % 1440) / 60.0;
            let weather = expedition.world.weather().kind;
            let shock = if expedition.world.gameplay_loop().supply_shock_active {
                0.85
            } else {
                0.0
            };
            super::sound(
                expedition,
                Cue::AdaptiveMusicBed {
                    venue_idx: venue_index(venue),
                    mood_idx: music_mood_index(hour, weather, shock),
                },
            );
        }
    }
}

fn estimate_cue_world_pos(
    cue: Cue,
    listener_pos: Vec3,
    listener_right: Vec3,
    tick: u64,
) -> (Vec3, bool) {
    let foot_side = |alt: bool| -> f32 { if alt { 0.22 } else { -0.22 } };
    match cue {
        Cue::Wood(alt)
        | Cue::Paved(alt)
        | Cue::Earth(alt)
        | Cue::Gravel(alt)
        | Cue::Metal(alt)
        | Cue::Carpet(alt)
        | Cue::Ceramic(alt) => (listener_pos + listener_right * foot_side(alt), false),
        Cue::ClinicalStep(alt) => (
            listener_pos + listener_right * (foot_side(alt) * 3.5) + Vec3::new(1.2, 0.0, -0.8),
            false,
        ),
        Cue::UiTick
        | Cue::UiConfirm
        | Cue::TradeChime
        | Cue::DialogueMurmur
        | Cue::AmbientRain { .. }
        | Cue::AmbientDawnBirds
        | Cue::AmbientWind
        | Cue::AmbientNightCrickets
        | Cue::AdaptiveMusicBed { .. } => (listener_pos, true),
        _ => {
            let phase = ((tick.wrapping_mul(2654435761) & 255) as f32 / 255.0 - 0.5) * 1.4;
            (listener_pos + listener_right * phase, false)
        }
    }
}

#[derive(Component)]
pub(crate) struct JournalVoice;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn dialogue_voice(
    mut commands: Commands,
    expedition: Res<Expedition>,
    gameplay_panel: Option<Res<crate::gameplay_panel::GameplayPanelState>>,
    life_hud: Option<Res<crate::life_sim_hud::LifeSimHudState>>,
    mut acoustics: ResMut<LiveAcoustics3dState>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    actors: Query<(
        &crate::character_cast::LivingResidentActorRoot,
        &crate::character_cast::SimCastActor,
        &GlobalTransform,
        Option<&Visibility>,
    )>,
    current: Query<Entity, With<JournalVoice>>,
    bank: Option<Res<Sounds>>,
    mut audio_assets: Option<ResMut<Assets<AudioSource>>>,
    time: Res<Time<Real>>,
    movie: Option<Res<MovieCapture>>,
    mut playing: Local<Option<(u64, u64, u64)>>,
) {
    let panel = gameplay_panel.as_deref();
    let line = crate::gameplay_panel::spoken_line(
        crate::shop_encounter::in_shop(&expedition),
        panel,
        life_hud.as_deref(),
    )
    .filter(|(_, text, _)| !text.trim().is_empty());
    let key = line.map(|(id, text, _)| {
        let turn = panel.map_or_else(|| fnv1a_utterance_sig(id, text), |p| p.turn_id);
        (expedition.view_restore_epoch, id, turn)
    });
    if *playing == key {
        return;
    }
    if playing.is_some() {
        for entity in &current {
            commands.entity(entity).try_despawn();
        }
        if let Some(movie) = movie.as_deref() {
            movie.end_dialogue(time.elapsed());
        }
        acoustics.latest_voice_clip = None;
    }
    *playing = key;
    let Some((id, text, age)) = line else { return };
    // Reopening a page shows the transcript. Only a newly chosen turn
    // starts playback, even if its wording matches a previous reply.
    if age.is_some_and(|t| t > 0.0) {
        return;
    }
    let origin = crate::ground(expedition.render_origin);
    let camera = camera_q.single().ok();
    let ear = camera.map_or_else(
        || crate::ground(expedition.world.player()) - origin + Vec3::Y * 1.55,
        GlobalTransform::translation,
    );
    let forward = camera.map_or(Vec3::NEG_Z, |tf| tf.forward().as_vec3());
    let right = camera.map_or(Vec3::X, |tf| tf.right().as_vec3());
    let matching = actors
        .iter()
        .find(|(r, _, _, vis)| r.0 == id && *vis != Some(&Visibility::Hidden));
    let fallback;
    let (dna, mouth) = if let Some((_, actor, root, _)) = matching {
        (
            &actor.dna,
            crate::character_cast::acting_eye_position(actor, root) - Vec3::Y * 0.075,
        )
    } else {
        // Unrendered nearby actors still have an authoritative tile and age.
        let store = expedition.world.agent_store();
        let Some(dialogue) = panel
            .and_then(|p| p.active_dialogue.as_ref())
            .or_else(|| life_hud.as_deref()?.active_dialogue.as_ref())
        else {
            return;
        };
        let disposition = dialogue.context.npc_temperament;
        if let Some(slot) = store.slot_for_stable_id(id).filter(|s| store.is_alive(*s))
            && let Some(profile) = store.get_warm(slot)
        {
            fallback = ResidentDNA::from_stable_id(id, profile.age_years, disposition);
            let tile = expedition.world.agent_position(slot).point;
            let raw_mouth = crate::ground(tile) - origin + Vec3::Y * 1.48;
            let mouth_pos =
                if panel.is_some_and(|p| p.seeded_once) && raw_mouth.distance_squared(ear) > 6.25 {
                    ear + forward * 1.85
                } else {
                    raw_mouth
                };
            (&fallback, mouth_pos)
        } else if panel.is_some_and(|p| p.seeded_once) {
            // Explicit sample dialogue has no world actor. Keep it centred.
            fallback = ResidentDNA::from_stable_id(id, 30, disposition);
            (&fallback, ear + forward * 1.85)
        } else {
            return;
        }
    };
    if !mouth.is_finite() || !ear.is_finite() {
        return;
    }
    acoustics.last_voiced_utterance_sig = fnv1a_utterance_sig(id, text);
    let venue = classify_live_venue(&expedition);
    let dna_val = *dna;
    let clip = acoustics
        .synthesize_live_dialogue_voice(&dna_val, text, venue, ear, forward, mouth)
        .clone();
    // When multiple nearby citizens share the social space (< 8.0 m), evaluate the live `-8.50 dB`
    // `CocktailPartyVoiceMixer` focus-ducking bus alongside the primary dialogue utterance (`0` clicks).
    let mut chatter: Vec<(ResidentDNA, String, Vec3, bool, f32)> =
        vec![(dna_val, text.to_string(), mouth, true, 0.0)];
    for (r_tag, other_actor, other_root, vis) in &actors {
        if r_tag.0 == id || vis == Some(&Visibility::Hidden) {
            continue;
        }
        let opos = crate::character_cast::acting_eye_position(other_actor, other_root);
        if opos.is_finite() && opos.distance_squared(ear) <= 64.0 {
            chatter.push((
                other_actor.dna,
                "Good harvest down by the granary hall today.".to_string(),
                opos,
                false,
                0.08 * chatter.len() as f32,
            ));
            if chatter.len() >= 4 {
                break;
            }
        }
    }
    if chatter.len() >= 2 {
        let _ = acoustics.synthesize_live_cocktail_party_mix(&chatter, venue, ear, forward);
    }
    // Also synthesize a live `48 kHz` Doppler freight-truck pass-by whenever a RegionalFreightContract
    // leg advances while outdoors so supply-chain freight hauling carries real acoustic Doppler shift.
    if let Some(fc) = expedition.world.gameplay_loop().freight_contracts.last() {
        let contract_key = (u64::from(fc.contract_id) << 8) | u64::from(fc.stage as u8 + 1);
        if contract_key != acoustics.last_doppler_contract_key
            && expedition.world.active_building_plan().is_none()
        {
            acoustics.last_doppler_contract_key = contract_key;
            let passby = acoustics
                .synthesize_live_doppler_passby(
                    DopplerVehicleKind::RegionalFreightTruck,
                    Vec3::new(-18.0, 0.0, -3.2),
                    Vec3::new(14.5, 0.0, 0.0),
                    2.4,
                    expedition.world.seed() ^ contract_key,
                    venue,
                    forward,
                )
                .clone();
            if let Some(movie) = movie.as_deref() {
                movie.sound_stereo_pcm_48k(
                    time.elapsed(),
                    &passby.samples_left,
                    &passby.samples_right,
                    (ear + Vec3::new(0.0, -0.4, -3.2) + origin).to_array(),
                    0.5,
                    venue.preset().enclosure_factor,
                    passby.approach_observed_hz,
                );
            }
        }
    }
    if bank.is_some()
        && let Some(assets) = audio_assets.as_deref_mut()
    {
        let handle = assets.add(wave_stereo_lr(&clip.samples_left, &clip.samples_right));
        commands.spawn((
            JournalVoice,
            AudioPlayer(handle),
            PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.88)),
        ));
    }
    if let Some(movie) = movie.as_deref() {
        movie.sound_stereo_pcm_48k(
            time.elapsed(),
            &clip.samples_left,
            &clip.samples_right,
            (mouth + origin).to_array(),
            spatial_pan_gains(mouth, ear, right).0,
            clip.acoustic_state.enclosure_factor,
            clip.fundamental_f0_hz,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct RoomSample {
    restore_epoch: u64,
    venue: u8,
    minute: u16,
    weather: WeatherKind,
    supply_shock: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch(
    mut commands: Commands,
    mut expedition: ResMut<Expedition>,
    mut residents: MessageReader<ResidentFootfall>,
    mut queued_cues: MessageReader<crate::SoundCueMessage>,
    mut bank: Option<ResMut<Sounds>>,
    mut audio_assets: Option<ResMut<Assets<AudioSource>>>,
    mut acoustics: Option<ResMut<LiveAcoustics3dState>>,
    time: Res<Time>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    mut sounds: MessageWriter<SpatialSound>,
    scene: Query<(&CounterSource, &GlobalTransform, &Visibility)>,
    mut previous_room: Local<Option<RoomSample>>,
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
    let venue = classify_live_venue(&expedition);
    let minute = expedition.world.world_clock().minute_of_day % 1440;
    let world_hour = f32::from(minute) / 60.;
    let weather = expedition.world.weather().kind;
    let supply_shock_01 = if expedition.world.gameplay_loop().supply_shock_active {
        0.85
    } else {
        0.0
    };

    // The music inspector tracks time, supply, venue and weather. Refresh on
    // those changes or an actual source. Silence does not need a ray per frame.
    let room = acoustics.as_ref().map(|_| RoomSample {
        restore_epoch: expedition.view_restore_epoch,
        venue: venue_index(venue),
        minute,
        weather,
        supply_shock: supply_shock_01 > 0.,
    });
    if let Some(ac) = acoustics.as_deref_mut() {
        ac.advance_room(time.delta_secs());
    }
    if expedition.sounds.is_empty() && *previous_room == room {
        return;
    }
    *previous_room = room;
    let player = crate::ground(expedition.world.player()) - crate::ground(expedition.render_origin)
        + Vec3::Y * 1.55;
    let camera = camera_q.single().ok();
    let (listener_right, listener_fwd) = camera.map_or((Vec3::X, Vec3::NEG_Z), |gtf| {
        (gtf.right().as_vec3(), gtf.forward().as_vec3())
    });
    if expedition.sounds.is_empty() {
        if let Some(ac) = acoustics.as_deref_mut() {
            let probe_src = player + listener_fwd.normalize_or(Vec3::NEG_Z) * 2.2;
            let _ = ac.evaluate_live_venue_acoustics_and_music(
                venue,
                player,
                listener_fwd,
                probe_src,
                world_hour,
                weather,
                supply_shock_01,
            );
        }
        return;
    }
    let mut counter = Counter::default();
    if expedition.is_archviz() && crate::shop_encounter::in_shop(&expedition) {
        for (tag, global, visibility) in &scene {
            counter.observe(tag, global, visibility);
        }
    }
    let tick = expedition.world.inhabitant_tick();
    let origin = crate::ground(expedition.render_origin);
    // The source estimate for other activities uses only the listener and
    // the current tick. Drain in place so the queue keeps its allocation.
    for cue in expedition.sounds.drain(..) {
        let located = counter.source(cue.cue);
        let (source_pos, centered, listener_pos) = if let Some(source) = located {
            let ear = camera.map_or(player, GlobalTransform::translation);
            (source, false, ear)
        } else {
            let (position, center) = estimate_cue_world_pos(cue.cue, player, listener_right, tick);
            (position, center, player)
        };
        let (pan, base_att, base_gl, base_gr) = if centered {
            (
                0.,
                1.,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            )
        } else {
            spatial_pan_gains(source_pos, listener_pos, listener_right)
        };
        let (eff_cue, live_vol, gl, gr, att) = if let Some(ac) = acoustics.as_deref_mut() {
            let (ac_state, preset, _mix) = ac.evaluate_live_venue_acoustics_and_music(
                venue,
                listener_pos,
                listener_fwd,
                source_pos,
                world_hour,
                weather,
                supply_shock_01,
            );
            apply_venue_mixer_to_enclosure_and_gains(
                cue, &ac_state, &preset, base_gl, base_gr, base_att,
            )
        } else {
            (cue, 1., base_gl, base_gr, base_att)
        };
        let spatial = SpatialSound {
            sound: eff_cue,
            world_pos: (source_pos + origin).to_array(),
            pan_hint: pan,
            intensity: att,
            gain_l: gl,
            gain_r: gr,
        };
        if let (Some(bank), Some(assets)) = (bank.as_deref_mut(), audio_assets.as_deref_mut()) {
            let (handle, volume) = if located.is_some() {
                // A one-shot owns this short stereo buffer. The player drops
                // the last handle on despawn. Never cache by world position.
                (
                    assets.add(wave_stereo(eff_cue.samples(), spatial.channel_gains())),
                    1.,
                )
            } else {
                let handle = bank
                    .0
                    .entry(eff_cue)
                    .or_insert_with(|| assets.add(wave_stereo(eff_cue.samples(), [1.; 2])))
                    .clone();
                (handle, live_vol)
            };
            commands.spawn((
                AudioPlayer(handle),
                PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(volume)),
            ));
        }
        sounds.write(spatial);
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
    fn shop_foley_tracks_the_lift_and_the_mouth_of_the_moving_bag() {
        let mut scene = Counter::default();
        let loaf = GlobalTransform::from(Transform::from_xyz(0.51, 1.12, -0.95));
        let bag = GlobalTransform::from(
            Transform::from_xyz(-0.23, 0.85, -0.55).with_rotation(Quat::from_rotation_y(0.79)),
        );
        let mouth = Vec3::new(-0.13, -0.14, 0.);
        let paper = CounterSource::Paper(mouth);
        scene.observe(&paper, &bag, &Visibility::Hidden);
        assert_eq!(scene.source(Cue::BagRustle), None);
        scene.observe(&paper, &bag, &Visibility::Inherited);
        scene.observe(&CounterSource::Loaf, &loaf, &Visibility::Inherited);
        assert_eq!(scene.source(Cue::ShelfHandling), Some(loaf.translation()));
        assert_eq!(scene.source(Cue::ClothRustle), Some(loaf.translation()));
        assert_eq!(
            scene.source(Cue::ShelfToBag),
            Some(bag.transform_point(mouth))
        );
        assert_eq!(scene.source(Cue::UiTick), None);
        let moved = GlobalTransform::from(Transform::from_xyz(0.42, 1.1, -0.41));
        scene.observe(&paper, &moved, &Visibility::Visible);
        assert_eq!(
            scene.source(Cue::BagRustle),
            Some(moved.transform_point(mouth))
        );
    }

    #[test]
    fn shop_foley_pcm_and_movie_share_the_same_stereo_image() {
        let mut room = LiveAcoustics3dState::default();
        let ear = Vec3::new(-0.5, 29.4, 3.2);
        for side in [-1., 1.] {
            let source = ear + Vec3::new(side * 1.35, -0.32, -0.97);
            let (pan, att, l, r) = spatial_pan_gains(source, ear, Vec3::X);
            let response =
                room.evaluate_live_acoustics_for_cue(true, false, ear, Vec3::NEG_Z, source);
            let (sound, _, gl, gr, intensity) = apply_acoustics_to_enclosure_and_gains(
                Sound::new(Cue::ShelfHandling, Some(0.84)),
                &response,
                l,
                r,
                att,
            );
            let mix = SpatialSound {
                sound,
                world_pos: source.to_array(),
                pan_hint: pan,
                intensity,
                gain_l: gl,
                gain_r: gr,
            }
            .channel_gains();
            assert!((mix[1] - mix[0]) * side > 0.01);
            let input = [20000, -12034, 0];
            let pcm = wave_stereo(&input, mix);
            assert_eq!(pcm.bytes.len(), 44 + input.len() * 4);
            for (block, sample) in pcm.bytes[44..].chunks_exact(4).zip(input) {
                for (channel, gain) in block.chunks_exact(2).zip(mix) {
                    let n = i16::from_le_bytes([channel[0], channel[1]]);
                    assert!((f32::from(n) - f32::from(sample) * gain).abs() <= 0.51);
                }
            }
        }
        let passthrough = wave_stereo(&[i16::MIN, i16::MAX], [1., 1.]);
        assert_eq!(
            &passthrough.bytes[44..],
            &[0, 128, 0, 128, 255, 127, 255, 127]
        );
    }

    #[test]
    fn paper_fabric_and_hands_have_soft_attacks_and_distinct_spectra() {
        let brightness = |cue: Cue| {
            let pcm = cue.samples();
            let peak = pcm.iter().map(|n| n.unsigned_abs()).max().unwrap();
            assert!((800..3_500).contains(&peak), "{cue:?} peak {peak}");
            assert!(pcm[..240].iter().all(|n| n.unsigned_abs() < peak / 6));
            assert!(pcm[pcm.len() - 120..].iter().all(|&n| n == 0));
            let slope: f64 = pcm
                .windows(2)
                .map(|p| (f64::from(p[0]) - f64::from(p[1])).powi(2))
                .sum();
            let energy: f64 = pcm.iter().map(|&n| f64::from(n).powi(2)).sum();
            slope / energy
        };
        let paper = brightness(Cue::BagRustle);
        let cloth = brightness(Cue::ClothRustle);
        let hands = brightness(Cue::ShelfHandling);
        assert!(paper > 3.0 * cloth && paper > 3.0 * hands);
        let stow = Cue::ShelfToBag.samples();
        let lift = Cue::ShelfHandling.samples();
        let late = 8680 * RATE_SCALE;
        assert_eq!(&stow[..late], &lift[..late]);
        assert_ne!(&stow[late..], &lift[late..]);
    }

    #[test]
    fn one_request_only_builds_the_needed_samples() {
        // Inspect independent cells so other tests can run concurrently.
        let bank = SampleBank::empty();
        let materialized = || {
            (
                bank.0.values().filter(|s| s.dry.get().is_some()).count(),
                bank.0
                    .values()
                    .flat_map(|s| &s.rooms)
                    .filter(|r| r.get().is_some())
                    .count(),
            )
        };
        let cue = Cue::ShelfToBag;
        assert_eq!(materialized(), (0, 0));
        let samples = bank.pcm(cue, 3);
        let dry = synthesize(cue);
        assert_eq!(samples, early_reflections(&dry, 3));
        assert_eq!(materialized(), (1, 1));
        assert!(std::ptr::eq(samples, bank.pcm(cue, 3)));
        assert_eq!(bank.pcm(cue, 0), dry);
        assert_eq!(bank.pcm(cue, 5), dry);
        assert_eq!(materialized(), (1, 1));
        assert_eq!(bank.pcm(cue, 1), early_reflections(&dry, 1));
        assert_eq!(materialized(), (1, 2));
        let tick = Cue::UiTick;
        assert_eq!(bank.pcm(tick, 4), tick.samples());
        assert_eq!(materialized(), (2, 2));
    }

    #[test]
    fn enclosure_leaves_the_attack_intact_and_adds_the_first_reflection_at_17_ms() {
        assert_eq!(RATE, 48_000);
        let dry = Sound::new(Cue::Open, None);
        let wet = Sound::new(Cue::Open, Some(1.));
        assert_eq!(dry.samples(), Cue::Open.samples());
        assert_eq!(wet.enclosure, 4);
        assert_eq!(
            &wet.samples()[..REFLECTION_17MS_SAMPLES],
            &dry.samples()[..REFLECTION_17MS_SAMPLES]
        );
        for i in REFLECTION_17MS_SAMPLES..REFLECTION_41MS_SAMPLES {
            assert_eq!(
                i32::from(wet.samples()[i]),
                i32::from(dry.samples()[i])
                    + i32::from(dry.samples()[i - REFLECTION_17MS_SAMPLES]) * 36 / 256
            );
        }
        assert_eq!(
            wet.samples().len(),
            dry.samples().len() + REFLECTION_66MS_SAMPLES
        );
        assert_eq!(Sound::new(Cue::Open, Some(0.49)).enclosure, 2);
    }

    #[test]
    fn spatial_pan_gains_attenuates_with_distance_and_pans_left_right() {
        let listener = Vec3::new(0.0, 1.55, 0.0);
        let right = Vec3::X;
        let (pan_l, att_l, gl_l, gr_l) =
            spatial_pan_gains(Vec3::new(-4.0, 1.55, 0.0), listener, right);
        let (pan_r, att_r, gl_r, gr_r) =
            spatial_pan_gains(Vec3::new(4.0, 1.55, 0.0), listener, right);
        let (_pan_far, att_far, _, _) =
            spatial_pan_gains(Vec3::new(20.0, 1.55, 0.0), listener, right);
        assert!(pan_l < -0.5 && gl_l > gr_l);
        assert!(pan_r > 0.5 && gr_r > gl_r);
        assert!((att_l - att_r).abs() < 1e-5);
        assert!(att_far < att_r);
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
            assert_eq!(
                wet.len(),
                dry.len() + REFLECTION_66MS_SAMPLES,
                "{cue:?} wet len"
            );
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

    #[test]
    fn v49_acoustics_3d_modulates_room_reverb_and_occlusion_safely() {
        let mut live = LiveAcoustics3dState::default();
        let outdoor = live.evaluate_live_acoustics_for_cue(
            false,
            false,
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::X,
            Vec3::new(2.0, 1.4, 0.3),
        );
        assert_eq!(live.active_room_label, "Outdoor Plaza");
        let stone = live.evaluate_live_acoustics_for_cue(
            true,
            true,
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::NEG_Z,
            Vec3::new(1.5, 1.4, -2.0),
        );
        assert_eq!(live.active_room_label, "Stone Hall");
        assert!(
            stone.enclosure_factor > outdoor.enclosure_factor,
            "stone hall enclosure ({}) must exceed outdoor plaza ({})",
            stone.enclosure_factor,
            outdoor.enclosure_factor
        );
        assert!(stone.rt60_sabine_s.is_finite() && stone.rt60_sabine_s > 0.25);

        let (modulated, vol, gl, gr, att) = apply_acoustics_to_enclosure_and_gains(
            Sound::new(Cue::Wood(false), Some(0.2)),
            &stone,
            0.70,
            0.70,
            0.85,
        );
        assert!(modulated.enclosure >= 1 && modulated.enclosure <= 4);
        assert!((0.30..=1.0).contains(&vol));
        assert!((0.0..=1.0).contains(&gl) && (0.0..=1.0).contains(&gr));
        assert!((0.15..=1.0).contains(&att));
    }

    #[test]
    fn v50_adaptive_music_and_venue_mixer_dsp_cover_all_8_venues_with_zero_clipping() {
        let mut live = LiveAcoustics3dState::default();
        for (idx, venue) in VenueAcousticClass::ALL.into_iter().enumerate() {
            let (st, preset, mix) = live.evaluate_live_venue_acoustics_and_music(
                venue,
                Vec3::new(0.0, 1.55, 0.0),
                Vec3::NEG_Z,
                Vec3::new(1.2, 1.4, -1.8),
                19.5,
                WeatherKind::Rain,
                0.45,
            );
            assert_eq!(live.active_venue, venue);
            assert_eq!(live.active_room_label, venue.label());
            assert!(preset.rt60_s >= 0.14 && preset.rt60_s <= 2.80);
            assert!(mix.total_gain > 0.0 && mix.total_gain <= 1.0 + 1e-5);
            let (routed, vol, gl, gr, att) = apply_venue_mixer_to_enclosure_and_gains(
                Sound::new(Cue::Wood(false), Some(0.2)),
                &st,
                &preset,
                0.70,
                0.70,
                0.85,
            );
            assert!(routed.enclosure <= 4);
            assert!((0.30..=1.0).contains(&vol));
            assert!((0.0..=1.0).contains(&gl) && (0.0..=1.0).contains(&gr));
            assert!((0.15..=1.0).contains(&att));

            let cue = Cue::AdaptiveMusicBed {
                venue_idx: idx as u8,
                mood_idx: (idx % 4) as u8,
            };
            let s = Sound::new(cue, Some(1.0));
            assert_eq!(
                s.enclosure, 0,
                "music bed carries pre-baked venue FDN reverb"
            );
            let pcm = s.samples();
            let peak = pcm.iter().map(|&v| i32::from(v).abs()).max().unwrap_or(0);
            assert!(
                (40..=1_550).contains(&peak),
                "{venue:?} adaptive music bed peak out of safe -9 dBFS headroom: {peak}"
            );
        }
        assert!(!live.music_hud_summary().is_empty());
    }

    #[test]
    fn silent_ticks_advance_the_doorway_and_extra_cues_do_not() {
        let mut live = LiveAcoustics3dState::default();
        let target = if live.active_venue == VenueAcousticClass::TavernPub {
            VenueAcousticClass::Domestic
        } else {
            VenueAcousticClass::TavernPub
        };
        let cue = |bus: &mut LiveAcoustics3dState| {
            bus.evaluate_live_venue_acoustics_and_music(
                target,
                Vec3::Y,
                Vec3::NEG_Z,
                Vec3::Y - Vec3::Z,
                17.5,
                WeatherKind::Rain,
                0.,
            );
        };
        cue(&mut live);
        for _ in 0..24 {
            cue(&mut live);
        }
        assert_eq!(live.transition_bus.snapshot().hermite_blend_01, 0.);
        live.advance_room(0.19);
        let mid = live.transition_bus.snapshot();
        assert!((mid.hermite_blend_01 - 0.5).abs() < 0.0001);
        for _ in 0..8 {
            cue(&mut live);
        }
        assert_eq!(live.transition_bus.snapshot(), mid);
        live.advance_room(0.55);
        let end = live.transition_bus.snapshot();
        assert_eq!(end.hermite_blend_01, 1.);
        assert_eq!(live.active_preset.enclosure_factor, end.enclosure_factor);
        assert_eq!(live.active_music_mix, end.stem_mix);
        assert_eq!(live.doorway_transitions_count, 1);
    }

    #[test]
    fn v51_continuous_transition_dsp_and_spatial_48k_facs_voice_have_zero_clicks_or_clipping() {
        let mut live = LiveAcoustics3dState::default();
        let mut out_l = Vec::new();
        let mut out_r = Vec::new();
        // Sweep across all 8 VenueAcousticClasses sequentially, verifying smooth C1 transition DSP.
        for venue in VenueAcousticClass::ALL {
            let _ = live.evaluate_live_venue_acoustics_and_music(
                venue,
                Vec3::new(0.0, 1.55, 0.0),
                Vec3::NEG_Z,
                Vec3::new(1.5, 1.4, -1.8),
                18.2,
                WeatherKind::Rain,
                0.35,
            );
            let stats = live
                .transition_bus
                .render_frames_48k(2_400, true, &mut out_l, &mut out_r);
            assert_eq!(stats.clipped_samples, 0, "{venue:?} transition clipped");
            assert_eq!(stats.nan_or_denormal_samples, 0, "{venue:?} transition NaN");
            assert!(
                stats.max_sample_step < 0.08,
                "{venue:?} click step too high: {}",
                stats.max_sample_step
            );
        }
        assert!(live.doorway_transitions_count >= 7);

        let dna = ResidentDNA::from_stable_id(10_042, 31, Temperament::Steady);
        let clip = live.synthesize_live_dialogue_voice(
            &dna,
            "The levee crew needs fresh timber before nightfall, and the granary wagon just cleared the depot.",
            VenueAcousticClass::TavernPub,
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::NEG_Z,
            Vec3::new(0.45, 1.50, -1.80),
        );
        assert_eq!(clip.sample_rate_hz, 48_000);
        assert_eq!(clip.clipped_samples, 0);
        assert_eq!(clip.nan_or_denormal_samples, 0);
        assert!(
            (-12.0..=-3.0).contains(&clip.peak_dbfs),
            "voice peak_dbfs={} out of [-12, -3]",
            clip.peak_dbfs
        );
        assert!(
            clip.jaw_open_envelope_correlation >= 0.85,
            "voice jawOpen correlation r={} < 0.85",
            clip.jaw_open_envelope_correlation
        );
        let wav = wave_stereo_lr(&clip.samples_left, &clip.samples_right);
        assert!(wav.bytes.len() > 44 + clip.samples_left.len() * 2);
    }
}
