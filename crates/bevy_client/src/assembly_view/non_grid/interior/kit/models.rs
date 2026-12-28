//! Read the indexed meshes and usable shelf volumes once. This is a
//! versioned build asset, with no Houdini dependency in the game.
use bevy::prelude::Vec3;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

const ASSET: &[u8] =
    include_bytes!("../../../../../../../assets/kits/geometry/town-fittings-v1.bin");
const VERTEX: usize = 11;
const TRIANGLE: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Model {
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
}

#[derive(Deserialize)]
struct Manifest {
    finishes: Vec<(String, String)>,
    models: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: Model,
    footprint: [u16; 2],
    vertices: usize,
    triangles: usize,
    trays: Vec<[i16; 5]>,
    contact: Option<Contact>,
    picture: Option<[i16; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Purpose {
    Sit,
    Sleep,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct Contact(pub Purpose, pub i16, pub i16, pub i16, pub u8);

pub(super) struct Corner {
    pub xyz: Vec3,
    pub normal: Vec3,
    pub finish: usize,
    pub exposure: f32,
}

pub(in crate::assembly_view::non_grid::interior) struct Tray {
    pub y: f32,
    pub width: f32,
    pub front: f32,
    pub depth: f32,
    pub room: f32,
}

pub(super) struct Template {
    pub footprint: [u16; 2],
    pub vertices: Vec<Corner>,
    pub indices: Vec<u16>,
    pub trays: Vec<Tray>,
    pub contact: Option<Contact>,
    pub picture: Option<[i16; 4]>,
}

pub(super) struct Library {
    pub swatches: Vec<(String, [f32; 3])>,
    pub pieces: BTreeMap<Model, Template>,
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
                Model::Club | Model::Cinema | Model::Waiting | Model::Dining => Some(Purpose::Sit),
                Model::Single | Model::Double => Some(Purpose::Sleep),
                _ => None,
            };
            if entry.contact.map(|c| c.0) != purpose || entry.contact.is_some_and(|c| c.4 >= 4) {
                return Err("invalid fitting contact");
            }
            let decks = match entry.name {
                Model::Market | Model::Dispensary => 5,
                Model::Pallet => 4,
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
            let model = Template {
                picture: entry.picture,
                contact: entry.contact,
                footprint: entry.footprint,
                vertices,
                indices,
                trays,
            };
            if pieces.insert(entry.name, model).is_some() {
                return Err("duplicate fitting");
            }
        }
        if !data.is_empty() {
            return Err("unexpected mesh data");
        }
        Ok(Self { swatches, pieces })
    }
}

pub(super) fn library() -> &'static Library {
    static KIT: OnceLock<Library> = OnceLock::new();
    KIT.get_or_init(|| Library::decode(ASSET).expect("invalid town fittings asset"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_cooked_parts_are_closed_within_their_envelope_and_face_outward() {
        assert!(Library::decode(&ASSET[1..]).is_err());
        assert!(Library::decode(&ASSET[..ASSET.len() - 1]).is_err());
        let kit = library();
        assert_eq!(kit.pieces.len(), 20);
        let mut count = 0;
        for (name, m) in &kit.pieces {
            let [x, z] = m.footprint.map(|v| f32::from(v) * 0.0005);
            assert!(m.vertices.iter().any(|v| v.xyz.y == 0.));
            for vertex in &m.vertices {
                let p = vertex.xyz;
                assert!(
                    p.x.abs() <= x && p.z.abs() <= z && (0.0..=2.4).contains(&p.y),
                    "{name:?} {p:?}"
                );
                assert!((0.39..=1.).contains(&vertex.exposure));
            }
            let mut edges = BTreeMap::<_, i32>::new();
            for triangle in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| &m.vertices[usize::from(triangle[i])]);
                let face = (b.xyz - a.xyz).cross(c.xyz - a.xyz);
                for (from, to) in [(a, b), (b, c), (c, a)] {
                    assert!(face.dot(from.normal) > 0., "{name:?} face {count}");
                    let mut edge = [
                        from.xyz.to_array().map(f32::to_bits),
                        to.xyz.to_array().map(f32::to_bits),
                    ];
                    let direction = if edge[0] < edge[1] { 1i32 } else { -1 };
                    edge.sort();
                    *edges.entry(edge).or_default() += direction;
                }
                count += 1;
            }
            assert!(edges.values().all(|&e| e == 0), "{name:?} unpaired edge");
        }
        eprintln!("{} modules, {count} outward triangles", kit.pieces.len());
    }
}
