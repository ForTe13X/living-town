//! A fitted motor-court register, work desk and collections use independent, physical supports.
use super::*;
use worldgen::motel::GalleryReception;

pub(super) fn table(marks: &[RoomDressing], slot: &worldgen::PropSlot) -> bool {
    slot.role == PropRole::Table
        && marks.iter().any(|m| {
            m.anchor == slot.point
                && matches!(
                    m.kind,
                    DressingKind::Register
                        | DressingKind::Computer
                        | DressingKind::Bonsai
                        | DressingKind::Earthenware
                )
        })
}

type Scene = Handle<WorldAsset>;
pub(super) struct Models {
    bookcase: Scene,
    register: Scene,
    computer: Scene,
    papers: Scene,
    counter: [Scene; 2],
    desk: Scene,
    pub(super) tree: Scene,
    pub(super) pottery: Scene,
}
impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let get = |s: &str| {
            server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/gallery-{s}.glb")))
        };
        Self {
            bookcase: get("bookcase"),
            register: get("register"),
            computer: get("terminal"),
            papers: get("ledger"),
            counter: ["counter-oak", "counter-laminate"].map(get),
            tree: get("miniature-tree"),
            pottery: get("stoneware"),
            desk: server
                .load(GltfAssetLabel::Scene(0).from_asset("kits/models/guest-writing-desk.glb")),
        }
    }
    pub(super) fn counter(
        &self,
        cmd: &mut Commands,
        root: Entity,
        at: Vec3,
        slot: &worldgen::PropSlot,
        g: &worldgen::motel::MotelGallery,
    ) -> Entity {
        let (dx, dz) = SIDES[usize::from(slot.facing)];
        let end_to_side = g.counter_run.iter().any(|s| {
            let offset = (s.point.x - slot.point.x, s.point.y - slot.point.y);
            offset == (dx, dz) || offset == (-dx, -dz)
        });
        let transform = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)))
            .with_scale(Vec3::new(
                1. / 0.963,
                1.,
                if end_to_side { 1. / 0.707 } else { 1. },
            ));
        cmd.spawn((
            WorldAssetRoot(
                self.counter[usize::from(g.reception == GalleryReception::DeskComputer)].clone(),
            ),
            transform,
            Visibility::Hidden,
            ChildOf(root),
        ))
        .id()
    }
    pub(super) fn spawn(
        &self,
        cmd: &mut Commands,
        e: Entity,
        mark: &RoomDressing,
        role: PropRole,
        (offset, turn): (Vec3, Quat),
        court: Option<&court::Models>,
    ) {
        let mut scene = |handle: &Scene, at| {
            cmd.spawn((
                WorldAssetRoot(handle.clone()),
                Transform::from_translation(at).with_rotation(turn),
                ChildOf(e),
            ));
        };
        use DressingKind::*;
        if role == PropRole::Table && matches!(mark.kind, Computer | Bonsai | Earthenware) {
            scene(&self.desk, Vec3::ZERO);
        }
        if court.is_some_and(|models| models.furnishing(cmd, e, mark, offset, turn)) {
            return;
        }
        let model = match mark.kind {
            Register => &self.register,
            Computer => &self.computer,
            Paperwork => &self.papers,
            Bookcase => &self.bookcase,
            Bonsai => &self.tree,
            Earthenware => &self.pottery,
            Painting => return,
        };
        cmd.spawn((
            WorldAssetRoot(model.clone()),
            Transform::from_translation(offset).with_rotation(turn),
            ChildOf(e),
        ));
    }
}
