//! Small decorative groups placed on the fitted guest-room supports.

use super::*;
use worldgen::furnishing::lodging::GuestDecorKind;

pub(super) enum Support {
    Desk,
    Nightstand,
    Counter,
    Bookcase,
}

impl Support {
    fn height(self) -> f32 {
        match self {
            Self::Desk => 0.779,
            Self::Nightstand => 0.613,
            Self::Counter => court::COUNTER_TOP,
            Self::Bookcase => 1.755,
        }
    }
}

pub(super) struct Models {
    maple: Handle<WorldAsset>,
    ceramics: Handle<WorldAsset>,
    correspondence: Handle<WorldAsset>,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let scene = |path| server.load(GltfAssetLabel::Scene(0).from_asset(path));
        Self {
            maple: scene("kits/models/workroom-desk-maple.glb"),
            ceramics: scene("kits/models/workroom-table-ceramics.glb"),
            correspondence: scene("kits/models/workroom-correspondence.glb"),
        }
    }

    pub(super) fn place(
        &self,
        commands: &mut Commands,
        parent: Entity,
        kind: GuestDecorKind,
        support: Support,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
    ) {
        let height = support.height();
        let mut batch = Batch::default();
        match kind {
            GuestDecorKind::DeskReading => notebook(&mut batch, height),
            GuestDecorKind::Stationery => {
                let at = Vec3::new(0.192, height, 0.108);
                mount(commands, parent, &self.correspondence, at, 1.);
                letters(&mut batch, height);
            }
            GuestDecorKind::CeramicAndTree => {
                // Both props occupy the rear half of even the narrow nightstand.
                // The finite stock strip is along the front face.
                mount(
                    commands,
                    parent,
                    &self.maple,
                    Vec3::new(-0.158, height, 0.106),
                    0.58,
                );
                mount(
                    commands,
                    parent,
                    &self.ceramics,
                    Vec3::new(0.195, height, 0.115),
                    0.57,
                );
            }
            GuestDecorKind::ShelfCollection => {
                // The crown leaves the lending shelf and its existing books clear.
                mount(
                    commands,
                    parent,
                    &self.ceramics,
                    Vec3::new(0.227, height, 0.018),
                    0.61,
                );
                souvenir_books(&mut batch, height);
            }
        }
        batch.spawn(commands, meshes, assets, parent);
    }
}

fn mount(
    commands: &mut Commands,
    parent: Entity,
    handle: &Handle<WorldAsset>,
    at: Vec3,
    scale: f32,
) {
    commands.spawn((
        WorldAssetRoot(handle.clone()),
        Transform::from_translation(at).with_scale(Vec3::splat(scale)),
        ChildOf(parent),
    ));
}

fn notebook(batch: &mut Batch, top: f32) {
    let linen = color([0.30, 0.42, 0.39], 1.);
    let cream = color([0.91, 0.845, 0.68], 1.);
    let ink = color([0.43, 0.48, 0.44], 1.);
    let spine = color([0.54, 0.39, 0.27], 1.);
    let z = 0.103;
    batch.box_at(
        Vec3::new(-0.072, top + 0.006, z),
        Vec3::new(0.361, 0.012, 0.237),
        linen,
    );
    for side in [-1., 1.] {
        let turn = Quat::from_rotation_z(side * 0.08);
        let page = Vec3::new(-0.072 + side * 0.078, top + 0.021, z);
        batch.oriented_box(page, Vec3::new(0.154, 0.016, 0.201), turn, cream);
        for (i, width) in [0.084, 0.099, 0.092, 0.063].into_iter().enumerate() {
            let line = Vec3::new(-0.011, 0.009, -0.049 + i as f32 * 0.025);
            batch.oriented_box(
                page + turn * line,
                Vec3::new(width, 0.002, 0.0025),
                turn,
                ink,
            );
        }
    }
    batch.box_at(
        Vec3::new(-0.072, top + 0.015, z),
        Vec3::new(0.009, 0.016, 0.192),
        spine,
    );
    batch.oriented_box(
        Vec3::new(0.180, top + 0.010, 0.109),
        Vec3::new(0.014, 0.016, 0.182),
        Quat::from_rotation_y(-0.24),
        color([0.35, 0.224, 0.155], 1.),
    );
}

fn letters(batch: &mut Batch, top: f32) {
    for (i, (turn, shade)) in [(-0.13, [0.80, 0.77, 0.66]), (0.07, [0.90, 0.86, 0.74])]
        .into_iter()
        .enumerate()
    {
        batch.oriented_box(
            Vec3::new(
                -0.131 + i as f32 * 0.017,
                top + 0.004 + i as f32 * 0.007,
                0.104,
            ),
            Vec3::new(0.247, 0.007, 0.161),
            Quat::from_rotation_y(turn),
            color(shade, 1.),
        );
    }
    batch.box_at(
        Vec3::new(-0.099, top + 0.019, 0.086),
        Vec3::new(0.031, 0.006, 0.145),
        color([0.488, 0.316, 0.26], 1.),
    );
}

fn souvenir_books(batch: &mut Batch, top: f32) {
    for (i, (width, turn, shade)) in [
        (0.270, 0.06, [0.35, 0.305, 0.243]),
        (0.236, -0.12, [0.301, 0.388, 0.370]),
        (0.206, 0.10, [0.554, 0.322, 0.239]),
    ]
    .into_iter()
    .enumerate()
    {
        let at = Vec3::new(-0.171, top + 0.013 + i as f32 * 0.025, -0.016);
        let turn = Quat::from_rotation_y(turn);
        batch.oriented_box(at, Vec3::new(width, 0.025, 0.173), turn, color(shade, 1.));
        batch.oriented_box(
            at + turn * Vec3::new(0.0, 0., -0.005),
            Vec3::new(width * 0.89, 0.014, 0.172),
            turn,
            color([0.822, 0.763, 0.629], 1.),
        );
    }
}
