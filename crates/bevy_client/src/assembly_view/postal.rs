use super::{
    BuildingGeometry, ChunkGeometry, FLOOR, ImportedFixture, Lod, PAVEMENT_HEIGHT, SIDES, Surface,
    color, ground, surfaces::SurfaceBatches, unit, visual_sample, work_block::office::Light,
};
use crate::{Expedition, ExplorerView, explorer_figure::Joint, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    Sandbox, WorldSource,
    postal::{PostalAction, PostalParcelStage},
};
use std::f32::consts::FRAC_PI_2;
use worldgen::{
    ChunkCoord, Point, RoomKind, Terrain,
    design::DesignSchool,
    regional::{
        POSTAL_DRESSING_REGION_GENERATOR_VERSION, PostalBranch, PostalCollection,
        PostalCollectionSize, PostalFixture, PostalFixtureKind,
    },
    storeys::{FloorCellKind, FloorPlan},
};

#[path = "postal/dressing.rs"]
mod dressing;

const PARCEL: &str = "kits/models/postal185-parcel.glb";
const COLLECTION_DECKS: [f32; 3] = [0.29, 0.62, 0.95];

pub(super) fn branch(world: &Sandbox, id: Point) -> Option<&PostalBranch> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.postal_branch(id)
}

pub(super) fn collection_yards(
    world: &Sandbox,
) -> impl Iterator<Item = (Point, &PostalCollection)> {
    let region = match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    };
    region
        .into_iter()
        .flat_map(|r| r.postal_branches())
        .filter_map(|b| b.collection.as_ref().map(|yard| (b.id, yard)))
}

pub(crate) fn collection_inward(world: &Sandbox) -> Option<Vec3> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if world.player_level() != 0 {
        return None;
    }
    let player = world.player();
    region.postal_branches().find_map(|branch| {
        let yard = branch.collection.as_ref()?;
        let path = branch.staff_approach.as_ref()?;
        let [.., outside, door] = path.as_slice() else {
            return None;
        };
        (path.contains(&player) || yard.apron.contains(&player))
            .then(|| ground(*door) - ground(*outside))
    })
}

fn cart_pose(yard: &PostalCollection, origin: Point) -> Transform {
    Transform::from_translation(ground(yard.cart) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT)
        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(yard.facing)))
}

pub(super) fn collection_paving(
    geom: &mut ChunkGeometry,
    world: &Sandbox,
    yard: &PostalCollection,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let tint = color(
        [0.65, 0.63, 0.57],
        0.98 + 0.04 * unit(visual_sample(world.seed(), point)),
    );
    let batch = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::ShopConcrete)
    } else {
        &mut geom.ground
    };
    batch.horizontal(at, Vec2::ONE, tint);
    for (side, (x, z)) in SIDES.into_iter().enumerate() {
        let beside = Point::new(point.x + x, point.y + z);
        if matches!(
            world.tile(beside).terrain,
            Terrain::Grass | Terrain::Field | Terrain::Forest
        ) {
            super::pavement_fascia(
                batch,
                at,
                Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                tint,
            );
        }
    }
    if point != yard.cart || lod == Lod::Far {
        return;
    }
    let pose = cart_pose(yard, origin);
    let (path, half_width) = match yard.size {
        PostalCollectionSize::Compact => ("kits/models/postal191-collection-compact.glb", 0.380),
        PostalCollectionSize::Standard => ("kits/models/postal191-collection-standard.glb", 0.425),
    };
    let paint = color([0.79, 0.63, 0.26], 1.);
    for x in [-0.48, 0.48] {
        geom.decor.surface_oriented_box(
            pose.transform_point(Vec3::new(x, 0.002, -0.034)),
            Vec3::new(0.018, 0.004, 0.82),
            pose.rotation,
            paint,
            Surface::Concrete,
        );
    }
    for x in [-half_width, half_width] {
        geom.decor.surface_oriented_box(
            pose.transform_point(Vec3::new(x, 0.023, 0.458)),
            Vec3::new(0.092, 0.046, 0.051),
            pose.rotation,
            color([0.20, 0.21, 0.18], 1.),
            Surface::Concrete,
        );
    }
    geom.outdoor_imports.push(ImportedFixture { path, pose });
}

pub(crate) fn active_branch(world: &Sandbox) -> Option<&PostalBranch> {
    let plan = world.active_building_plan()?;
    branch(world, plan.id).filter(|_| world.player_level() == 0)
}

pub(super) fn dressing_school(world: &Sandbox, id: Point) -> Option<DesignSchool> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    (region.version() >= POSTAL_DRESSING_REGION_GENERATOR_VERSION)
        .then(|| region.design_school_at(id))
}

fn pose(fixture: &PostalFixture, origin: Vec3) -> Transform {
    Transform::from_translation(ground(fixture.at) - origin + Vec3::Y * FLOOR).with_rotation(
        Quat::from_rotation_y(-FRAC_PI_2 * f32::from(fixture.facing)),
    )
}

fn placement(fixture: &PostalFixture, origin: Vec3) -> ImportedFixture {
    let path = match fixture.kind {
        PostalFixtureKind::Intake => "kits/models/postal185-intake.glb",
        PostalFixtureKind::Lockers => "kits/models/postal185-lockers.glb",
        PostalFixtureKind::Sort => "kits/models/postal185-sorting.glb",
        PostalFixtureKind::Dispatch => "kits/models/postal185-dispatch.glb",
    };
    ImportedFixture {
        path,
        pose: pose(fixture, origin),
    }
}

fn floor(surfaces: &mut SurfaceBatches, base: Vec3, room: RoomKind) {
    let (finish, tint) = match room {
        RoomKind::Reception | RoomKind::Circulation => (Surface::Terrazzo, [0.85, 0.82, 0.72]),
        RoomKind::Bath => (Surface::KitchenQuarry, [0.73, 0.78, 0.77]),
        RoomKind::Staff | RoomKind::Service | RoomKind::Workshop | RoomKind::Storage => {
            (Surface::ShopConcrete, [0.63, 0.67, 0.68])
        }
        _ => (Surface::BankAggregate, [0.74, 0.78, 0.77]),
    };
    surfaces.with(finish).horizontal(
        base + Vec3::Y * (FLOOR + 0.008),
        Vec2::ONE,
        color(tint, 1.0),
    );
}

pub(super) fn interior(
    output: &mut BuildingGeometry,
    branch: &PostalBranch,
    plan: &FloorPlan,
    chunk: ChunkCoord,
    origin: Vec3,
    school: Option<DesignSchool>,
) {
    for cell in plan.cells.iter().filter(|cell| cell.point.chunk() == chunk) {
        if let FloorCellKind::Room(room) = cell.kind {
            floor(&mut output.room_faces, ground(cell.point) - origin, room);
        }
    }
    for fixture in &branch.fixtures {
        if fixture.at.chunk() == chunk {
            output.interior_imports.push(placement(fixture, origin));
        }
        if fixture.approach.chunk() == chunk
            && matches!(
                fixture.kind,
                PostalFixtureKind::Intake | PostalFixtureKind::Sort
            )
        {
            output.interior_lights.push(Light {
                position: ground(fixture.approach) - origin + Vec3::Y * (FLOOR + 2.50),
                lumens: 48_000.0,
                range: 5.4,
            });
        }
    }
    if let Some(school) = school {
        dressing::assemble(output, branch, plan, chunk, origin, school);
    }
}

pub(super) fn plaque(
    branch: &PostalBranch,
    floor: Option<&FloorPlan>,
    chunk: ChunkCoord,
    origin: Vec3,
    version: u32,
    school: Option<DesignSchool>,
) -> Option<ImportedFixture> {
    let [.., approach, door] = branch.street_to_entrance.as_slice() else {
        return None;
    };
    let outward = ground(*approach) - ground(*door);
    let rotation = Quat::from_rotation_y((-outward.x).atan2(-outward.z));
    let mut anchor = *door;
    let mut height = 2.20;
    if version >= POSTAL_DRESSING_REGION_GENERATOR_VERSION
        && let Some(floor) = floor
    {
        let tangent = (door.y - approach.y, approach.x - door.x);
        let along = |cells: i32| Point::new(door.x + tangent.0 * cells, door.y + tangent.1 * cells);
        if let Some(wall) = [2, -2, 3, -3]
            .into_iter()
            .find(|&cells| {
                !school
                    .is_some_and(|style| super::design::street_bay_has_vertical_trim(style, cells))
                    && (cells - 1..=cells + 1)
                        .all(|column| floor.cell(along(column)) == Some(FloorCellKind::Wall))
            })
            .map(along)
        {
            // The sign band lies above the sash and below the horizontal cornice.
            anchor = wall;
            height = 2.82;
        }
    }
    if anchor.chunk() != chunk {
        return None;
    }
    let midpoint = ground(anchor) - origin + outward * 0.515 + Vec3::Y * (FLOOR + height);
    Some(ImportedFixture {
        path: "kits/models/postal185-plaque.glb",
        pose: Transform::from_translation(midpoint).with_rotation(rotation),
    })
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<PostalAction> {
    let world = &mut expedition.world;
    let action = if let Some((branch, collection)) = world.nearby_postal_collection() {
        world.operate_postal_collection(branch, collection.cart)
    } else {
        let (branch, fixture) = world.nearby_postal_fixture()?;
        world.operate_postal(branch, fixture.at)
    };
    let (message, audio) = match action {
        PostalAction::IntakeCollected => (
            "Parcel collected. Take it to the sorting bench.",
            Some(Cue::ShelfToBag),
        ),
        PostalAction::SortDeposited => ("Parcel is on the sorting bench.", Some(Cue::BankPaper)),
        PostalAction::SortPending { ready_in_ticks } => {
            expedition.status = format!("Sorting parcel. {ready_in_ticks} ticks remaining.");
            return Some(action);
        }
        PostalAction::SortCollected => (
            "Sorted parcel collected. Take it to dispatch.",
            Some(Cue::ShelfToBag),
        ),
        PostalAction::Dispatched => ("Parcel placed on the dispatch rack.", Some(Cue::BankPaper)),
        PostalAction::DispatchCollected => (
            "Parcel collected from dispatch. Take it to the staff collection cart.",
            Some(Cue::ShelfToBag),
        ),
        PostalAction::DispatchReturned => (
            "Parcel returned to the dispatch rack.",
            Some(Cue::BankPaper),
        ),
        PostalAction::CollectionLoaded => (
            "Parcel loaded on the collection cart.",
            Some(Cue::BankPaper),
        ),
        PostalAction::NeedsDispatch => (
            "Collect an outbound parcel from the dispatch rack first.",
            None,
        ),
        PostalAction::Lockers => ("Parcel lockers. Intake is at the service counter.", None),
        PostalAction::NotAtFixture => ("Stand at the front of the postal fixture.", None),
        PostalAction::WrongBranch => ("Return the parcel to the branch that issued it.", None),
        PostalAction::CarryFull => ("Finish handling the parcel you're carrying.", None),
        PostalAction::IntakeEmpty => ("The intake counter is empty.", None),
        PostalAction::SortOccupied => ("A parcel is already on the sorting bench.", None),
        PostalAction::NoParcel => ("Collect a parcel at the service counter.", None),
        PostalAction::NeedsSort => ("Sort the parcel before dispatch.", None),
        PostalAction::AlreadySorted => ("This parcel is sorted. Take it to dispatch.", None),
    };
    expedition.status = message.into();
    if let Some(cue) = audio {
        sound(expedition, cue);
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if let Some((branch, _)) = world.nearby_postal_collection() {
        let status = world.postal_status(branch)?;
        return Some(
            if status
                .carried
                .is_some_and(|p| p.stage == PostalParcelStage::Outgoing)
            {
                format!(
                    "E  Load outbound parcel / {} on cart / Q Turn view",
                    status.loaded
                )
            } else {
                format!(
                    "Collection cart / {} outbound parcels / Q Turn view",
                    status.loaded
                )
            },
        );
    }
    let (id, fixture) = world.nearby_postal_fixture()?;
    let status = world.postal_status(id)?;
    Some(match fixture.kind {
        PostalFixtureKind::Intake if status.intake == 0 => "Intake counter / empty".into(),
        PostalFixtureKind::Intake => format!("E  Collect parcel / {} at intake", status.intake),
        PostalFixtureKind::Lockers => "E  Inspect parcel lockers".into(),
        PostalFixtureKind::Sort => match status.at_sort {
            Some(slot) if slot.ready_in_ticks > 0 => format!(
                "Sorting parcel {} / {} ticks",
                slot.serial, slot.ready_in_ticks
            ),
            Some(_) => "E  Collect the sorted parcel".into(),
            None => "E  Place a parcel on the sorting bench".into(),
        },
        PostalFixtureKind::Dispatch
            if status
                .carried
                .is_some_and(|parcel| parcel.stage == PostalParcelStage::Sorted) =>
        {
            format!(
                "E  Dispatch parcel / {} on rack",
                status.waiting_for_collection()
            )
        }
        PostalFixtureKind::Dispatch
            if status
                .carried
                .is_some_and(|p| p.stage == PostalParcelStage::Outgoing) =>
        {
            "E  Return outbound parcel to rack".into()
        }
        PostalFixtureKind::Dispatch
            if branch(world, id).is_some_and(|b| b.collection.is_some())
                && status.waiting_for_collection() > 0 =>
        {
            format!(
                "E  Take oldest parcel to collection / {} on rack",
                status.waiting_for_collection()
            )
        }
        PostalFixtureKind::Dispatch => {
            format!(
                "Dispatch rack / {} sorted parcels",
                status.waiting_for_collection()
            )
        }
    })
}

#[derive(Component)]
pub(crate) struct PostalCargo;

#[derive(Default)]
pub(crate) struct VisibleCargo {
    fixture_stock: Option<(Point, bool, bool, u8)>,
    cart_stock: Vec<(Point, u8)>,
    origin: Option<Point>,
    carry: bool,
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    explorer: Query<Entity, With<ExplorerView>>,
    body: Query<(&Joint, &Transform), Without<PostalCargo>>,
    mut parcels: Query<(Entity, &mut Transform, Option<&ChildOf>), With<PostalCargo>>,
    mut visible: Local<VisibleCargo>,
) {
    let world = &expedition.world;
    let active = active_branch(world);
    let fixture_stock = active.and_then(|branch| {
        let state = world.postal_status(branch.id)?;
        Some((
            branch.id,
            state.intake > 0,
            state.at_sort.is_some(),
            state.waiting_for_collection(),
        ))
    });
    let visible_carts: Vec<_> = collection_yards(world)
        .filter(|(_, yard)| {
            expedition
                .views
                .get(&yard.cart.chunk())
                .is_some_and(|view| view.lod != Lod::Far)
        })
        .filter_map(|(id, yard)| {
            let loaded = world.postal_status(id)?.loaded;
            (loaded > 0).then_some((yard, loaded))
        })
        .collect();
    let cart_stock: Vec<_> = visible_carts
        .iter()
        .map(|(yard, loaded)| (yard.cart, *loaded))
        .collect();
    let origin =
        (fixture_stock.is_some() || !cart_stock.is_empty()).then_some(expedition.render_origin);
    let rebuild_stock = visible.fixture_stock != fixture_stock
        || visible.cart_stock != cart_stock
        || visible.origin != origin;
    let carrier = explorer
        .single()
        .ok()
        .filter(|_| world.carried_postal_parcel().is_some());
    let carrying = carrier.is_some();
    let carried_pose = carrying.then(|| {
        let facing = body
            .iter()
            .find_map(|(joint, t)| match joint {
                Joint::Body => Some(t.rotation * Vec3::Z),
                _ => None,
            })
            .unwrap_or(Vec3::Z);
        Transform::from_translation(Vec3::Y * 0.87 + facing * 0.35)
            .with_rotation(Quat::from_rotation_y(facing.x.atan2(facing.z)))
    });
    for (entity, mut transform, parent) in &mut parcels {
        if parent.is_some() {
            if let Some(pose) = carried_pose {
                *transform = pose;
            } else {
                commands.entity(entity).despawn();
            }
        } else if rebuild_stock {
            commands.entity(entity).despawn();
        }
    }
    let model = || WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(PARCEL)));
    if !visible.carry
        && let (Some(parent), Some(pose)) = (carrier, carried_pose)
    {
        commands.spawn((
            PostalCargo,
            model(),
            pose,
            Visibility::Inherited,
            ChildOf(parent),
        ));
    }
    if rebuild_stock
        && let (Some(branch), Some((_, intake, sorting, dispatch))) = (active, fixture_stock)
    {
        let mut place = |kind, offset| {
            if let Some(fixture) = branch.fixture(kind) {
                let base = pose(fixture, ground(expedition.render_origin));
                let position = base.transform_point(offset);
                let at = Transform::from_translation(position).with_rotation(base.rotation);
                commands.spawn((PostalCargo, model(), at, Visibility::Inherited));
            }
        };
        if intake {
            place(PostalFixtureKind::Intake, Vec3::new(0.225, 0.940, -0.200));
        }
        if sorting {
            place(PostalFixtureKind::Sort, Vec3::new(0.0, 0.940, -0.238));
        }
        for height in [1.640, 1.175, 0.710]
            .into_iter()
            .take(usize::from(dispatch))
        {
            place(PostalFixtureKind::Dispatch, Vec3::Y * height);
        }
    }
    if rebuild_stock {
        for (yard, loaded) in visible_carts {
            let base = cart_pose(yard, expedition.render_origin);
            for height in COLLECTION_DECKS.into_iter().take(usize::from(loaded)) {
                let position = base.transform_point(Vec3::new(0., height, -0.04));
                let at = Transform::from_translation(position).with_rotation(base.rotation);
                commands.spawn((PostalCargo, model(), at, Visibility::Inherited));
            }
        }
    }
    *visible = VisibleCargo {
        fixture_stock,
        cart_stock,
        origin,
        carry: carrying,
    };
}
