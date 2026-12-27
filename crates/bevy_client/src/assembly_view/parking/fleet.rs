//! Reconcile the generated street furniture with the actual parked cars.
//! Unknown spaces can use the distant scenery. After discovery the ledger owns
//! the space, including an empty space, and a car may be parked off-bay.
use super::*;
use sandbox_world::nav::{ParkedVehicle, ParkingIndex, ParkingLedger};
use std::collections::HashMap;

const DETAIL_IN: u32 = 26;
const DETAIL_OUT: u32 = 33;
const VISIBLE: u32 = 108;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    car: ParkedVehicle,
    detail: bool,
    offset: Vec2,
    yaw: Option<f32>,
}

impl Placement {
    fn pose(self, world: &Sandbox, origin: Point) -> Transform {
        let (yaw, offset) = if let Some(yaw) = self.yaw {
            (yaw, self.offset)
        } else if self.car.kind == VehicleKind::Car
            && let WorldSource::Region(region) = world.worldgen()
        {
            let slot = self.car.street_pose(region, world.pinned_legacy_building());
            let offset = Vec2::new(
                (slot.center[0] - f64::from(slot.cell.x)) as f32,
                (slot.center[1] - f64::from(slot.cell.y)) as f32,
            );
            (
                (std::f64::consts::FRAC_PI_2 - slot.angle_rad) as f32,
                offset,
            )
        } else {
            let forward = facing_to_forward(self.car.facing);
            let [x, z] =
                road_tangent_forward_at(world, self.car.parked_at, forward).unwrap_or(forward);
            (x.atan2(z), self.offset)
        };
        let at = ground_rel(self.car.parked_at, origin).xz() + offset;
        let kind = match self.car.kind {
            VehicleKind::Car => DrivenVisualKind::Car,
            VehicleKind::Rv => DrivenVisualKind::Rv,
            VehicleKind::Bicycle => DrivenVisualKind::Bicycle,
            VehicleKind::Ferry => unreachable!("ferries have their own service"),
        };
        vehicle_grounded_pose_for_world(world, origin, kind, at.x, at.y, yaw, false)
    }
}

struct Instance {
    root: Entity,
    placement: Placement,
    origin: Point,
    pose: Transform,
    seen: bool,
}

#[derive(Default)]
pub(super) struct ParkedFleet {
    index: ParkingIndex,
    active: Option<u32>,
    cars: HashMap<(Point, VehicleKind), usize>,
    placements: Vec<Option<Placement>>,
    visible: HashMap<u32, Instance>,
}

impl ParkedFleet {
    fn read_ledger(&mut self, ledger: &ParkingLedger, player: Point, active: Option<u32>) {
        self.index = ledger.index().clone();
        self.active = active;
        self.cars.clear();
        self.placements.clear();
        for &car in self.index.parked_near(player, VISIBLE) {
            let key = (car.parked_at, car.kind);
            if !car.kind.is_player_drivable()
                || active == Some(car.id)
                || self.cars.contains_key(&key)
            {
                continue;
            }
            let dx = player.x.abs_diff(car.parked_at.x);
            let dz = player.y.abs_diff(car.parked_at.y);
            let was_near = self
                .visible
                .get(&car.id)
                .is_some_and(|v| v.placement.detail);
            let near = if was_near { DETAIL_OUT } else { DETAIL_IN };
            self.cars.insert(key, self.placements.len());
            self.placements.push(Some(Placement {
                car,
                detail: car.kind == VehicleKind::Car && dx * dx + dz * dz <= near * near,
                offset: Vec2::ZERO,
                yaw: None,
            }));
        }
    }

    fn absent_proxy(&self, point: Point, kind: VehicleKind) -> Visibility {
        if self
            .index
            .parked_at(point)
            .any(|car| Some(car.id) == self.active)
            || (self.index.bay_at(point, kind).is_some()
                && !self.index.parked_at(point).any(|car| car.kind == kind))
        {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }

    fn rv_visibility(&mut self, point: Point) -> Visibility {
        let Some(&i) = self.cars.get(&(point, VehicleKind::Rv)) else {
            return self.absent_proxy(point, VehicleKind::Rv);
        };
        if self.placements[i].is_some_and(|p| p.car.bay_id.is_some()) {
            self.placements[i] = None;
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }

    fn proxy_visibility(&mut self, proxy: &ParkedCarBay) -> Visibility {
        let Some(&index) = self.cars.get(&(proxy.at, VehicleKind::Car)) else {
            return self.absent_proxy(proxy.at, VehicleKind::Car);
        };
        let Some(p) = &mut self.placements[index] else {
            return Visibility::Hidden;
        };
        if !p.detail && p.car.car_appearance() == proxy.appearance && p.car.bay_id.is_some() {
            self.placements[index] = None;
            return Visibility::Inherited;
        }
        if p.car.bay_id.is_some() {
            p.yaw = Some(proxy.yaw);
            p.offset = proxy.offset;
        }
        Visibility::Hidden
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync(
        &mut self,
        commands: &mut Commands,
        assets: &StreetVehicles,
        world: &Sandbox,
        origin: Point,
        proxies: &mut Query<(&ParkedCarBay, &mut Visibility)>,
        rvs: &mut Query<(&ParkedRvBay, &mut Visibility), Without<ParkedCarBay>>,
        active: Option<u32>,
    ) {
        self.read_ledger(&world.parking, world.player(), active);
        for (proxy, mut vis) in proxies {
            vis.set_if_neq(self.proxy_visibility(proxy));
        }
        for (proxy, mut vis) in rvs {
            vis.set_if_neq(self.rv_visibility(proxy.0));
        }
        for prev in self.visible.values_mut() {
            prev.seen = false;
        }
        for &place in self.placements.iter().flatten() {
            let id = place.car.id;
            if let Some(prev) = self.visible.get_mut(&id) {
                if prev.placement == place {
                    prev.seen = true;
                    if prev.origin != origin {
                        prev.pose.translation += ground_rel(prev.origin, origin);
                        prev.origin = origin;
                        commands.entity(prev.root).insert(prev.pose);
                    }
                    continue;
                }
                commands.entity(prev.root).despawn();
            }
            let appearance = place.car.car_appearance();
            let pose = place.pose(world, origin);
            let root = commands
                .spawn((Name::new("Parked vehicle"), pose, Visibility::Inherited))
                .id();
            match place.car.kind {
                VehicleKind::Car if place.detail => {
                    assets
                        .sedan
                        .spawn(commands, root, appearance, world.seed(), id, false);
                }
                VehicleKind::Car => {
                    let index = model_index(appearance.body);
                    let paint = usize::from(appearance.paint) % 6;
                    commands
                        .entity(root)
                        .insert(WorldAssetRoot(assets.bodies[index][paint].clone()));
                }
                VehicleKind::Rv => {
                    commands
                        .entity(root)
                        .insert(WorldAssetRoot(assets.rv_body.clone()));
                    commands.spawn((
                        WorldAssetRoot(assets.rv_roof.clone()),
                        VehicleCutawayRoof(VehicleCutawayKind::Rv),
                        VehicleCutawayOwner(VehicleCutawayTarget::RvBay(place.car.parked_at)),
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        ChildOf(root),
                    ));
                }
                VehicleKind::Bicycle => {
                    commands
                        .entity(root)
                        .insert(WorldAssetRoot(assets.bicycle.clone()));
                }
                VehicleKind::Ferry => unreachable!("ferries have their own service"),
            }
            self.visible.insert(
                id,
                Instance {
                    root,
                    placement: place,
                    pose,
                    origin,
                    seen: true,
                },
            );
        }
        self.visible.retain(|_, v| {
            if !v.seen {
                commands.entity(v.root).despawn();
            }
            v.seen
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::agents::AgentId;

    #[test]
    fn leaving_an_rv_bay_never_hides_its_neighbour_or_duplicates_the_returning_vehicle() {
        let mut ledger = ParkingLedger::default();
        let mut fleet = ParkedFleet::default();
        let origin = Point::new(23, 48);
        let next = Point::new(29, 48);
        let drop = Point::new(39, 48);
        for at in [origin, next] {
            ledger.discover_curb(at, 0, VehicleKind::Rv, None);
        }
        let rv = *ledger.vehicle_at(origin).unwrap();
        assert!(ledger.board_vehicle(rv.id, AgentId(0)));
        fleet.read_ledger(&ledger, next, Some(rv.id));
        assert_eq!(fleet.rv_visibility(origin), Visibility::Hidden);
        assert_eq!(fleet.rv_visibility(next), Visibility::Inherited);
        assert!(fleet.placements.iter().flatten().next().is_none());
        assert!(ledger.alight_vehicle(rv.id, drop, None));
        fleet.read_ledger(&ledger, drop, None);
        assert_eq!(fleet.rv_visibility(origin), Visibility::Hidden);
        assert_eq!(fleet.rv_visibility(next), Visibility::Inherited);
        let positions: Vec<_> = fleet
            .placements
            .iter()
            .flatten()
            .map(|p| p.car.parked_at)
            .collect();
        assert_eq!(positions, [drop]);
        assert!(ledger.board_vehicle(rv.id, AgentId(0)));
        assert!(ledger.alight_vehicle(rv.id, origin, rv.bay_id));
        fleet.read_ledger(&ledger, next, None);
        assert_eq!(fleet.rv_visibility(origin), Visibility::Inherited);
        assert_eq!(fleet.rv_visibility(next), Visibility::Inherited);
        assert!(fleet.placements.iter().flatten().next().is_none());
    }

    #[test]
    fn parked_and_driven_cars_have_one_visible_owner_across_streaming() {
        let mut ledger = ParkingLedger::default();
        let mut fleet = ParkedFleet::default();
        let player = Point::new(38, -6106);
        let dest = Point::new(44, -6104);
        let proxy = ParkedCarBay {
            at: player,
            appearance: CarAppearance {
                body: ParkedBody::CargoVan,
                paint: 2,
            },
            yaw: 1.1,
            offset: Vec2::new(0.22, -0.08),
        };
        fleet.read_ledger(&ledger, player, None);
        assert_eq!(fleet.proxy_visibility(&proxy), Visibility::Inherited);
        ledger.discover_curb(player, 1, VehicleKind::Car, Some(proxy.appearance));
        let id = ledger.vehicle_at(player).expect("vehicle").id;
        fleet.read_ledger(&ledger, Point::new(88, -6106), None);
        assert_eq!(fleet.proxy_visibility(&proxy), Visibility::Inherited);
        assert_eq!(fleet.placements.iter().flatten().count(), 0);
        fleet.read_ledger(&ledger, player, None);
        assert_eq!(fleet.proxy_visibility(&proxy), Visibility::Hidden);
        let detail = fleet.placements[0].expect("close-up");
        assert!(detail.detail);
        assert_eq!(detail.yaw, Some(proxy.yaw));
        assert_eq!(detail.offset, proxy.offset);
        assert!(ledger.board_vehicle(id, AgentId(0)));
        fleet.read_ledger(&ledger, player, Some(id));
        assert_eq!(fleet.proxy_visibility(&proxy), Visibility::Hidden);
        assert!(fleet.placements.is_empty());
        assert!(ledger.alight_vehicle(id, dest, None));
        fleet.read_ledger(&ledger, player, None);
        assert_eq!(fleet.proxy_visibility(&proxy), Visibility::Hidden);
        let moved = fleet.placements[0].expect("moved vehicle");
        assert_eq!(moved.car.parked_at, dest);
        assert_eq!(moved.car.car_appearance(), proxy.appearance);
        assert_eq!(moved.yaw, None);
        assert_eq!(moved.offset, Vec2::ZERO);
        fleet.read_ledger(&ledger, Point::new(11, 22), None);
        assert!(fleet.placements.is_empty());
    }
}
