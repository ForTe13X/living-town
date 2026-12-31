//! Workshop exports go through the same reader on startup and during play.
use super::{ASSET, Edition, Installed, KIT, Library, Template};
use bevy::prelude::{App, First, World};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::Path,
    sync::{Arc, RwLock},
    time::{Duration, Instant, SystemTime},
};

mod watch;

struct Draft {
    library: Library,
    triangles: usize,
    hash: blake3::Hash,
}

impl Draft {
    fn report(&self, path: &Path) {
        eprintln!(
            "Fittings draft {} ({} models, {} triangles, BLAKE3 {})",
            path.display(),
            self.library.pieces.len(),
            self.triangles,
            self.hash
        );
    }
}

#[derive(Clone, Copy)]
struct Seen {
    modified: Option<SystemTime>,
    length: u64,
    checked: Instant,
    hash: blake3::Hash,
}

fn read(path: &Path, shipped: &Library, seen: &mut Option<Seen>) -> Result<Option<Draft>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("expected a workshop file".into());
    }
    let modified = metadata.modified().ok();
    let length = metadata.len();
    // Check the content periodically even on filesystems with coarse
    // timestamps, or when a copy tool preserves the source timestamp.
    if seen.is_some_and(|s| {
        s.length == length && s.modified == modified && s.checked.elapsed() < Duration::from_secs(4)
    }) {
        return Ok(None);
    }
    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    if length > MAX_BYTES {
        return Err("fittings draft exceeds 64 MiB".into());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != length {
        return Err("workshop file changed while reading".into());
    }
    let hash = blake3::hash(&bytes);
    // Remember rejected content too. An expensive malformed mesh only
    // needs its topology checked once per edit.
    let previous = seen.replace(Seen {
        modified,
        length,
        checked: Instant::now(),
        hash,
    });
    if previous.is_some_and(|s| s.hash == hash) {
        return Ok(None);
    }
    let library = Library::decode(&bytes)?;
    let triangles = library.check_draft(shipped)?;
    Ok(Some(Draft {
        library,
        triangles,
        hash,
    }))
}

pub(crate) fn preview_fittings(app: &mut App, path: &Path, watch: bool) -> Result<(), String> {
    let shipped = Library::decode(ASSET)?;
    let mut seen = None;
    let draft = read(path, &shipped, &mut seen)?.expect("first read has no predecessor");
    let hash = draft.hash;
    draft.report(path);
    let library = Arc::new(draft.library);
    let installed = if watch {
        Installed::Editing(RwLock::new(Edition {
            library,
            revision: 0,
        }))
    } else {
        Installed::Fixed(library)
    };
    KIT.set(installed)
        .map_err(|_| "fittings library already in use")?;
    if let Some(Installed::Editing(active)) = KIT.get() {
        let mut watcher = watch::Watcher::new(path, shipped, seen, hash);
        // Publish between frames, never in parallel with room or pose systems.
        app.add_systems(First, move |_: &mut World| watcher.tick(active));
    }
    Ok(())
}

impl Library {
    // Keep the catalogue addressable by every room and every season. Colours
    // may change, but a finish name and its slot still identify one material.
    pub(super) fn check_draft(&self, shipped: &Library) -> Result<usize, String> {
        if self
            .swatches
            .iter()
            .map(|s| &s.0)
            .ne(shipped.swatches.iter().map(|s| &s.0))
        {
            return Err("finish names or order changed".into());
        }
        if self.pieces.keys().ne(shipped.pieces.keys()) {
            return Err("draft catalogue differs from the client".into());
        }
        let mut count = 0;
        for (name, part) in &self.pieces {
            if part.footprint != shipped.pieces[name].footprint {
                return Err(format!("{name:?} changed its floor reservation"));
            }
            part.check_shell().map_err(|e| format!("{name:?} {e}"))?;
            count += part.indices.len() / 3;
        }
        Ok(count)
    }
}

impl Template {
    fn check_shell(&self) -> Result<(), &'static str> {
        let [x, z] = self.footprint.map(|v| f32::from(v) * 0.0005);
        for vertex in &self.vertices {
            let p = vertex.xyz;
            if p.x.abs() > x || p.z.abs() > z || !(0.0..=2.4).contains(&p.y) {
                return Err("vertex outside its envelope");
            }
            if !(0.39..=1.).contains(&vertex.exposure) {
                return Err("invalid exposure");
            }
        }
        // Weld only for the topology check. Shading splits remain intact.
        let mut edges = BTreeMap::<_, i32>::new();
        for triangle in self.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| &self.vertices[usize::from(triangle[i])]);
            let face = (b.xyz - a.xyz).cross(c.xyz - a.xyz);
            for (from, to) in [(a, b), (b, c), (c, a)] {
                if face.dot(from.normal) <= 0. {
                    return Err("reversed or degenerate triangle");
                }
                let mut edge = [
                    from.xyz.to_array().map(f32::to_bits),
                    to.xyz.to_array().map(f32::to_bits),
                ];
                let direction = if edge[0] < edge[1] { 1 } else { -1 };
                edge.sort();
                *edges.entry(edge).or_default() += direction;
            }
        }
        if edges.values().any(|&n| n != 0) {
            return Err("unpaired edge");
        }
        Ok(())
    }
}
