//! The shelf shell persists while the finite inventory selects its address-stable arrangement.
use super::*;
use sandbox_world::stock::ItemKind;
use worldgen::furnishing::upper_home::{UpperProgram, UpperRoom, WallShelf};

pub(super) fn sitting(rooms: &[UpperRoom], point: Point) -> bool {
    rooms
        .iter()
        .any(|r| r.program == UpperProgram::ShopSitting && r.cells.binary_search(&point).is_ok())
}

pub(super) fn model(server: &AssetServer, name: &str) -> Handle<WorldAsset> {
    server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/upper-{name}.glb")))
}

fn library(seed: u64, at: StoreyPosition) -> bool {
    (seed ^ at.point.x as u64 ^ at.point.y as u64 ^ at.level as u64) & 1 == 0
}

fn arrangement(seed: u64, at: StoreyPosition, band: u8) -> Option<&'static str> {
    match (library(seed, at), band) {
        (_, 0) => None,
        (true, 1) => Some("shelf-library-few"),
        (true, _) => Some("shelf-library-full"),
        (false, 1) => Some("shelf-newsroom-few"),
        (false, _) => Some("shelf-newsroom-full"),
    }
}

#[derive(Default)]
pub(super) struct Displays {
    mounted: Vec<Mounted>,
    last: Option<(u64, u64, Option<StoreyPosition>)>,
}

struct Mounted {
    at: StoreyPosition,
    support: Entity,
    band: u8,
    image: Option<Entity>,
}

impl Displays {
    pub(super) fn register(&mut self, at: StoreyPosition, support: Entity) {
        self.mounted.push(Mounted {
            at,
            support,
            band: 0,
            image: None,
        });
    }

    /// Each image is a child of its own physical ledge, inheriting the room and facing
    /// cuts. Keep the previous arrangement until the player's hand reaches the shelf.
    pub(super) fn refresh(&mut self, cmd: &mut Commands, server: &AssetServer, exp: &Expedition) {
        if self.mounted.is_empty() {
            return;
        }
        let world = &exp.world;
        let before = exp
            .shelf_reach
            .as_ref()
            .and_then(|r| r.before_contact(world))
            .filter(|b| b.wall_mounted);
        let key = (
            exp.view_restore_epoch,
            world.stock_revision(),
            before.map(|b| b.at),
        );
        if self.last == Some(key) {
            return;
        }
        self.last = Some(key);
        let stock = world.active_stock();
        for mount in &mut self.mounted {
            let band = before
                .filter(|b| b.at == mount.at)
                .or_else(|| stock.iter().find(|b| b.at == mount.at))
                .and_then(|b| b.wall_shelf_overlay())
                .unwrap_or(0);
            if band == mount.band {
                continue;
            }
            mount.band = band;
            if let Some(old) = mount.image.take() {
                cmd.entity(old).despawn();
            }
            mount.image = arrangement(world.seed(), mount.at, band).map(|name| {
                cmd.spawn((
                    WorldAssetRoot(model(server, name)),
                    Transform::IDENTITY,
                    ChildOf(mount.support),
                ))
                .id()
            });
        }
    }
}

/// World-axis offset relative to the anchor centre at floor height. The hand aims for the
/// front of the group instead of reaching through the shelf toward its supporting wall.
pub(crate) fn wall_shelf_grip(world: &Sandbox, at: StoreyPosition, item: ItemKind) -> Option<Vec3> {
    let storeys = world.active_building_plan()?.resolved_storeys.as_ref()?;
    let shelf = storeys
        .upper_home
        .get(&at.level)?
        .iter()
        .flat_map(|r| &r.shelves)
        .find(|s| s.anchor == at.point)?;
    Some(grip(library(world.seed(), at), shelf, item))
}

fn grip(library: bool, shelf: &WallShelf, item: ItemKind) -> Vec3 {
    use ItemKind::*;
    let (x, y) = match (library, item) {
        (true, VideoCassette | PortableCdPlayer | MusicDisc) => (-0.42, 1.77),
        (false, PictureBook | PhotoBook | Paperback | ReferenceBook) => (-0.34, 1.77),
        (false, VideoCassette | PortableCdPlayer | MusicDisc | SnowGlobe) => (0.31, 1.10),
        (true, SnowGlobe) => (0.04, 1.17),
        (true, _) => (-0.34, 1.17),
        (false, _) => (-0.30, 1.09),
    };
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(shelf.facing)) * Vec3::new(x, y, 0.167)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjacent_bays_keep_independent_groupings_at_every_fill_threshold() {
        let a = StoreyPosition {
            point: Point::new(-12, 7),
            level: 1,
        };
        let b = StoreyPosition {
            point: Point::new(-12, 8),
            ..a
        };
        assert_eq!(arrangement(42, a, 0), None);
        for band in [1, 2] {
            assert_ne!(arrangement(42, a, band), arrangement(42, b, band));
        }
        assert_ne!(arrangement(42, a, 1), arrangement(42, a, 2));
        for facing in 0..4 {
            let (dx, dz) = SIDES[usize::from(facing)];
            let front = Vec3::new(dx as f32, 0., dz as f32);
            let shelf = WallShelf {
                anchor: a.point,
                wall: Point::new(-12 - dx, 7 - dz),
                facing,
                approach: Point::new(-12 + dx, 7 + dz),
            };
            for item in [ItemKind::LocalNewspaper, ItemKind::MusicDisc] {
                let point = grip(true, &shelf, item);
                assert!((point.dot(front) + 0.167).abs() < 0.0001);
                assert!((1.065..=1.77).contains(&point.y));
            }
        }
    }
}
