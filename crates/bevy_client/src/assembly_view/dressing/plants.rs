use super::*;
use worldgen::furnishing::houseplants::{Houseplant, PlantMount, PlantSpecies};
use worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION;

pub(crate) fn plant_scene(server: &AssetServer, species: PlantSpecies) -> Handle<WorldAsset> {
    use PlantSpecies::*;
    let model = match species {
        SnakePlant => "snake",
        ChineseEvergreen => "evergreen",
        DragonTree => "dragon",
        CastIronPlant => "cast-iron",
        Ficus => "ficus",
        Bonsai => "bonsai",
        VioletFlowers => "violets",
        VenusFlytrap => "flytrap",
        Roses => "roses",
        OrangePlant => "orange",
        Cactus => "cactus",
    };
    server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/houseplant-{model}.glb")))
}

pub(super) fn domestic(version: u32, plan: &BuildingPlan, level: i8) -> bool {
    version >= HOUSEPLANT_REGION_GENERATOR_VERSION
        && level >= 0
        && (matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment)
            || plan.kind == BuildingKind::Shop && level > 0 && !plan.dwellings.is_empty())
}

pub(crate) fn plant_offset(
    world: &Sandbox,
    assets: &ViewAssets,
    level: i8,
    plant: &Houseplant,
) -> Vec3 {
    let binding = world
        .active_building_plan()
        .and_then(|plan| Binding::new(assets, world, plan))
        .map(|mut fit| {
            fit.level = level;
            fit
        });
    let PlantMount::Surface(slot) = plant.mount else {
        // The domestic flatweave is mounted 12 mm above the base and its tufted face is 10 mm high.
        let y = if binding.is_some_and(|fit| fit.rug_at(plant.anchor)) {
            0.022
        } else {
            0.012
        };
        return Vec3::Y * y;
    };
    let cabinet = binding.is_some_and(|fit| {
        fit.fit()
            .lounges
            .iter()
            .any(|g| g.side_table == Some(slot.point))
    });
    let height = if cabinet {
        lounge::CABINET_TOP
    } else {
        top(&assets.kit, RoomKind::Living, slot.role, None)
    };
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)) * Vec3::new(0., height, 0.065)
}

/// Unmarked dressers that can receive a moved specimen keep their finite goods on the front edge.
/// Upholstered-group cabinetry, televisions and other individually calibrated trays take precedence.
pub(in crate::assembly_view) fn stock_tray(
    world: &Sandbox,
    room: RoomKind,
    role: PropRole,
    kit: &Kit,
) -> Option<(Vec3, Vec2)> {
    if room != RoomKind::Living
        || !matches!(role, PropRole::Table | PropRole::Counter)
        || !domestic(
            world.generation_version(),
            world.active_building_plan()?,
            world.player_level(),
        )
    {
        return None;
    }
    let [w, h, d] = kit
        .style(inhabited::stock::room_fixture_role(room, role, kit))
        .size;
    Some((
        Vec3::new(0., h + 0.028, -d * 0.34),
        Vec2::new(w * 0.73, d * 0.20),
    ))
}

pub(super) fn spawn(
    cmd: &mut Commands,
    server: &AssetServer,
    parent: Entity,
    base: Vec3,
    offset: Vec3,
    plant: &Houseplant,
) -> Entity {
    let twist = [0., 0.19, -0.26, 0.35][usize::from(plant.variant % 4)];
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(plant.facing) + twist);
    cmd.spawn((
        WorldAssetRoot(super::plant_scene(server, plant.species)),
        Transform::from_translation(base + offset).with_rotation(turn),
        Visibility::Hidden,
        ChildOf(parent),
    ))
    .id()
}
