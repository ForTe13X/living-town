//! A rendered installation has one address and a set of attachments.
//! Keep the live parts at that address even when a load is drawn on
//! a separate parent, such as the plate belonging to a chair.
use super::*;
use crate::assembly_view::{ViewAssets, design};
use std::sync::Arc;
use worldgen::{Point, design::DesignSchool};

pub(super) fn delta(from: Point, to: Point) -> Vec3 {
    Vec3::new((to.x - from.x) as f32, 0., (to.y - from.y) as f32)
}

pub(in crate::assembly_view) struct Run {
    site: Point,
    finishes: Arc<Finishes>,
}

impl Run {
    pub(in crate::assembly_view) fn new(site: Point, school: DesignSchool) -> Self {
        Self {
            site,
            finishes: Arc::new(home_finishes(school)),
        }
    }

    pub(in crate::assembly_view) fn install_bed(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        fit: worldgen::furnishing::service::BedInstallation,
    ) {
        let side = fit.side;
        let bed = trundle::head(side.at.point, side.approach);
        let mechanism = trundle::Trundle::new(bed.frame, self.finishes.clone());
        let cabinet = fit.overhead.map(|s| trundle::bridge(s.facing));
        self.install_at(
            commands,
            meshes,
            assets,
            parent,
            side.at,
            std::iter::once(bed).chain(cabinet),
        );
        live::install_one(commands, parent, self.site, side.at, mechanism);
    }

    pub(super) fn install_lap_tray(
        &self,
        commands: &mut Commands,
        parent: Entity,
        at: worldgen::storeys::StoreyPosition,
        tray: Fitted,
    ) {
        let meal = cook::Cooking::new(tray, || self.finishes.clone()).expect("tray with china");
        live::install_one(commands, parent, self.site, at, meal);
    }

    pub(super) fn install_at(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        at: worldgen::storeys::StoreyPosition,
        pieces: impl IntoIterator<Item = impl Into<Mounted>>,
    ) {
        let mut batch = Batch::default();
        for piece in pieces {
            let mounted = piece.into();
            mounted.emit(&mut batch, &self.finishes);
            mounted.install_lights(commands, parent, self.site, at);
            let fit = mounted.fit;
            fit.install_chair(
                commands,
                (meshes, assets),
                parent,
                self.site,
                at,
                &self.finishes,
            );
            if let Some(tap) = water::Outlet::new(&fit) {
                live::install_one(commands, parent, self.site, at, tap);
            }
            if let Some(meal) = cook::Cooking::new(fit, || self.finishes.clone()) {
                live::install_one(commands, parent, self.site, at, meal);
            }
        }
        batch.spawn(commands, meshes, assets, parent);
    }
}

pub(super) fn home_finishes(school: DesignSchool) -> Finishes {
    let (wall, trim, frame) = design::palette(school);
    let genre = match school {
        DesignSchool::ArtsAndCrafts => ArchitecturalGenre::ArtsAndCrafts,
        DesignSchool::ArtDeco => ArchitecturalGenre::ArtDeco,
        DesignSchool::Bauhaus => ArchitecturalGenre::BauhausModern,
    };
    Finishes::styled(frame, trim, wall, genre)
}
