//! Read the indexed meshes and usable shelf volumes once. This is a
//! versioned build asset, with no Houdini dependency in the game.
use super::illumination::glass;
use bevy::prelude::Vec3;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock, RwLock},
};

mod preview;
pub(crate) use preview::preview_fittings;

const ASSET: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/kits/geometry/town-fittings-v1.bin"
));
const VERTEX: usize = 11;
const TRIANGLE: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::assembly_view) enum Model {
    Market,
    Dispensary,
    Pallet,
    Reception,
    Checkout,
    Nurse,
    Office,
    Press,
    Prep,
    Tap,
    Trolley,
    Double,
    Single,
    Club,
    Cinema,
    Waiting,
    Archive,
    Arcade,
    Dining,
    Projection,
    Baker,
    Mill,
    Lathe,
    Loom,
    Dairy,
    Soap,
    Relay,
    Wash,
    Intake,
    Packing,
    Closet,
    Basin,
    Rain,
    RinseRail,
    CompactSuite,
    BathLeft,
    BathRight,
    Cooker,
    Icebox,
    Skillet,
    Saucepan,
    Turner,
    Spoon,
    Cupboard,
    ColdDrawer,
    Cooktop,
    Refreshments,
    BreakfastTable,
    SideChair,
    PlaceSetting,
    LapTray,
    Daybed,
    BedSled,
    BedLeaf,
    LinenBridge,
    Bedroll,
    StairLight,
}

#[derive(Deserialize)]
struct Manifest {
    finishes: Vec<(String, String)>,
    models: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: Model,
    #[serde(default)]
    lights: Vec<glass::Mark>,
    drive: Option<Spindle>,
    slide: Option<Slide>,
    chair: Option<Chair>,
    wall: Option<Split>,
    footprint: [u16; 2],
    vertices: usize,
    triangles: usize,
    trays: Vec<[i16; 5]>,
    contact: Option<Contact>,
    sill: Option<[i16; 3]>,
    picture: Option<[i16; 4]>,
    controls: Option<[[i16; 3]; 2]>,
    #[serde(default)]
    jets: Vec<[i16; 5]>,
    #[serde(default)]
    pads: Vec<Pad>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::assembly_view) enum Purpose {
    Sit,
    Sleep,
    Stand,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Contact(pub Purpose, pub i16, pub i16, pub i16, pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::assembly_view) enum PadKind {
    Hob,
    Food,
    Grip,
    Bite,
    Lift,
    Pillow,
    PlaceSetting,
    Cooktop,
    Refreshments,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Pad(pub PadKind, pub i16, pub i16, pub i16, pub i16);

impl Pad {
    pub fn center(self) -> Vec3 {
        Vec3::new(self.1.into(), self.2.into(), self.3.into()) * 0.001
    }

    fn valid(self, footprint: [u16; 2]) -> bool {
        let radius = match self.0 {
            PadKind::Hob => 71..=160,
            PadKind::Food => 48..=100,
            PadKind::Grip => 5..=35,
            PadKind::Bite => 6..=14,
            PadKind::Lift => 12..=25,
            PadKind::Pillow => 18..=32,
            PadKind::PlaceSetting | PadKind::Cooktop | PadKind::Refreshments => 100..=170,
        };
        radius.contains(&self.4)
            && (0..=2400).contains(&self.2)
            && [self.1, self.3]
                .into_iter()
                .zip(footprint)
                .all(|(v, width)| 2 * (i32::from(v).abs() + i32::from(self.4)) <= i32::from(width))
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Spindle {
    pub pivot: [i16; 3],
    pub axis: usize,
    pub rpm: i16,
    #[serde(flatten)]
    pub split: Split,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Slide {
    pub grip: [i16; 3],
    pub rise: i16,
    pub extension: i16,
    #[serde(flatten)]
    pub split: Split,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Chair {
    pub grips: [[i16; 3]; 2],
    pub pull: i16,
    #[serde(flatten)]
    pub split: Split,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(in crate::assembly_view) struct Split {
    pub vertex: usize,
    pub triangle: usize,
}

impl Split {
    fn valid(self, vertices: &[Corner], indices: &[u16]) -> bool {
        (1..vertices.len()).contains(&self.vertex)
            && (1..indices.len() / 3).contains(&self.triangle)
            && indices
                .iter()
                .enumerate()
                .all(|(i, &v)| (i < self.triangle * 3) == (usize::from(v) < self.vertex))
    }
}

pub(in crate::assembly_view) struct Corner {
    pub xyz: Vec3,
    pub normal: Vec3,
    pub finish: usize,
    pub exposure: f32,
}

pub(in crate::assembly_view) struct Tray {
    pub y: f32,
    pub width: f32,
    pub front: f32,
    pub depth: f32,
    pub room: f32,
}

impl Tray {
    /// Fit the complete product to one space in a row of goods. Leave
    /// room to lift it out. An open face alone says nothing about height.
    pub(in crate::assembly_view) fn unit_scale(&self, size: Vec3, width: f32, depth: f32) -> f32 {
        (width * 0.94 / size.x)
            .min(depth * 0.88 / size.z)
            .min((self.room - 0.008).max(0.) / size.y)
            .min(1.)
    }
}

pub(in crate::assembly_view) struct Template {
    pub name: Model,
    pub lights: Vec<glass::Source>,
    pub drive: Option<Spindle>,
    pub slide: Option<Slide>,
    pub chair: Option<Chair>,
    pub wall: Option<Split>,
    pub footprint: [u16; 2],
    pub base_radius: f32,
    pub vertices: Vec<Corner>,
    pub indices: Vec<u16>,
    pub trays: Vec<Tray>,
    pub contact: Option<Contact>,
    /// Front entry band, local near Z, far Z and maximum top above the floor (mm).
    pub sill: Option<[i16; 3]>,
    pub picture: Option<[i16; 4]>,
    pub controls: Option<[[i16; 3]; 2]>,
    pub jets: Vec<[i16; 5]>,
    pub pads: Vec<Pad>,
    pub(super) surface: OnceLock<Arc<super::bedding::Surface>>,
}

pub(in crate::assembly_view) struct Library {
    pub swatches: Vec<(String, [f32; 3])>,
    pub pieces: BTreeMap<Model, Arc<Template>>,
    pub(super) travel: OnceLock<super::trundle::Travel>,
    pub(super) overhead: OnceLock<f32>,
}

fn take<'a>(data: &mut &'a [u8], count: usize) -> Result<&'a [u8], &'static str> {
    let (items, rest) = data.split_at_checked(count).ok_or("truncated asset")?;
    *data = rest;
    Ok(items)
}

impl Library {
    fn decode(mut data: &[u8]) -> Result<Self, &'static str> {
        if take(&mut data, 8)? != b"SLFIT001" {
            return Err("fittings version");
        }
        let length = u32::from_le_bytes(take(&mut data, 4)?.try_into().map_err(|_| "header")?);
        let header: Manifest = serde_json::from_slice(take(&mut data, length as usize)?)
            .map_err(|_| "fittings manifest")?;
        let mut swatches = Vec::new();
        for (name, rgb) in header.finishes {
            if rgb.len() != 6 {
                return Err("invalid swatch");
            }
            let bytes = u32::from_str_radix(&rgb, 16)
                .map_err(|_| "invalid colour")?
                .to_be_bytes();
            swatches.push((
                name,
                std::array::from_fn(|i| f32::from(bytes[1 + i]) / 255.),
            ));
        }
        let mut pieces = BTreeMap::new();
        for entry in header.models {
            if entry.footprint.contains(&0)
                || entry.vertices > u16::MAX as usize
                || entry.triangles == 0
                || entry.triangles > 65535
            {
                return Err("invalid dimensions");
            }
            let mut vertices = Vec::with_capacity(entry.vertices);
            for v in take(&mut data, entry.vertices * VERTEX)?.chunks_exact(VERTEX) {
                let mm = |i: usize| f32::from(i16::from_le_bytes([v[i], v[i + 1]])) * 0.001;
                let xyz = Vec3::new(mm(0), mm(2), mm(4));
                let direction = |i: usize| f32::from(v[i] as i8);
                let Some(normal) =
                    Vec3::new(direction(6), direction(7), direction(8)).try_normalize()
                else {
                    return Err("bad normal");
                };
                let finish = usize::from(v[9]);
                if finish >= swatches.len() {
                    return Err("unknown finish");
                }
                vertices.push(Corner {
                    xyz,
                    normal,
                    finish,
                    exposure: f32::from(v[10]) / 255.,
                });
            }
            let indices: Vec<_> = take(&mut data, entry.triangles * TRIANGLE)?
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect();
            if indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
                return Err("invalid fitting index");
            }
            let trays: Vec<_> = entry
                .trays
                .into_iter()
                .map(|row| {
                    let [y, width, front, depth, room] = row.map(|v| f32::from(v) * 0.001);
                    Tray {
                        y,
                        width,
                        front,
                        depth,
                        room,
                    }
                })
                .collect();
            let purpose = match entry.name {
                Model::Closet
                | Model::CompactSuite
                | Model::Club
                | Model::Cinema
                | Model::Waiting
                | Model::Dining
                | Model::BreakfastTable
                | Model::SideChair => Some(Purpose::Sit),
                Model::Single
                | Model::Double
                | Model::Trolley
                | Model::Daybed
                | Model::BedLeaf
                | Model::Bedroll => Some(Purpose::Sleep),
                Model::Rain | Model::RinseRail | Model::BathLeft | Model::BathRight => {
                    Some(Purpose::Stand)
                }
                _ => None,
            };
            if entry.contact.map(|c| c.0) != purpose || entry.contact.is_some_and(|c| c.4 >= 4) {
                return Err("invalid fitting contact");
            }
            let decks = match entry.name {
                Model::Market | Model::Dispensary => 5,
                Model::Pallet => 4,
                Model::LinenBridge => 2,
                Model::Intake | Model::Packing | Model::Icebox | Model::ColdDrawer => 1,
                _ => 0,
            };
            if trays.len() != decks {
                return Err("incorrect number of decks");
            }
            if (entry.name == Model::Projection) != entry.picture.is_some()
                || entry.picture.is_some_and(|[half, lo, hi, z]| {
                    entry.footprint != [2000, 64]
                        || !(1..=875).contains(&half)
                        || lo <= 0
                        || hi >= 1000
                        || i32::from(hi) - i32::from(lo) != i32::from(half)
                        || z != 32
                })
            {
                return Err("invalid picture aperture");
            }
            let turns = matches!(
                entry.name,
                Model::Baker
                    | Model::Mill
                    | Model::Lathe
                    | Model::Loom
                    | Model::Dairy
                    | Model::Soap
            );
            if turns != entry.drive.is_some()
                || entry.drive.is_some_and(|d| {
                    d.axis >= 3
                        || !(1..=180).contains(&d.rpm.unsigned_abs())
                        || !d.split.valid(&vertices, &indices)
                })
            {
                return Err("invalid spindle");
            }
            let loose = matches!(
                entry.name,
                Model::Dining | Model::BreakfastTable | Model::SideChair
            );
            if loose != entry.chair.is_some()
                || entry.chair.is_some_and(|c| {
                    let sections = if entry.name == Model::SideChair {
                        c.split.vertex == 0 && c.split.triangle == 0
                    } else {
                        c.split.valid(&vertices, &indices)
                    };
                    let span = i32::from(c.grips[1][0]) - i32::from(c.grips[0][0]);
                    !sections
                        || !(300..=420).contains(&c.pull)
                        || !(200..=390).contains(&span)
                        || !matches!(entry.contact, Some(Contact(Purpose::Sit, _, _, _, 2)))
                        || c.grips.iter().any(|&[x, y, z]| {
                            !(700..=950).contains(&y)
                                || x.unsigned_abs() > entry.footprint[0] / 2
                                || !(1..=i32::from(entry.footprint[1]) / 2).contains(&i32::from(z))
                        })
                })
            {
                return Err("invalid loose chair");
            }
            let chilled = matches!(entry.name, Model::Icebox | Model::ColdDrawer);
            if chilled != entry.slide.is_some()
                || entry.slide.is_some_and(|d| {
                    let [x, y, z] = d.grip;
                    let tray = &trays[0];
                    let reach = match (d.rise, d.extension) {
                        (up @ 1..=500, 0) if entry.name == Model::Icebox => {
                            (890..=1400).contains(&y)
                                && y + up <= 1400
                                && f32::from(up) * 0.001 >= tray.room
                        }
                        (0, out @ 1..=500) if entry.name == Model::ColdDrawer => {
                            (735..=900).contains(&y)
                                && i32::from(z) + i32::from(out) <= 680
                                && tray.front - tray.depth + f32::from(out) * 0.001
                                    >= f32::from(entry.footprint[1]) * 0.0005 + 0.035
                        }
                        _ => false,
                    };
                    !d.split.valid(&vertices, &indices)
                        || !(-240..=-55).contains(&x)
                        || f32::from(z) * 0.001 <= tray.front
                        || tray.depth < 0.06
                        || tray.room < 0.15
                        || tray.width < 0.28
                        || !reach
                })
            {
                return Err("invalid sliding panel");
            }
            let operated = turns || matches!(entry.name, Model::Relay | Model::Wash);
            if operated != entry.controls.is_some()
                || entry.controls.is_some_and(|pair| {
                    !(180..=550).contains(&(i32::from(pair[1][0]) - i32::from(pair[0][0])))
                        || pair.into_iter().any(|[x, y, z]| {
                            !(-635..=635).contains(&x)
                                || !(990..=1540).contains(&y)
                                || !(180..=350).contains(&z)
                        })
                })
            {
                return Err("invalid operator controls");
            }

            let streams = match entry.name {
                Model::Basin | Model::CompactSuite => 1,
                Model::Rain | Model::RinseRail | Model::BathLeft | Model::BathRight => 9,
                _ => 0,
            };
            match (entry.contact, entry.sill) {
                (Some(Contact(Purpose::Stand, _, y, z, 0)), Some([near, far, high]))
                    if (1..=500).contains(&high)
                        && y > 0
                        && y <= high
                        && i32::from(near) > i32::from(z) + 284
                        && (near < far || near == far && high == y)
                        && i32::from(far) * 2 <= i32::from(entry.footprint[1])
                        && entry.jets.iter().all(|j| j[3].abs_diff(y) <= 1) => {}
                (_, None) if purpose != Some(Purpose::Stand) => {}
                _ => return Err("invalid entry clearance"),
            }
            if entry.jets.len() != streams
                || entry.jets.iter().copied().any(|[x, top, z, base, r]| {
                    !(2..=12).contains(&r)
                        || base < 0
                        || top > 2400
                        || i32::from(top) - i32::from(base) < 75
                        || [x, z].into_iter().zip(entry.footprint).any(|(v, extent)| {
                            2 * (i32::from(v).abs() + i32::from(r)) > i32::from(extent)
                        })
                })
            {
                return Err("invalid water outlet");
            }
            let pads: &[PadKind] = match entry.name {
                Model::Cooker => &[PadKind::Hob; 4],
                Model::Cooktop => &[PadKind::Hob; 2],
                Model::LapTray => &[PadKind::PlaceSetting],
                Model::Cupboard | Model::ColdDrawer => &[PadKind::Cooktop, PadKind::Refreshments],
                Model::Dining | Model::BreakfastTable | Model::PlaceSetting => &[PadKind::Food],
                Model::Saucepan | Model::Skillet => &[PadKind::Food, PadKind::Grip],
                Model::Turner => &[PadKind::Grip],
                Model::Spoon => &[PadKind::Bite, PadKind::Grip],
                _ if purpose == Some(Purpose::Sleep) && entry.name != Model::BedLeaf => {
                    &[PadKind::Pillow; 2]
                }
                Model::BedSled => &[PadKind::Lift],
                _ => &[],
            };
            if entry.pads.len() != pads.len()
                || entry
                    .pads
                    .iter()
                    .zip(pads)
                    .any(|(pad, purpose)| pad.0 != *purpose || !pad.valid(entry.footprint))
            {
                return Err("invalid appliance support");
            }
            if pads == [PadKind::Pillow; 2] {
                // Read distances from the hip support, never the floor or
                // a particular model's origin. All dimensions are mm.
                let Contact(_, x, y, z, turns) = entry.contact.ok_or("missing support")?;
                let [a, b] = [0, 1].map(|i| entry.pads[i]);
                let depth = i32::from(b.3) - i32::from(a.3);
                let drop = i32::from(a.2) - i32::from(b.2);
                let reach_twice = 2 * i32::from(z) - i32::from(a.3) - i32::from(b.3);
                if turns != 0
                    || a.1 != x
                    || b.1 != x
                    || !(80..=130).contains(&depth)
                    || !(1190..=1300).contains(&reach_twice)
                    || drop < 0
                    || drop * 100 > 28 * depth
                    || i32::from(b.2) - i32::from(y) < 88
                    || i32::from(a.2) - i32::from(y) > 170
                {
                    return Err("invalid pillow incline");
                }
            }
            // Measure the quantized contact, including the small changes
            // introduced by rounding the turned profile to millimetres.
            let base_radius = vertices
                .iter()
                .filter(|v| v.xyz.y == 0.)
                .map(|v| v.xyz.length_squared())
                .fold(0.0f32, f32::max)
                .sqrt();
            if base_radius <= 0. {
                return Err("missing support footprint");
            }
            let lights = glass::decode(&entry.lights, &swatches, &vertices, &indices)?;
            let vanity = matches!(entry.name, Model::Basin | Model::CompactSuite);
            if vanity != entry.wall.is_some()
                || entry.wall.is_some_and(|s| {
                    !s.valid(&vertices, &indices)
                        || lights.is_empty()
                        || lights.iter().any(|lamp| !lamp.starts_after(s.vertex))
                })
            {
                return Err("invalid wall assembly");
            }
            let model = Template {
                name: entry.name,
                wall: entry.wall,
                lights,
                base_radius,
                pads: entry.pads,
                surface: OnceLock::new(),
                jets: entry.jets,
                controls: entry.controls,
                drive: entry.drive,
                slide: entry.slide,
                chair: entry.chair,
                picture: entry.picture,
                contact: entry.contact,
                sill: entry.sill,
                footprint: entry.footprint,
                vertices,
                indices,
                trays,
            };
            if pieces.insert(entry.name, Arc::new(model)).is_some() {
                return Err("duplicate fitting");
            }
        }
        if !data.is_empty() {
            return Err("unexpected mesh data");
        }
        Ok(Self {
            swatches,
            pieces,
            travel: OnceLock::new(),
            overhead: OnceLock::new(),
        })
    }
}

/// Shipped assets and single-export previews never take a reader lock.
/// Only the opt-in editor can publish a different library during play.
enum Installed {
    Fixed(Arc<Library>),
    Editing(RwLock<Edition>),
}

struct Edition {
    library: Arc<Library>,
    revision: u64,
}

static KIT: OnceLock<Installed> = OnceLock::new();

pub(in crate::assembly_view) fn library() -> Arc<Library> {
    match KIT.get_or_init(|| {
        Installed::Fixed(Arc::new(
            Library::decode(ASSET).expect("invalid town fittings asset"),
        ))
    }) {
        Installed::Fixed(kit) => kit.clone(),
        Installed::Editing(kit) => kit.read().expect("workshop snapshot").library.clone(),
    }
}

/// Included only in visual cache keys. Looking up a key during startup
/// must not implicitly install the bundled asset ahead of a draft.
pub(in crate::assembly_view) fn revision() -> u64 {
    match KIT.get() {
        Some(Installed::Editing(kit)) => kit.read().expect("workshop snapshot").revision,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reject(name: &str, damage: impl FnOnce(&mut serde_json::Value)) -> &'static str {
        let length = u32::from_le_bytes(ASSET[8..12].try_into().expect("header")) as usize;
        let mut header: serde_json::Value =
            serde_json::from_slice(&ASSET[12..12 + length]).expect("manifest");
        let part = header["models"]
            .as_array_mut()
            .expect("models")
            .iter_mut()
            .find(|e| e["name"] == name)
            .expect("model");
        damage(part);
        let changed = serde_json::to_vec(&header).expect("changed manifest");
        let mut bytes = ASSET[..8].to_vec();
        bytes.extend((changed.len() as u32).to_le_bytes());
        bytes.extend(changed);
        bytes.extend(&ASSET[12 + length..]);
        Library::decode(&bytes)
            .err()
            .expect("accepted damaged fitting")
    }

    #[test]
    fn broken_chair_partitions_and_unreachable_grips_never_mount() {
        for key in ["pull", "vertex", "triangle"] {
            let reason = reject("dining", |m| m["chair"][key] = serde_json::json!(0));
            assert_eq!(reason, "invalid loose chair");
        }
        let reason = reject("side_chair", |m| {
            m["chair"]["grips"][1][1] = serde_json::json!(0)
        });
        assert_eq!(reason, "invalid loose chair");
    }

    #[test]
    fn luminous_surfaces_require_tight_unambiguous_bounds() {
        for fault in 0..5 {
            let reason = reject("daybed", |part| {
                let lights = &mut part["lights"];
                match fault {
                    0 => *lights = serde_json::json!([]),
                    1 => lights[0][1] = serde_json::json!(i16::MIN),
                    2 => lights[0][0] = serde_json::json!("task"),
                    3 => lights[0][2] = lights[0][5].clone(),
                    _ => *lights = serde_json::json!([lights[0], lights[0]]),
                }
            });
            assert!(reason.contains("light"), "{reason}");
        }
    }

    #[test]
    fn all_cooked_parts_are_closed_within_their_envelope_and_face_outward() {
        assert!(Library::decode(&ASSET[1..]).is_err());
        assert!(Library::decode(&ASSET[..ASSET.len() - 1]).is_err());
        let kit = library();
        assert_eq!(kit.pieces.len(), 57);
        let count = kit
            .check_draft(&kit)
            .expect("shipped kit must pass preview checks");
        eprintln!("{} modules, {count} outward triangles", kit.pieces.len());
    }

    #[test]
    fn draft_keeps_every_slot_and_rejects_bad_meshes_before_use() {
        let kit = library();
        let mut candidate = Library::decode(ASSET).unwrap();
        candidate.swatches[0].1 = [0.1, 0.5, 0.8];
        candidate.check_draft(&kit).expect("changed finish colour");
        candidate.swatches.swap(0, 1);
        assert!(candidate.check_draft(&kit).is_err());
        candidate.swatches.swap(0, 1);
        let mut part = candidate.pieces.remove(&Model::Basin).unwrap();
        assert!(candidate.check_draft(&kit).is_err());
        Arc::get_mut(&mut part).unwrap().footprint[0] += 1;
        candidate.pieces.insert(Model::Basin, part);
        assert!(
            candidate
                .check_draft(&kit)
                .unwrap_err()
                .contains("reservation")
        );
        let part = Arc::get_mut(candidate.pieces.get_mut(&Model::Basin).unwrap()).unwrap();
        part.footprint[0] -= 1;
        part.indices.swap(0, 1);
        assert!(
            candidate
                .check_draft(&kit)
                .unwrap_err()
                .contains("triangle")
        );
        let part = Arc::get_mut(candidate.pieces.get_mut(&Model::Basin).unwrap()).unwrap();
        part.indices.swap(0, 1);
        part.indices.truncate(part.indices.len() - 3);
        assert!(
            candidate
                .check_draft(&kit)
                .unwrap_err()
                .contains("unpaired")
        );
    }
}
