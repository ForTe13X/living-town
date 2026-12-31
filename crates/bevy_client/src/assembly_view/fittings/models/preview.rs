//! An artist can launch the same playable room after each workshop export.
//! Install once, before world discovery or render workers touch the library.
use super::{ASSET, KIT, Library, Template};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

pub(crate) fn preview_fittings(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("expected a workshop file".into());
    }
    // The binary format addresses 16-bit vertices and triangles per model.
    // Cap a mistaken file selection before allocating its stated length.
    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("fittings draft exceeds 64 MiB".into());
    }
    let candidate = Library::decode(&bytes)?;
    let shipped = Library::decode(ASSET)?;
    let triangles = candidate.check_draft(&shipped)?;
    let pieces = candidate.pieces.len();
    KIT.set(candidate)
        .map_err(|_| "fittings library already in use")?;
    eprintln!(
        "Fittings draft {} ({pieces} models, {triangles} triangles, BLAKE3 {})",
        path.display(),
        blake3::hash(&bytes)
    );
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
