//! Fitted CRTs and coffee tables share the exact fixture, occlusion and inventory coordinates.
use super::*;
use sandbox_world::television::{TelevisionChannel, TelevisionState};

const STAND_TOP: f32 = 0.548;
const CONSOLE_PLINTH: f32 = 0.185;

pub(in crate::assembly_view) fn stock_tray(
    group: &SeatingGroup,
    point: Point,
) -> Option<(Vec3, Vec2)> {
    if group
        .television
        .is_some_and(|tv| tv.low_stand && tv.point == point)
    {
        // Between the stand's cheeks, below the receiver. The lower deck is 0.145 m high.
        Some((Vec3::new(0., 0.145, -0.06), Vec2::new(0.63, 0.32)))
    } else if group.coffee_table.is_some_and(|slot| slot.point == point) {
        let height = if glass(group) { 0.409 } else { 0.417 };
        Some((Vec3::new(0., height, 0.), Vec2::new(0.62, 0.35)))
    } else {
        None
    }
}

fn glass(group: &SeatingGroup) -> bool {
    group.variant.is_multiple_of(2)
}

pub(super) struct Models {
    spindle: Handle<WorldAsset>,
    receiver: Handle<WorldAsset>,
    console: Handle<WorldAsset>,
    stand: Handle<WorldAsset>,
    coffee: [Handle<WorldAsset>; 2],
    phosphor: [Handle<WorldAsset>; 5],
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let model = |name| {
            server
                .load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/focal-{name}.glb")))
        };
        Self {
            spindle: server
                .load(GltfAssetLabel::Scene(0).from_asset("kits/models/painted-spindle-chair.glb")),
            receiver: model("receiver"),
            console: model("console"),
            stand: model("tv-stand"),
            coffee: [model("walnut-table"), model("glass-table")],
            phosphor: std::array::from_fn(|n| {
                server.load(GltfAssetLabel::Scene(n).from_asset("kits/models/focal-phosphor.glb"))
            }),
        }
    }
    pub(super) fn spare_chair(&self, cmd: &mut Commands, parent: Entity) {
        instance(cmd, parent, &self.spindle, 0.);
    }

    /// The actual guest device drives its tabletop or floor-standing cabinet and its signal.
    pub(super) fn guest_tv(
        &self,
        cmd: &mut Commands,
        parent: Entity,
        at: StoreyPosition,
        support: worldgen::furnishing::lodging::GuestTvSupport,
    ) -> Screen {
        use worldgen::furnishing::lodging::GuestTvSupport;
        let height = match support {
            GuestTvSupport::LowStand => {
                instance(cmd, parent, &self.stand, 0.);
                STAND_TOP
            }
            GuestTvSupport::Drawers => 0.741,
            GuestTvSupport::WritingTable => 0.779,
            GuestTvSupport::FloorConsole => CONSOLE_PLINTH,
        };
        if support == GuestTvSupport::FloorConsole {
            instance(cmd, parent, &self.console, 0.);
        } else {
            instance(cmd, parent, &self.receiver, height);
        }
        Screen {
            at,
            height,
            parent,
            image: None,
        }
    }
}

fn instance(cmd: &mut Commands, parent: Entity, h: &Handle<WorldAsset>, height: f32) -> Entity {
    cmd.spawn((
        WorldAssetRoot(h.clone()),
        Transform::from_xyz(0., height, 0.),
        ChildOf(parent),
    ))
    .id()
}

fn program(state: TelevisionState, tick: u64) -> usize {
    if !state.powered {
        return 0;
    }
    if !state.receiving(tick) {
        return 4;
    }
    match state.channel {
        TelevisionChannel::Weather => 1,
        TelevisionChannel::Local => 2,
        TelevisionChannel::Music => 3,
    }
}

pub(super) struct Screen {
    at: StoreyPosition,
    height: f32,
    parent: Entity,
    image: Option<(usize, Entity)>,
}

impl Screen {
    pub(super) fn refresh(&mut self, cmd: &mut Commands, models: &Models, world: &Sandbox) {
        let next = program(world.television_state(self.at), world.inhabitant_tick());
        if self.image.is_some_and(|(old, _)| old == next) {
            return;
        }
        if let Some((_, old)) = self.image.take() {
            cmd.entity(old).despawn()
        }
        let entity = instance(cmd, self.parent, &models.phosphor[next], self.height);
        // The glow, like the programme image, inherits the fitted room's visibility.
        if next != 0 {
            let color = match next {
                1 => Color::srgb(0.61, 0.82, 0.92),
                2 => Color::srgb(0.99, 0.77, 0.67),
                3 => Color::srgb(0.82, 0.66, 0.93),
                _ => Color::srgb(0.83, 0.86, 0.88),
            };
            cmd.spawn((
                PointLight {
                    color,
                    intensity: 1800.,
                    range: 1.6,
                    radius: 0.14,
                    ..default()
                },
                Transform::from_xyz(-0.042, 0.34, -0.35),
                ChildOf(entity),
            ));
        }
        self.image = Some((next, entity));
    }
}

pub(super) fn spawn(
    cmd: &mut Commands,
    models: &Models,
    group: &SeatingGroup,
    level: i8,
    coffee: Option<Handle<WorldAsset>>,
    mut fixture: impl FnMut(&mut Commands, Point, u8) -> Entity,
    screens: &mut Vec<Screen>,
) {
    if let Some(slot) = group.coffee_table {
        let parent = fixture(cmd, slot.point, slot.facing);
        instance(
            cmd,
            parent,
            coffee
                .as_ref()
                .unwrap_or(&models.coffee[usize::from(glass(group))]),
            0.,
        );
    }
    if let Some(tv) = group.television {
        let parent = fixture(cmd, tv.point, tv.facing);
        if tv.low_stand {
            instance(cmd, parent, &models.stand, 0.);
            instance(cmd, parent, &models.receiver, STAND_TOP);
        } else {
            instance(cmd, parent, &models.console, 0.);
        }
        screens.push(Screen {
            at: StoreyPosition {
                level,
                point: tv.point,
            },
            height: if tv.low_stand {
                STAND_TOP
            } else {
                CONSOLE_PLINTH
            },
            parent,
            image: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::furnishing::seating::{SeatForm, TelevisionFixture};

    #[test]
    fn powered_channel_gaps_project_the_test_signal_while_standby_stays_dark() {
        let mut state = TelevisionState {
            powered: false,
            channel: TelevisionChannel::Local,
            volume: Default::default(),
        };
        assert_eq!(program(state, 0), 0);
        state.powered = true;
        assert_eq!(program(state, 0), 2);
        assert_eq!(program(state, 40), 4);
        state.channel = TelevisionChannel::Weather;
        assert_eq!(program(state, 40), 1);
        state.channel = TelevisionChannel::Music;
        assert_eq!(program(state, 0), 3);
    }

    #[test]
    fn stock_sits_within_real_stand_and_table_surfaces() {
        let tv = Point::new(5, 7);
        let table = Point::new(5, 8);
        let mut group = SeatingGroup {
            seats: vec![Point::new(5, 9)],
            facing: 0,
            form: SeatForm::Armchair,
            side_table: None,
            rug: None,
            television: Some(TelevisionFixture {
                point: tv,
                facing: 2,
                low_stand: true,
            }),
            coffee_table: Some(worldgen::PropSlot {
                point: table,
                facing: 1,
                role: PropRole::Table,
            }),
            variant: 0,
        };
        let (center, span) = stock_tray(&group, tv).unwrap();
        assert!(center.x.abs() + span.x / 2. < 0.40 && center.z.abs() + span.y / 2. < 0.27);
        assert!((center.y - 0.145).abs() < 0.001 && center.y < STAND_TOP - 0.22);
        for (variant, surface) in [(0, 0.409), (1, 0.417)] {
            group.variant = variant;
            let (center, span) = stock_tray(&group, table).unwrap();
            assert!(center.x.abs() + span.x / 2. < 0.43 && center.z.abs() + span.y / 2. < 0.26);
            assert!((center.y - surface).abs() < 0.001);
        }
        group.television.as_mut().unwrap().low_stand = false;
        assert!(stock_tray(&group, tv).is_none());
    }
}
