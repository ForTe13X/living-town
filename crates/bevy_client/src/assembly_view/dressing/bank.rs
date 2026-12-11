//! Physical grade bank fittings. Stock and held objects remain owned by the sandbox.
use super::*;
use inhabited::stock::FittedTop;
use worldgen::PropSlot;
use worldgen::regional::{BankBranch, BankHall};

const PUBLIC_LEDGE: f32 = 0.991;
const CLERK_TOP: f32 = 0.947;
const OFFICE_TOP: f32 = 0.7905;
type Scene = Handle<WorldAsset>;

pub(in crate::assembly_view) fn branch<'a>(
    world: &'a Sandbox,
    plan: &BuildingPlan,
) -> Option<&'a BankBranch> {
    if plan.civic_venue() == Some(worldgen::regional::CivicVenue::Bank)
        && let WorldSource::Region(r) = world.worldgen()
    {
        r.bank_branch(plan.id)
    } else {
        None
    }
}

pub(in crate::assembly_view) fn view_room(floor: &FloorPlan, eye: Point) -> Option<RoomKind> {
    let room = |p| match floor.cell(p) {
        Some(FloorCellKind::Room(k)) => Some(k),
        _ => None,
    };
    if floor.cell(eye) == Some(FloorCellKind::Door) {
        SIDES
            .into_iter()
            .find_map(|(dx, dz)| room(Point::new(eye.x + dx, eye.y + dz)))
    } else {
        room(eye)
    }
}
pub(in crate::assembly_view) fn public_room(room: Option<RoomKind>) -> bool {
    matches!(room, Some(RoomKind::Service | RoomKind::Circulation))
}

fn counters(branch: &BankBranch) -> impl Iterator<Item = PropSlot> + '_ {
    branch
        .counter_run
        .iter()
        .chain(&branch.public_counter)
        .copied()
}

pub(super) fn replaces(branch: &BankBranch, slot: &PropSlot) -> bool {
    counters(branch).any(|s| s == *slot)
        || branch.waiting.contains(slot)
        || branch.plants.contains(slot)
        || branch.terminal_files.contains(slot)
        || branch.waste_bins.contains(slot)
        || branch.office.as_ref().is_some_and(|o| {
            o.desk.contains(slot)
                || o.secondary_desk.contains(slot)
                || o.visitor_table.contains(slot)
                || [o.chair, o.secondary_chair, o.visitor_chair].contains(slot)
                || o.files == Some(*slot)
                || o.partitions.contains(slot)
                || o.records.contains(slot)
        })
}

pub(super) fn stock(branch: &BankBranch, surfaces: &mut Vec<(Point, FittedTop)>) {
    for s in counters(branch) {
        // Clerk's CRT/keyboard and cashier's paperwork stay behind this public transfer ledge.
        surfaces.push((
            s.point,
            FittedTop::Bank((Vec3::new(0., PUBLIC_LEDGE, -0.331), Vec2::new(0.84, 0.163))),
        ));
    }
    let file_top = FittedTop::Furniture((Vec3::new(0., 1.468, 0.), Vec2::new(0.53, 0.47)));
    surfaces.extend(
        branch
            .terminal_files
            .iter()
            .map(|slot| (slot.point, file_top)),
    );
    if let Some(o) = &branch.office {
        for s in o.desk.into_iter().chain(o.secondary_desk) {
            surfaces.push((
                s.point,
                FittedTop::Furniture((Vec3::new(0., OFFICE_TOP, -0.220), Vec2::new(0.73, 0.195))),
            ));
        }
        for s in o.visitor_table {
            surfaces.push((
                s.point,
                FittedTop::Furniture((Vec3::new(0., 0.7795, 0.), Vec2::new(0.79, 0.51))),
            ));
        }
        surfaces.extend(o.records.iter().map(|s| (s.point, FittedTop::Records)));
        if let Some(s) = o.files {
            surfaces.push((s.point, file_top));
        }
    }
}

pub(super) struct Models {
    teller: Scene,
    plaques: [Scene; 2],
    desk: [Scene; 2],
    file: Scene,
    pen: Scene,
    bin: Scene,
    desk_chair: Scene,
    visitor: Scene,
    tree: Scene,
    plant: Scene,
    queue: [Scene; 2],
    divider: [Scene; 2],
    meeting_table: Scene,
    records: Scene,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let glb = |name: &str| {
            server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
        };
        Self {
            teller: glb("bank-teller-case"),
            plaques: [glb("bank149-forms-plaque"), glb("bank149-teller-plaque")],
            desk: [glb("bank-office-pedestal"), glb("bank-office-writing")],
            file: glb("bank-records-cabinet"),
            pen: glb("bank-captive-pen"),
            bin: glb("gallery-litter-bin"),
            desk_chair: glb("nursing-task-chair"),
            visitor: glb("walnut-dining-chair"),
            tree: glb("bank-trained-juniper"),
            plant: glb("gallery-ficus"),
            queue: [glb("bank-queue-rail"), glb("bank-queue-post")],
            divider: [glb("bank-divider-panel"), glb("bank-divider-post")],
            meeting_table: glb("bank-visitor-table"),
            records: glb("bank-records-shelf"),
        }
    }

    pub(super) fn place(&self, cmd: &mut Commands, branch: &BankBranch, view: &mut View<'_>) {
        let mut socket = |cmd: &mut Commands, point, facing| {
            let at = view.section.base(
                StoreyPosition {
                    point,
                    level: branch.level,
                },
                BuildingKind::Civic,
            );
            let root = cmd
                .spawn((
                    Transform::from_translation(at).with_rotation(yaw(facing)),
                    Visibility::Hidden,
                    ChildOf(view.root),
                ))
                .id();
            view.items.push((point, root));
            root
        };
        for s in counters(branch) {
            let parent = socket(cmd, s.point, s.facing);
            model(cmd, parent, &self.teller, Vec3::ZERO);
            if let Some(hall) = view.hall {
                for (slot, plaque) in [
                    (hall.forms, &self.plaques[0]),
                    (branch.teller, &self.plaques[1]),
                ] {
                    if s == slot {
                        model(cmd, parent, plaque, Vec3::ZERO);
                    }
                }
            }
            if branch.terminal == Some(s) {
                // A 16-inch bank terminal with enough desk depth for the separate keyboard.
                let workstation = cmd
                    .spawn((
                        Transform::from_xyz(0.055, CLERK_TOP, 0.09).with_scale(Vec3::splat(1.25)),
                        Visibility::Inherited,
                        ChildOf(parent),
                    ))
                    .id();
                view.office
                    .terminal(cmd, workstation, s.facing, Vec3::ZERO, Quat::IDENTITY);
            }
            if s == branch.teller {
                model(cmd, parent, &self.pen, Vec3::new(-0.360, CLERK_TOP, -0.149));
            }
        }
        queue_edges(cmd, &branch.queue_rails, &self.queue, &mut socket);
        for (slots, model_handle) in [
            (&branch.terminal_files, &self.file),
            (&branch.waste_bins, &self.bin),
        ] {
            for slot in slots {
                let parent = socket(cmd, slot.point, slot.facing);
                model(cmd, parent, model_handle, Vec3::ZERO);
            }
        }
        for s in &branch.waiting {
            let parent = socket(cmd, s.point, s.facing);
            model(cmd, parent, &self.visitor, Vec3::ZERO);
        }
        for s in &branch.plants {
            let parent = socket(cmd, s.point, s.facing);
            model(cmd, parent, &self.plant, Vec3::ZERO);
        }
        if let Some(o) = &branch.office {
            for (s, desk) in o.desk.into_iter().zip(&self.desk) {
                let parent = socket(cmd, s.point, (s.facing + 2) % 4);
                model(cmd, parent, desk, Vec3::ZERO);
                if s == o.desk[0] {
                    model(
                        cmd,
                        parent,
                        view.office.specimen(&self.tree, view.seed, branch.building),
                        Vec3::new(0.02, OFFICE_TOP, 0.10),
                    );
                }
            }
            for (s, desk) in o.secondary_desk.into_iter().zip(&self.desk) {
                let parent = socket(cmd, s.point, (s.facing + 2) % 4);
                model(cmd, parent, desk, Vec3::ZERO);
            }
            for s in o.visitor_table {
                let parent = socket(cmd, s.point, s.facing);
                model(cmd, parent, &self.meeting_table, Vec3::ZERO);
            }
            for (s, seat) in [
                (o.chair, &self.desk_chair),
                (o.secondary_chair, &self.desk_chair),
                (o.visitor_chair, &self.visitor),
            ] {
                let parent = socket(cmd, s.point, s.facing);
                model(cmd, parent, seat, Vec3::ZERO);
            }
            for s in &o.records {
                let parent = socket(cmd, s.point, s.facing);
                model(cmd, parent, &self.records, Vec3::ZERO);
            }
            rail_run(cmd, &o.partitions, &self.divider, &mut socket);
            if let Some(s) = o.files {
                let parent = socket(cmd, s.point, s.facing);
                model(cmd, parent, &self.file, Vec3::ZERO);
            }
        }
        for (i, art) in branch.wall_art.iter().enumerate() {
            let (dx, dz) = SIDES[usize::from(art.facing)];
            let inside = Point::new(art.wall.x + dx, art.wall.y + dz);
            let parent = socket(cmd, inside, art.facing);
            view.pictures.push(parent);
            let exterior = view
                .floor
                .cell(Point::new(art.wall.x - dx, art.wall.y - dz))
                .is_none();
            // Perimeter panel lies 0.30 m outside its centre; a partition base meets at the near tile edge.
            let offset = if exterior { 0.785 } else { 0.04 };
            let frame = cmd
                .spawn((
                    Transform::from_xyz(0., 0., offset),
                    ExteriorDetailFacing(yaw(art.facing) * Vec3::NEG_Z),
                    ChildOf(parent),
                ))
                .id();
            let edition = if view.office.numerals.is_some() {
                painting::collection_edition(view.seed, branch.building, art.facing, i)
            } else {
                [7, 3, 1][i % 3]
            };
            painting::guest(cmd, view.meshes, view.assets, frame, edition, true);
        }
    }
}

/// A pair of edge spans ends at the near corner of the third (cap) socket.
/// Counter, planter and walkable floor remain independent of these narrow rails.
fn queue_edges(
    cmd: &mut Commands,
    pieces: &[PropSlot],
    models: &[Scene; 2],
    socket: &mut impl FnMut(&mut Commands, Point, u8) -> Entity,
) {
    let mut runs = pieces.chunks_exact(3);
    for run in runs.by_ref() {
        let delta = run[1].point;
        let along = Vec3::new(
            (delta.x - run[0].point.x) as f32,
            0.,
            (delta.y - run[0].point.y) as f32,
        );
        for (i, slot) in run.iter().enumerate() {
            let parent = socket(cmd, slot.point, slot.facing);
            let edge = Vec3::NEG_Z * 0.5;
            let start = edge - yaw(slot.facing).inverse() * along * 0.5;
            model(cmd, parent, &models[1], start);
            if i < 2 {
                model(cmd, parent, &models[0], edge);
            }
        }
    }
    for cap in runs.remainder() {
        let parent = socket(cmd, cap.point, cap.facing);
        model(cmd, parent, &models[1], Vec3::NEG_Z * 0.5);
    }
}

fn rail_run(
    cmd: &mut Commands,
    pieces: &[PropSlot],
    models: &[Scene; 2],
    socket: &mut impl FnMut(&mut Commands, Point, u8) -> Entity,
) {
    for s in pieces {
        let (dx, dz) = SIDES[usize::from(s.facing)];
        let adjacent = |n: i32| {
            let p = Point::new(s.point.x - dz * n, s.point.y + dx * n);
            pieces.iter().any(|q| q.point == p && q.facing == s.facing)
        };
        let parent = socket(cmd, s.point, s.facing);
        let (left, right) = (adjacent(-1), adjacent(1));
        if !left && !right {
            model(cmd, parent, &models[1], Vec3::ZERO);
            continue;
        }
        model(cmd, parent, &models[0], Vec3::ZERO);
        // One upright at a shared joint. End feet remain inside their occupied square.
        model(
            cmd,
            parent,
            &models[1],
            Vec3::X * if left { -0.5 } else { -0.44 },
        );
        if !right {
            model(cmd, parent, &models[1], Vec3::X * 0.44);
        }
    }
}

fn yaw(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}
fn model(cmd: &mut Commands, parent: Entity, scene: &Scene, position: Vec3) {
    cmd.spawn((
        WorldAssetRoot(scene.clone()),
        Transform::from_translation(position),
        ChildOf(parent),
    ));
}

pub(super) struct View<'a> {
    pub(super) seed: u64,
    pub(super) root: Entity,
    pub(super) section: inhabited::Section,
    pub(super) floor: &'a FloorPlan,
    pub(super) hall: Option<&'a BankHall>,
    pub(super) office: &'a court::Models,
    pub(super) items: &'a mut Vec<(Point, Entity)>,
    pub(super) pictures: &'a mut Vec<Entity>,
    pub(super) assets: &'a ViewAssets,
    pub(super) meshes: &'a mut Assets<Mesh>,
}
