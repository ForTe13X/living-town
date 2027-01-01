//! One coordinate frame for authored fittings, attachments and live parts.
//! Floor adapters choose the models and their frames. Nothing here needs
//! to know how the building was generated or where its walls meet.
pub(super) mod bedding;
pub(super) mod bedroll;
pub(super) mod contact;
pub(super) mod cook;
pub(super) mod counter;
pub(super) mod dining;
pub(super) mod eating;
pub(super) mod illumination;
pub(super) mod live;
pub(super) mod models;
pub(super) mod operation;
mod run;
pub(super) use run::Run;
pub(super) mod trundle;
pub(super) mod washroom;
pub(super) mod water;

use super::{Batch, Tint, color, mix_color};
use bevy::prelude::*;
use models::{Model, Template, library};
use worldgen::design::ArchitecturalGenre;

pub(super) const MM: f32 = 0.001;

pub(super) fn mul_tint(t: Tint, f: f32) -> Tint {
    [t[0] * f, t[1] * f, t[2] * f, t[3]]
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub origin: Vec3,
    pub rot: Quat,
}

impl Frame {
    pub(super) fn point(self, p: Vec3) -> Vec3 {
        self.origin + self.rot * p
    }
}

/// Apply the site's finish schedule to the authored material slots.
/// Hardware, paper, screens and safety markings retain their purpose.
pub(super) struct Finishes {
    pub colors: Vec<Tint>,
}

impl Finishes {
    pub(super) fn styled(
        trim: [f32; 3],
        accent: [f32; 3],
        wall: [f32; 3],
        genre: ArchitecturalGenre,
    ) -> Self {
        use ArchitecturalGenre::*;
        let light = matches!(
            genre,
            NordicTimberBrick | JapaneseMinimalConcrete | MassTimberContemporary
        );
        let dark = matches!(genre, ArtsAndCrafts | MachiyaTimber | IndustrialHeritage);
        let colors = library()
            .swatches
            .iter()
            .map(|(name, base)| match name.as_str() {
                "timber" if light => mix_color(*base, [0.87, 0.71, 0.50], 0.65),
                "timber" if dark => mix_color(*base, trim, 0.4),
                "stain" => mix_color(*base, trim, 0.46),
                "coat" => mix_color(*base, accent, 0.70),
                "band" if genre == ArtDeco => color([0.84, 0.65, 0.32], 1.),
                "band" => mix_color(*base, trim, 0.36),
                "wool" => mix_color(*base, accent, 0.68),
                "ivory" => mix_color(*base, wall, 0.26),
                _ => color(*base, 1.),
            })
            .collect();
        Self { colors }
    }
}

#[derive(Clone)]
pub(super) struct Fitted {
    pub frame: Frame,
    pub scale: Vec3,
    pub model: std::sync::Arc<Template>,
}

/// Only the fixed geometry and lights depend on the backing. Live contacts,
/// outlets and moving parts keep the original fit in either installation.
#[derive(Clone)]
pub(super) struct Mounted {
    pub fit: Fitted,
    cutoff: Option<models::Split>,
}

impl From<Fitted> for Mounted {
    fn from(fit: Fitted) -> Self {
        Self {
            cutoff: fit.model.wall,
            fit,
        }
    }
}

impl Mounted {
    pub(super) fn emit(&self, batch: &mut Batch, finishes: &Finishes) {
        if let Some(end) = self
            .cutoff
            .or_else(|| self.fit.model.chair.map(|c| c.split))
        {
            self.fit
                .emit_section(batch, finishes, 0..end.vertex, 0..end.triangle * 3);
        } else {
            self.fit.emit(batch, finishes);
        }
    }
}

impl Fitted {
    pub(super) fn with_backing(&self, supported: impl FnOnce() -> bool) -> Mounted {
        Mounted {
            fit: self.clone(),
            cutoff: self.model.wall.filter(|_| !supported()),
        }
    }

    pub(in crate::assembly_view) fn jets(&self) -> impl Iterator<Item = (Vec3, f32, f32)> {
        self.model.jets.iter().copied().map(move |span| {
            let [x, top, z, base, r] = span.map(|v| f32::from(v) * MM);
            let origin = self.frame.point(self.scale * Vec3::new(x, top, z));
            (
                origin,
                (top - base) * self.scale.y,
                r * self.scale.x.min(self.scale.z),
            )
        })
    }

    pub(super) fn trays(&self) -> &[models::Tray] {
        &self.model.trays
    }

    pub(super) fn emit(&self, batch: &mut Batch, finishes: &Finishes) {
        let split = self
            .model
            .drive
            .map(|d| d.split)
            .or_else(|| self.model.slide.map(|s| s.split));
        let (nv, nt) = split.map_or((self.model.vertices.len(), self.model.indices.len()), |s| {
            (s.vertex, s.triangle * 3)
        });
        self.emit_section(batch, finishes, 0..nv, 0..nt);
    }

    fn emit_section(
        &self,
        batch: &mut Batch,
        finishes: &Finishes,
        vertices: std::ops::Range<usize>,
        indices: std::ops::Range<usize>,
    ) {
        let base = batch.positions.len() as u32;
        let normal_scale = self.scale.recip();
        let first = vertices.start as u32;
        batch.positions.reserve(vertices.len());
        batch.normals.reserve(vertices.len());
        batch.colors.reserve(vertices.len());
        for v in &self.model.vertices[vertices] {
            batch
                .positions
                .push(self.frame.point(self.scale * v.xyz).to_array());
            let normal = self.frame.rot * (normal_scale * v.normal).normalize();
            batch.normals.push(normal.to_array());
            batch
                .colors
                .push(mul_tint(finishes.colors[v.finish], v.exposure));
        }
        batch.indices.extend(
            self.model.indices[indices]
                .iter()
                .map(|&n| base + (u32::from(n) - first)),
        );
    }
}
