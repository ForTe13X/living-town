//! The two work areas are fitted from signed hospital geometry. Inventory owns the contents.
use super::*;
use inhabited::stock::FittedTop;
use worldgen::PropSlot;
use worldgen::regional::ClinicalAlcove;

const CASE_TOP: f32 = 0.907;
const CART_TOP: f32 = 0.803;
type Scene = Handle<WorldAsset>;

pub(super) fn fixtures(room: &ClinicalAlcove) -> impl Iterator<Item = PropSlot> {
    room.counters
        .into_iter()
        .chain(room.shelves)
        .chain([room.chair, room.work_cart, room.store_cart, room.iv_stand])
        .chain(room.notice_table)
        .chain(room.desk_computer)
        .chain(room.hall_plant)
}

pub(super) fn stock(room: &ClinicalAlcove, trays: &mut Vec<(Point, FittedTop)>) {
    // Universal centre clearance at the L works even when the facing of its interaction
    // socket points across the physical turn. End bays have room for the full refill.
    for slot in room.counters {
        trays.push((
            slot.point,
            FittedTop::Furniture((Vec3::new(0., CASE_TOP, 0.), Vec2::new(0.663, 0.484))),
        ));
    }
    for slot in [room.work_cart, room.store_cart] {
        trays.push((
            slot.point,
            FittedTop::Furniture((Vec3::new(0., CART_TOP, 0.), Vec2::new(0.535, 0.352))),
        ));
    }
    for slot in room.shelves {
        trays.push((slot.point, FittedTop::MedicalShelves));
    }
    for slot in [room.notice_table, room.desk_computer]
        .into_iter()
        .flatten()
    {
        trays.push((
            slot.point,
            FittedTop::Furniture((Vec3::new(0., 0.779, -0.219), Vec2::new(0.64, 0.135))),
        ));
    }
}

pub(super) struct Models {
    fronts: [Scene; 2],
    corner: Scene,
    end: Scene,
    rack: Scene,
    cart: Scene,
    pole: Scene,
    chair: Scene,
    board: Scene,
    desk: Scene,
    plant: Scene,
    panorama: Scene,
    partition: Scene,
}
impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let get = |name: &str| {
            server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
        };
        Self {
            fronts: ["nursing-doors", "nursing-drawers"].map(get),
            corner: get("nursing-corner"),
            end: get("nursing-end"),
            rack: get("nursing-reserve-rack"),
            cart: get("nursing-tool-cart"),
            pole: get("nursing-iv-stand"),
            chair: get("nursing-task-chair"),
            board: get("nursing-noticeboard"),
            desk: get("guest-writing-desk"),
            plant: get("gallery-ficus"),
            panorama: get("nursing-river-diptych"),
            partition: get("nursing-hall-partition"),
        }
    }

    pub(super) fn spawn(
        &self,
        cmd: &mut Commands,
        room: &ClinicalAlcove,
        scene: &mut RoomView<'_>,
    ) {
        let mut at = |cmd: &mut Commands, slot: PropSlot, facing, asset: &Scene| {
            let base = scene.section.base(
                StoreyPosition {
                    point: slot.point,
                    level: room.level,
                },
                BuildingKind::Hospital,
            );
            let root = cmd
                .spawn((
                    Transform::from_translation(base).with_rotation(yaw(facing)),
                    Visibility::Hidden,
                    ChildOf(scene.root),
                ))
                .id();
            scene.items.push((slot.point, root));
            let mesh = cmd
                .spawn((
                    WorldAssetRoot(asset.clone()),
                    Transform::IDENTITY,
                    ChildOf(root),
                ))
                .id();
            (root, mesh)
        };
        for (i, &slot) in room.counters.iter().enumerate() {
            if i == 2 {
                let facing =
                    corner_facing(room.counters[1].point, slot.point, room.counters[3].point);
                at(cmd, slot, facing, &self.corner);
            } else if i == 4 {
                at(cmd, slot, slot.facing, &self.end);
            } else {
                // The end case with bandages is a drawer stack; alternate the other doors and
                // drawers along each leg, letting the real corner supply the continuous return.
                at(
                    cmd,
                    slot,
                    slot.facing,
                    &self.fronts[usize::from(i == 0 || i == 3)],
                );
            }
        }
        for slot in room.shelves {
            at(cmd, slot, slot.facing, &self.rack);
        }
        for slot in [room.work_cart, room.store_cart] {
            at(cmd, slot, slot.facing, &self.cart);
        }
        at(cmd, room.chair, room.chair.facing, &self.chair);
        at(cmd, room.iv_stand, room.iv_stand.facing, &self.pole);
        if let Some(slot) = room.hall_plant {
            at(cmd, slot, slot.facing, &self.plant);
        }
        if let Some(w) = &room.waiting {
            let [left, right] = w.sofa;
            let turn = yaw(left.facing);
            let offset = turn.inverse() * (ground(right.point) - ground(left.point)) * 0.5;
            let (parent, mesh) = at(cmd, left, left.facing, &self.panorama);
            // Retain the painting on the wall socket between the backs of the two cushions.
            cmd.entity(mesh).insert((
                Transform::from_translation(offset),
                ExteriorDetailFacing(turn * Vec3::NEG_Z),
            ));
            self.wall(cmd, parent, scene.floor, left);
        }
        if let Some(slot) = room.notice_table {
            let (parent, _) = at(cmd, slot, slot.facing, &self.desk);
            self.wall(cmd, parent, scene.floor, slot);
            cmd.spawn((
                WorldAssetRoot(self.board.clone()),
                Transform::IDENTITY,
                ExteriorDetailFacing(yaw(slot.facing) * Vec3::NEG_Z),
                ChildOf(parent),
            ));
        }
        if let Some(slot) = room.desk_computer {
            let (parent, _) = at(cmd, slot, slot.facing, &self.desk);
            scene.office.terminal(
                cmd,
                parent,
                slot.facing,
                Vec3::new(-0.08, 0.779, 0.102),
                Quat::IDENTITY,
            );
        }
    }
    // Follow the existing opaque partition until a door, opening or end of room.
    // The normal camera cut hides both the artwork and supporting wall from the back.
    fn wall(&self, cmd: &mut Commands, parent: Entity, floor: &FloorPlan, slot: PropSlot) {
        let (dx, dz) = SIDES[usize::from(slot.facing)];
        let supports = |x: i32| {
            let seat = Point::new(slot.point.x - dz * x, slot.point.y + dx * x);
            floor.cell(seat) == floor.cell(slot.point)
                && floor.cell(Point::new(seat.x - dx, seat.y - dz)) == Some(FloorCellKind::Wall)
        };
        if !supports(0) {
            return;
        }
        let mut left = 0;
        let mut right = 0;
        while supports(left - 1) {
            left -= 1;
        }
        while supports(right + 1) {
            right += 1;
        }
        cmd.spawn((
            WorldAssetRoot(self.partition.clone()),
            Transform::from_xyz((left + right) as f32 * 0.5, 0., 0.).with_scale(Vec3::new(
                (right - left + 1) as f32,
                1.,
                1.,
            )),
            ExteriorDetailFacing(yaw(slot.facing) * Vec3::NEG_Z),
            ChildOf(parent),
        ));
    }
}

pub(super) struct RoomView<'a> {
    pub(super) root: Entity,
    pub(super) section: inhabited::Section,
    pub(super) items: &'a mut Vec<(Point, Entity)>,
    pub(super) office: &'a court::Models,
    pub(super) floor: &'a FloorPlan,
}

fn yaw(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn corner_facing(a: Point, bend: Point, b: Point) -> u8 {
    let offsets = [(a.x - bend.x, a.y - bend.y), (b.x - bend.x, b.y - bend.y)];
    // Model's two open ends are at -X and +Z. Match both neighbours independent of
    // the counter's accessible interaction face (some runs turn the other way).
    (0..4)
        .find(|&n| offsets.contains(&SIDES[(3 + n) % 4]) && offsets.contains(&SIDES[(2 + n) % 4]))
        .expect("clinical cabinets form two perpendicular legs") as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_connects_each_turn_in_both_traversal_directions() {
        let p = Point::new(15, -40);
        for n in 0..4 {
            let pt = |d: (i32, i32)| Point::new(p.x + d.0, p.y + d.1);
            let a = pt(SIDES[(n + 3) % 4]);
            let b = pt(SIDES[(n + 2) % 4]);
            assert_eq!(corner_facing(a, p, b), n as u8);
            assert_eq!(corner_facing(b, p, a), n as u8);
        }
    }
}
