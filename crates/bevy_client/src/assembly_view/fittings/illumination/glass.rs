//! Match a local light to the exact luminous triangles of a cooked part.
//! No dimension here depends on a furniture style or a room type.
use super::super::{MM, models::Corner};
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::assembly_view) enum Mode {
    Reading,
    Task,
    Landing,
}

impl Mode {
    fn glass(finish: &str) -> Option<Self> {
        match finish {
            "opal" => Some(Self::Reading),
            "frost" => Some(Self::Task),
            "etched" => Some(Self::Landing),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
pub(in crate::assembly_view) struct Mark(Mode, i16, i16, i16, i16, i16, i16);

pub(in crate::assembly_view) struct Source {
    pub(super) slot: usize,
    pub(super) mode: Mode,
    pub(super) centre: Vec3,
    pub(super) size: Vec3,
    pub(super) triangles: Vec<u16>,
}

impl Source {
    pub(in crate::assembly_view::fittings) fn starts_after(&self, first: usize) -> bool {
        self.triangles.iter().all(|&v| usize::from(v) >= first)
    }
}

impl Mark {
    fn bounds(&self) -> (Vec3, Vec3) {
        let Self(_, x, y, z, u, v, w) = *self;
        let mm = |p: [i16; 3]| Vec3::from_array(p.map(f32::from)) * MM;
        (mm([x, y, z]), mm([u, v, w]))
    }
}

pub(in crate::assembly_view) fn decode(
    marks: &[Mark],
    swatches: &[(String, [f32; 3])],
    vertices: &[Corner],
    indices: &[u16],
) -> Result<Vec<Source>, &'static str> {
    // Fixtures without glass need no allocations or second triangle pass.
    if marks.is_empty() {
        if vertices
            .iter()
            .any(|v| Mode::glass(&swatches[v.finish].0).is_some())
        {
            return Err("missing light");
        }
        return Ok(Vec::new());
    }
    if marks.len() > vertices.len() / 4 {
        return Err("too many light sources");
    }
    let mut owners = vec![None; vertices.len()];
    let mut lamps = Vec::with_capacity(marks.len());
    for (i, mark) in marks.iter().enumerate() {
        let (lo, hi) = mark.bounds();
        if !lo.cmplt(hi).all() {
            return Err("empty light");
        }
        let mut min = Vec3::INFINITY;
        let mut max = Vec3::NEG_INFINITY;
        for (j, v) in vertices.iter().enumerate() {
            if Mode::glass(&swatches[v.finish].0) != Some(mark.0)
                || !lo.cmple(v.xyz).all()
                || !hi.cmpge(v.xyz).all()
            {
                continue;
            }
            if owners[j].replace(i).is_some() {
                return Err("overlapping light sources");
            }
            min = min.min(v.xyz);
            max = max.max(v.xyz);
        }
        // The vertex and the mark use the same integer millimetre grid.
        if min != lo || max != hi {
            return Err("detached light source");
        }
        lamps.push(Source {
            slot: i,
            mode: mark.0,
            centre: (lo + hi) * 0.5,
            size: hi - lo,
            triangles: Vec::new(),
        });
    }
    if vertices
        .iter()
        .zip(&owners)
        .any(|(v, owner)| owner.is_none() && Mode::glass(&swatches[v.finish].0).is_some())
    {
        return Err("unbound luminous glass");
    }
    for face in indices.chunks_exact(3) {
        let index = owners[usize::from(face[0])];
        if face[1..].iter().any(|&v| owners[usize::from(v)] != index) {
            return Err("split light surface");
        }
        if let Some(i) = index {
            lamps[i].triangles.extend_from_slice(face);
        }
    }
    if lamps.iter().any(|l| l.triangles.is_empty()) {
        return Err("invisible light source");
    }
    Ok(lamps)
}
