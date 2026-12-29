//! Domestic work, dining and music furniture follows the occupied signed room plan.
use super::*;
use worldgen::furnishing::{
    activity::{
        ActivityDetailKind as Detail, ActivityFixture, ActivityGroup, ActivityKind,
        ActivityRole as Role, KitchenCupboard, activity_groups, kitchen_cupboards,
    },
    kitchen::{
        KitchenCounter, KitchenFinishTier, KitchenLayout, KitchenModule, KitchenRun, KitchenRunKind,
    },
    service::DiningPlace,
    upper_home::UpperProgram,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum KitchenModel {
    Sink,
    Prep,
    Pantry,
    Cupboard,
    Peninsula,
}

impl KitchenModel {
    fn asset(self) -> &'static str {
        match self {
            Self::Sink => "kitchen72-service-sink",
            Self::Prep => "kitchen72-prep-drawers",
            Self::Pantry => "kitchen72-pantry-counter",
            Self::Cupboard => "kitchen72-wall-cupboard",
            Self::Peninsula => "kitchen129-peninsula",
        }
    }

    fn support(self) -> (Vec3, Vec2) {
        match self {
            Self::Sink => (Vec3::new(0.289, 0.920, -0.037), Vec2::new(0.330, 0.384)),
            Self::Prep | Self::Pantry | Self::Peninsula => {
                (Vec3::new(0., 0.920, -0.030), Vec2::new(0.880, 0.450))
            }
            Self::Cupboard => (Vec3::new(0., 1.495, 0.215), Vec2::new(0.730, 0.210)),
        }
    }
}

fn kitchen_models(
    plan: &BuildingPlan,
    level: i8,
) -> impl Iterator<Item = (&KitchenRun, &KitchenModule, KitchenModel)> {
    plan.kitchen_runs(level).iter().flat_map(|run| {
        let program = run.program.as_ref();
        let count = run.modules.len() - program.map_or(0, |p| p.extra.len());
        let sink = run
            .modules
            .iter()
            .take(count)
            .find(|slot| slot.role == PropRole::Counter)
            .map(|slot| slot.point);
        let peninsula = program.filter(|p| p.layout == KitchenLayout::Peninsula);
        // A retained loose corner receives a matching cabinet on its original stock address.
        let retained_corner = peninsula.and_then(|p| {
            let join = p.join?;
            if run.modules.iter().any(|m| m.point == join) {
                return None;
            }
            p.contacts
                .iter()
                .find(|contact| contact.module.point == join)
                .map(|contact| &contact.module)
        });
        run.modules.iter().chain(retained_corner).map(move |slot| {
            let model = if peninsula.is_some_and(|p| p.extra.contains(slot))
                || retained_corner == Some(slot)
            {
                KitchenModel::Peninsula
            } else if run.kind == KitchenRunKind::Single {
                KitchenModel::Cupboard
            } else if sink == Some(slot.point) {
                KitchenModel::Sink
            } else if slot.role == PropRole::Shelf {
                KitchenModel::Pantry
            } else {
                KitchenModel::Prep
            };
            (run, slot, model)
        })
    })
}

fn window_study(plan: &BuildingPlan, at: StoreyPosition) -> bool {
    plan.resolved_storeys.as_ref().is_some_and(|stack| {
        stack.upper_home.get(&at.level).is_some_and(|rooms| {
            rooms.iter().any(|room| {
                room.program == UpperProgram::ShopStudy
                    && room.activities.iter().any(|group| group.anchor == at.point)
            })
        })
    })
}

pub(crate) fn home_worktop_grip(
    world: &Sandbox,
    before: &sandbox_world::stock::StockContainer,
    item: sandbox_world::stock::ItemKind,
) -> Option<Vec3> {
    let plan = world.active_building_plan()?;
    let counter = if let WorldSource::Region(region) = world.worldgen() {
        region
            .floor_fixtures(plan, before.at.level)
            .counter_at(before.at.point)
            .copied()
    } else {
        None
    };
    let support = if let Some(bank) = counter {
        fittings::counter::Cabinet::new(bank).stock(before.facing)?
    } else if window_study(plan, before.at) {
        WINDOW_STUDY_STOCK
    } else {
        kitchen_models(plan, before.at.level)
            .find(|(_, slot, _)| slot.point == before.at.point)?
            .2
            .support()
    };
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let units = |bin: &sandbox_world::stock::StockContainer| {
        bin.stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    let source = if units(&after) < units(before) {
        before
    } else {
        &after
    };
    let grip = inhabited::stock::furniture_grip(support, &source.stacks, item)?;
    let offset = ground(before.at.point) - ground(world.player());
    Some(offset + Quat::from_rotation_y(-FRAC_PI_2 * f32::from(before.facing)) * grip)
}

const DESK_TOP: f32 = 0.785;
const WINDOW_STUDY_TOP: f32 = 0.748;
// Clear support in front of the lamp and beside the terminal.
const WINDOW_STUDY_STOCK: (Vec3, Vec2) = (
    Vec3::new(0.210, WINDOW_STUDY_TOP, -0.114),
    Vec2::new(0.355, 0.160),
);
const TABLE_TOP: f32 = 0.750;

fn asset(server: &AssetServer, name: &str) -> Handle<WorldAsset> {
    server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
}

fn fixture_at(group: &ActivityGroup, role: Role) -> Option<&ActivityFixture> {
    group.fixtures.iter().find(|f| f.role == role)
}

pub(super) fn replaces(plan: &BuildingPlan, level: i8, point: Point) -> bool {
    activity_groups(plan, level).any(|g| g.fixtures.iter().any(|f| f.point == point))
        || kitchen_cupboards(plan, level).any(|s| s.point == point)
        || kitchen_models(plan, level).any(|(_, module, _)| module.point == point)
}

pub(super) fn stock_trays(
    plan: &BuildingPlan,
    level: i8,
    trays: &mut Vec<(Point, inhabited::stock::FittedTop)>,
) {
    use inhabited::stock::FittedTop;
    trays.extend(kitchen_cupboards(plan, level).map(|s| (s.point, FittedTop::KitchenPantry)));
    trays.extend(
        kitchen_models(plan, level)
            .map(|(_, module, model)| (module.point, FittedTop::Furniture(model.support()))),
    );
    for fixture in activity_groups(plan, level).flat_map(|g| &g.fixtures) {
        // The worktop's rear and the front keyboard ledge are occupied. The file drawer
        // is ajar and its paper is visible just behind the upper drawer face.
        let tray = match fixture.role {
            Role::ComputerDesk
                if window_study(
                    plan,
                    StoreyPosition {
                        point: fixture.point,
                        level,
                    },
                ) =>
            {
                FittedTop::Furniture(WINDOW_STUDY_STOCK)
            }
            Role::ComputerDesk => {
                FittedTop::Furniture((Vec3::new(0.322, DESK_TOP, 0.12), Vec2::new(0.21, 0.28)))
            }
            Role::LampDesk => {
                FittedTop::Furniture((Vec3::new(0.14, DESK_TOP, -0.166), Vec2::new(0.44, 0.167)))
            }
            Role::FileCabinet => {
                FittedTop::Furniture((Vec3::new(0., 0.914, -0.323), Vec2::new(0.465, 0.112)))
            }
            Role::DiningTable => {
                FittedTop::Furniture((Vec3::new(0., TABLE_TOP, 0.), Vec2::splat(0.27)))
            }
            Role::Bookcase => FittedTop::HomeBookcase,
            _ => continue,
        };
        trays.push((fixture.point, tray));
    }
}

pub(super) struct View<'a> {
    pub root: Entity,
    pub base: &'a dyn Fn(Point) -> Vec3,
    pub items: &'a mut Vec<(Point, Entity)>,
    pub server: &'a AssetServer,
    pub playback: &'a mut activity_playback::Playback,
    pub level: i8,
}

impl View<'_> {
    pub(super) fn mount(&mut self, commands: &mut Commands, at: Point, facing: u8) -> Entity {
        let parent = commands
            .spawn((
                Transform::from_translation((self.base)(at))
                    .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))),
                Visibility::Hidden,
                ChildOf(self.root),
            ))
            .id();
        self.items.push((at, parent));
        parent
    }

    pub(super) fn model(
        &self,
        commands: &mut Commands,
        parent: Entity,
        name: &str,
        transform: Transform,
    ) -> Entity {
        commands
            .spawn((
                WorldAssetRoot(asset(self.server, name)),
                transform,
                ChildOf(parent),
            ))
            .id()
    }
}

fn rug(group: &ActivityGroup, at: Point, facing: u8) -> Option<Transform> {
    let facing = usize::from(facing);
    let (nx, ny) = SIDES[facing];
    let mut places = group.rug.iter().map(|p| {
        let (x, y) = (p.x - at.x, p.y - at.y);
        IVec2::new(-ny * x + nx * y, -nx * x - ny * y)
    });
    let first = places.next()?;
    let (lo, hi) = places.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let center = (lo + hi).as_vec2() * 0.5;
    let size = (hi - lo + IVec2::ONE).as_vec2();
    Some(
        Transform::from_xyz(center.x, 0.014, center.y).with_scale(Vec3::new(
            size.x - 0.11,
            1.,
            size.y - 0.12,
        )),
    )
}

pub(super) fn kitchen(
    commands: &mut Commands,
    view: &mut View,
    plan: &BuildingPlan,
    counters: &[KitchenCounter],
) {
    for (run, slot, model) in kitchen_models(plan, view.level) {
        if counters.iter().any(|c| c.side.at.point == slot.point) {
            continue;
        }
        let parent = view.mount(commands, slot.point, slot.facing);
        view.model(commands, parent, model.asset(), Transform::IDENTITY);
        let Some(program) = &run.program else {
            continue;
        };
        match model {
            KitchenModel::Peninsula
                if program.extra.len() == 2
                    && program.join.is_some()
                    && program.extra.first() == Some(slot) =>
            {
                view.model(
                    commands,
                    parent,
                    "kitchen129-peninsula-join",
                    Transform::IDENTITY,
                );
            }
            KitchenModel::Sink | KitchenModel::Prep | KitchenModel::Pantry => {
                let tiles = match program.tier {
                    KitchenFinishTier::Serviceable => continue,
                    KitchenFinishTier::Refined => "kitchen129-backsplash-linen",
                    KitchenFinishTier::Premium => "kitchen129-backsplash-sage",
                };
                view.model(
                    commands,
                    parent,
                    tiles,
                    Transform::from_xyz(0., 1.002, 0.341),
                );
            }
            _ => {}
        }
    }
}

pub(super) fn pantry(commands: &mut Commands, view: &mut View, cupboard: &KitchenCupboard) {
    let parent = view.mount(commands, cupboard.point, cupboard.facing);
    view.model(
        commands,
        parent,
        "home-activity-kitchen-pantry",
        Transform::IDENTITY,
    );
}

/// These fit records name real supports. Each furniture centre is obscured with its room,
/// while the pinboard and prints also inherit the cut of the wall they actually touch.
pub(super) fn spawn(
    commands: &mut Commands,
    view: &mut View,
    group: &ActivityGroup,
    dining: &[DiningPlace],
    window_study: bool,
) {
    let base = |role| fixture_at(group, role).map(|f| f.point);
    for fixture in &group.fixtures {
        let role = fixture.role;
        if role == Role::DiningChair && dining.iter().any(|d| d.side.at.point == fixture.point) {
            continue;
        }
        if role == Role::PianoRight || role == Role::DiningTable && fixture.point != group.anchor {
            continue;
        }
        let parent = view.mount(commands, fixture.point, fixture.facing);
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(fixture.facing));
        let mut transform = Transform::IDENTITY;
        let name = match role {
            Role::ComputerDesk if window_study => "highstreet80-window-study",
            Role::ComputerDesk => "home-activity-desk-computer",
            Role::LampDesk => "home-activity-desk-lamp",
            Role::FileCabinet => "home-activity-file",
            Role::DeskChair => {
                transform.translation.z = -0.20;
                "nursing-task-chair"
            }
            Role::DiningTable => {
                if let Some(other) = group
                    .fixtures
                    .iter()
                    .find(|f| f.role == Role::DiningTable && f.point != fixture.point)
                {
                    let delta =
                        turn.inverse() * ((view.base)(other.point) - (view.base)(fixture.point));
                    transform = Transform::from_translation(delta * 0.5)
                        .with_rotation(Quat::from_rotation_y((-delta.z).atan2(delta.x)));
                    "home-activity-trestle-table"
                } else {
                    "home-activity-round-table"
                }
            }
            Role::DiningChair => "home-activity-dining-chair",
            Role::PianoLeft => {
                let Some(right) = base(Role::PianoRight) else {
                    continue;
                };
                transform.translation =
                    turn.inverse() * ((view.base)(right) - (view.base)(fixture.point)) * 0.5;
                "home-activity-upright"
            }
            Role::Bookcase => "home-activity-bookcase",
            Role::PianoRight => unreachable!(),
        };
        let body = view.model(commands, parent, name, transform);
        if role == Role::Bookcase {
            let right = base(Role::PianoRight).unwrap_or(group.anchor);
            let delta = turn.inverse() * ((view.base)(fixture.point) - (view.base)(right));
            let edition = if delta.x > 0. {
                "home-activity-shelf-keepsake-0"
            } else {
                "home-activity-shelf-keepsake-1"
            };
            view.model(
                commands,
                parent,
                edition,
                Transform::from_xyz(0., 1.593, 0.),
            );
        }
        if role == Role::PianoLeft {
            let keys = std::array::from_fn(|i| {
                view.model(
                    commands,
                    body,
                    "home-activity-piano-key",
                    activity_playback::key_transform(i, false),
                )
            });
            view.playback.keyboards.push(activity_playback::Keyboard {
                keys,
                at: StoreyPosition {
                    point: group.anchor,
                    level: view.level,
                },
                note: None,
            });
        }
        if fixture.point == group.anchor
            && let Some(t) = rug(group, fixture.point, fixture.facing)
        {
            let rug = if group.kind == ActivityKind::Study {
                "home-activity-rug-madder-kilim"
            } else {
                "home-activity-rug-sage-kilim"
            };
            view.model(commands, parent, rug, t);
        }
        if role == Role::DiningTable {
            for chair in group.fixtures.iter().filter(|f| {
                f.role == Role::DiningChair && !dining.iter().any(|d| d.side.at.point == f.point)
            }) {
                let (dx, dy) = SIDES[usize::from(chair.facing)];
                let support = Point::new(chair.point.x + dx, chair.point.y + dy);
                let center = turn.inverse() * ((view.base)(support) - (view.base)(fixture.point));
                let towards = turn.inverse() * Vec3::new(-dx as f32, 0., -dy as f32);
                view.model(
                    commands,
                    parent,
                    "home-activity-place-setting",
                    Transform::from_translation(center + towards * 0.310 + Vec3::Y * TABLE_TOP)
                        .with_rotation(Quat::from_rotation_y((-towards.x).atan2(-towards.z))),
                );
            }
        }
    }
    for detail in &group.details {
        let parent = view.mount(commands, detail.point, detail.facing);
        let primary = base(Role::ComputerDesk).or(base(Role::PianoLeft)) == Some(detail.point);
        let (name, height) = match detail.kind {
            Detail::Computer => ("home-activity-computer", DESK_TOP),
            Detail::DeskLamp => ("home-activity-task-light", DESK_TOP),
            Detail::Pinboard => (
                if primary {
                    "home-activity-board-0"
                } else {
                    "home-activity-board-1"
                },
                0.,
            ),
            Detail::Picture => (
                if primary {
                    "home-activity-piano-print-0"
                } else {
                    "home-activity-piano-print-1"
                },
                0.,
            ),
        };
        let placement = detail_placement(detail.kind, height, window_study);
        let e = view.model(commands, parent, name, placement);
        if detail.kind == Detail::Computer
            && let Some(chair) = fixture_at(group, Role::DeskChair)
        {
            let display = view.model(commands, e, "home-activity-screen", Transform::IDENTITY);
            commands.entity(display).insert(Visibility::Hidden);
            view.playback.terminals.push(activity_playback::Terminal {
                at: StoreyPosition {
                    point: group.anchor,
                    level: view.level,
                },
                chair: chair.point,
                display,
                active: false,
            });
        }
        if matches!(detail.kind, Detail::Picture | Detail::Pinboard) {
            let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(detail.facing));
            commands
                .entity(e)
                .insert(ExteriorDetailFacing(turn * Vec3::NEG_Z));
        }
        if detail.kind == Detail::DeskLamp {
            commands.spawn((
                PointLight {
                    color: Color::srgb(1., 0.87, 0.68),
                    intensity: 16_000.,
                    range: 2.8,
                    radius: 0.13,
                    ..default()
                },
                Transform::from_translation(
                    placement.transform_point(Vec3::new(0.096, 0.274, 0.045)),
                ),
                ChildOf(parent),
            ));
        }
    }
}

fn detail_placement(detail: Detail, standard_height: f32, window_study: bool) -> Transform {
    match (detail, window_study) {
        (Detail::Computer, true) => {
            Transform::from_xyz(-0.194, WINDOW_STUDY_TOP, 0.015).with_scale(Vec3::splat(0.50))
        }
        (Detail::DeskLamp, true) => {
            Transform::from_xyz(0.257, WINDOW_STUDY_TOP, 0.044).with_scale(Vec3::splat(0.37))
        }
        _ => Transform::from_xyz(0.0, standard_height, 0.0),
    }
}
