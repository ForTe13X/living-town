//! Original service cabinetry and public workspace objects mounted on fitted furniture.
use super::*;
use worldgen::furnishing::lodging::GuestAdornment;

pub(super) const COUNTER_TOP: f32 = 0.895;
type Scene = Handle<WorldAsset>;

pub(super) struct Models {
    cabinet: [[Scene; 2]; 2],
    carafe: Scene,
    terminal: Scene,
    screen: Scene,
    forms: Scene,
    bookcase: Scene,
    tree: Scene,
    ceramics: Scene,
    pub(super) numerals: Option<[Scene; 10]>,
}

fn mount(cmd: &mut Commands, parent: Entity, handle: &Scene, offset: Vec3, turn: Quat) -> Entity {
    cmd.spawn((
        WorldAssetRoot(handle.clone()),
        Transform::from_translation(offset).with_rotation(turn),
        ChildOf(parent),
    ))
    .id()
}

/// Screen glass belongs to its physical monitor. Only numerals changed by a real
/// inventory revision are replaced, even when the player keeps the same view.
#[derive(Component, Default)]
pub(crate) struct StockRegister {
    revision: Option<u64>,
    digits: [Option<(usize, Entity)>; 4],
}

fn display_digits(units: u32) -> [usize; 4] {
    let units = units.min(9999);
    [1000, 100, 10, 1].map(|divisor| ((units / divisor) % 10) as usize)
}

pub(super) fn refresh_registers(
    cmd: &mut Commands,
    world: &Sandbox,
    numerals: &[Scene; 10],
    registers: &mut Query<(Entity, &mut StockRegister)>,
) {
    let revision = world.stock_revision();
    let mut reading = None;
    for (screen, mut register) in registers.iter_mut() {
        if register.revision == Some(revision) {
            continue;
        }
        let digits = *reading.get_or_insert_with(|| {
            let units = world
                .active_stock()
                .iter()
                .flat_map(|bin| &bin.stacks)
                .map(|stack| u32::from(stack.quantity))
                .sum();
            display_digits(units)
        });
        for (i, digit) in digits.into_iter().enumerate() {
            if register.digits[i].is_some_and(|(old, _)| old == digit) {
                continue;
            }
            if let Some((_, entity)) = register.digits[i] {
                cmd.entity(entity).despawn();
            }
            let pos = Vec3::new(0.102 - i as f32 * 0.067, 0.155, -0.1363);
            let entity = mount(cmd, screen, &numerals[digit], pos, Quat::IDENTITY);
            register.digits[i] = Some((digit, entity));
        }
        register.revision = Some(revision);
    }
}

impl Models {
    pub(super) fn load(server: &AssetServer, collection: bool) -> Self {
        let get = |name: &str| {
            server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
        };
        let edition = |old, new| get(if collection { new } else { old });
        Self {
            cabinet: ["oak", "sage"].map(|finish| {
                ["doors", "drawers"].map(|front| get(&format!("service-counter-{finish}-{front}")))
            }),
            carafe: get("service-carafe"),
            terminal: edition("clerical-station", "workroom-keyboard"),
            screen: edition("clerical-screen", "workroom-monitor"),
            forms: edition("clerical-docket", "workroom-correspondence"),
            bookcase: edition("gallery-bookcase", "workroom-reference-shelf"),
            tree: edition("gallery-miniature-tree", "workroom-desk-maple"),
            ceramics: edition("gallery-stoneware", "workroom-table-ceramics"),
            numerals: collection
                .then(|| std::array::from_fn(|n| get(&format!("workroom-digit-{n}")))),
        }
    }

    pub(super) fn specimen<'a>(
        &'a self,
        legacy_tree: &'a Scene,
        seed: u64,
        property: Point,
    ) -> &'a Scene {
        if self.numerals.is_some() && worldgen::windows::facade_sample(seed, property) & 1 == 1 {
            &self.tree
        } else {
            legacy_tree
        }
    }

    pub(super) fn cabinet(
        &self,
        cmd: &mut Commands,
        parent: Entity,
        finish: usize,
        first: bool,
        dressing: Option<GuestAdornment>,
    ) {
        mount(
            cmd,
            parent,
            &self.cabinet[finish][usize::from(first)],
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        if let Some(object) = dressing {
            let handle = match object {
                GuestAdornment::WaterSet => &self.carafe,
                GuestAdornment::MiniatureTree => &self.tree,
                GuestAdornment::Pottery => &self.ceramics,
            };
            mount(
                cmd,
                parent,
                handle,
                Vec3::new(0.03, COUNTER_TOP, 0.117),
                Quat::IDENTITY,
            );
        }
    }

    pub(super) fn terminal(
        &self,
        cmd: &mut Commands,
        parent: Entity,
        facing: u8,
        at: Vec3,
        turn: Quat,
    ) {
        mount(cmd, parent, &self.terminal, at, turn);
        // Keep the keyboard facing the operator while allowing the screen to swivel.
        let angle: f32 = match facing {
            0 => -68.,
            3 => 68.,
            1 => 15.,
            _ => -15.,
        };
        let screen = mount(
            cmd,
            parent,
            &self.screen,
            at + turn * Vec3::new(0., 0.107, 0.034),
            turn * Quat::from_rotation_y(angle.to_radians()),
        );
        if self.numerals.is_some() {
            cmd.entity(screen).insert(StockRegister::default());
        }
    }

    pub(super) fn furnishing(
        &self,
        cmd: &mut Commands,
        parent: Entity,
        mark: &RoomDressing,
        at: Vec3,
        turn: Quat,
    ) -> bool {
        let handle = match mark.kind {
            DressingKind::Computer => {
                self.terminal(cmd, parent, mark.facing, at, turn);
                return true;
            }
            DressingKind::Paperwork => &self.forms,
            DressingKind::Bonsai => &self.tree,
            DressingKind::Earthenware => &self.ceramics,
            DressingKind::Bookcase => &self.bookcase,
            DressingKind::Register | DressingKind::Painting => return false,
        };
        mount(cmd, parent, handle, at, turn);
        true
    }
}
