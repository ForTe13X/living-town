//! Resolve semantic starts from persisted building and floor geometry.
use super::{Sandbox, WorldSource, stock::supports_container};
use std::collections::BTreeSet;
use worldgen::{
    BuildingPlan, Point, RoomKind,
    regional::SiteKind,
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

const DISCOVERY_CHUNKS: usize = 512;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl Sandbox {
    /// Start inside a generated site with the same furniture, residents and
    /// inventory a player encounters by walking there. The expedition source
    /// owns outposts; every other kind uses the regional atlas.
    pub fn new_site_visit(seed: u64, kind: SiteKind) -> Option<Self> {
        let world = if kind == SiteKind::Outpost {
            Self::new(seed)
        } else {
            Self::new_region(seed)?
        };
        world.enter_generated_site(kind)
    }

    /// Open another fresh visit using this seed, generator version and source.
    /// Only immutable generated geography is shared. Inventory, door state,
    /// occupants and discoveries belong exclusively to the new session.
    pub fn fresh_site_visit(&self, kind: SiteKind) -> Option<Self> {
        if matches!(self.worldgen(), WorldSource::Expedition(_)) != (kind == SiteKind::Outpost) {
            return None;
        }
        Self::from_shared_source(self.generator.clone()).enter_generated_site(kind)
    }

    fn enter_generated_site(mut self, kind: SiteKind) -> Option<Self> {
        let select = |plan: &BuildingPlan| {
            if kind == SiteKind::Civic
                && let WorldSource::Region(region) = self.worldgen()
                && region.version()
                    >= worldgen::regional::NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION
                && let Some(hall) = region.neighborhood_hall(plan.id)
            {
                return Some((
                    plan.id,
                    StoreyPosition {
                        point: hall.reception_approach,
                        level: 0,
                    },
                ));
            }
            if kind == SiteKind::Bank
                && let Some(b) = crate::bank::branch(self.worldgen(), plan.id)
            {
                return Some((
                    plan.id,
                    StoreyPosition {
                        point: b.customer,
                        level: b.level,
                    },
                ));
            }
            let at = fixture_stand(plan, kind, |at| {
                if at.level != 0 {
                    return true;
                }
                self.worldgen().building_id_at(at.point) == Some(plan.id)
                    && self.is_walkable(at.point)
            })?;
            Some((plan.id, at))
        };
        let (id, at) = match self.worldgen() {
            WorldSource::Expedition(_) => {
                let id = self.first_outpost();
                self.buildings_in_chunk(id.chunk())
                    .iter()
                    .find(|p| p.id == id)
                    .and_then(select)?
            }
            WorldSource::Region(r) => r.find_site(r.spawn(), kind, DISCOVERY_CHUNKS, select)?,
        };
        if matches!(self.worldgen(), WorldSource::Region(r) if r.features().non_grid_towns) {
            self.pinned_legacy_building = Some(id);
        }
        if !self.restore_position(at) || self.active_building_plan()?.id != id {
            return None;
        }
        self.update_hall_sight(true);
        Some(self)
    }
}

fn fixture_stand(
    plan: &BuildingPlan,
    kind: SiteKind,
    usable: impl Fn(StoreyPosition) -> bool,
) -> Option<StoreyPosition> {
    let generated;
    let storeys = if let Some(floors) = plan.resolved_storeys.as_deref() {
        floors
    } else {
        generated = plan_building(plan);
        &generated
    };
    let mut choices = Vec::new();
    for floor in &storeys.floors {
        if floor.level != 0 && !(kind == SiteKind::Apartment && floor.level > 0) {
            continue;
        }
        let props: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
        for slot in &floor.props {
            let Some(FloorCellKind::Room(room)) = floor.cell(slot.point) else {
                continue;
            };
            if !supports_container(room, slot.role) {
                continue;
            }
            let room_rank = match (kind, room) {
                (SiteKind::Cinema | SiteKind::NeighborhoodCinema, RoomKind::Reading)
                    if plan.storeys == 2 =>
                {
                    0
                }
                (SiteKind::Factory(_), _)
                    if worldgen::regional::FactorySector::from_control(slot.role).is_some() =>
                {
                    0
                }
                (SiteKind::Factory(_), _) => continue,
                (
                    SiteKind::Shop | SiteKind::Grocery | SiteKind::NeighborhoodShop,
                    RoomKind::Retail,
                )
                | (SiteKind::Hospital | SiteKind::Clinic, RoomKind::Reception)
                | (SiteKind::Bank, RoomKind::Service)
                | (SiteKind::Cinema, RoomKind::Meeting)
                | (SiteKind::Home | SiteKind::Apartment, RoomKind::Kitchen)
                | (SiteKind::Workshop, RoomKind::Workshop)
                | (SiteKind::Civic, RoomKind::Reading)
                | (SiteKind::Motel | SiteKind::Hotel, RoomKind::Meeting) => 0,
                (SiteKind::Shop | SiteKind::Grocery | SiteKind::NeighborhoodShop, _) => continue,
                (SiteKind::Motel | SiteKind::Hotel, RoomKind::Rest | RoomKind::Bath) => continue,
                _ => 1,
            };
            for i in 0..4 {
                let side = (usize::from(slot.facing) + i) % 4;
                let (dx, dy) = SIDES[side];
                let point = Point::new(slot.point.x + dx, slot.point.y + dy);
                if !matches!(floor.cell(point), Some(FloorCellKind::Room(_)))
                    || props.contains(&point)
                    || floor.edge_between(slot.point, point).is_some()
                {
                    continue;
                }
                let at = StoreyPosition {
                    point,
                    level: floor.level,
                };
                choices.push((
                    room_rank,
                    kind == SiteKind::Apartment && floor.level == 0,
                    i != 0,
                    floor.level,
                    point.x.abs_diff(plan.door.x) + point.y.abs_diff(plan.door.y),
                    slot.point,
                    at,
                ));
            }
        }
    }
    choices.sort_unstable();
    choices
        .into_iter()
        .map(|(.., at)| at)
        .find(|&at| usable(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visits_share_geography_without_sharing_doors_items_or_people() {
        let mut original = Sandbox::new_site_visit(70153, SiteKind::Grocery).unwrap();
        let shelf = original.nearby_stock().unwrap();
        assert!(original.take_item(shelf.at, shelf.stacks[0].item));
        original.advance_inhabitants();
        let before = original.to_json().unwrap();
        let fresh = original.fresh_site_visit(SiteKind::Grocery).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &original.generator,
            &fresh.generator
        ));
        assert_eq!(fresh.nearby_stock().unwrap(), shelf);
        assert!(fresh.inventory().is_empty());
        assert!(fresh.inhabitants().is_empty());
        assert!(original.fresh_site_visit(SiteKind::Outpost).is_none());
        assert!(
            Sandbox::new(70153)
                .fresh_site_visit(SiteKind::Grocery)
                .is_none()
        );
        assert_eq!(original.to_json().unwrap(), before);
    }

    #[test]
    fn launch_and_load_keep_the_actual_site_contents_and_occupant() {
        for kind in [SiteKind::Outpost, SiteKind::Grocery, SiteKind::Apartment] {
            let seed = 17019;
            let mut live = Sandbox::new_site_visit(seed, kind).unwrap();
            let site = live.active_building_plan().unwrap().id;
            assert!(kind.matches(seed, live.active_building_plan().unwrap()));
            let shelf = live.nearby_stock().unwrap();
            assert!(live.take_item(shelf.at, shelf.stacks[0].item));
            live.advance_inhabitants();
            assert!(!live.inhabitants().is_empty());
            assert!(!live.inventory().is_empty());
            let reloaded = Sandbox::from_json(&live.to_json().unwrap()).unwrap();
            assert_eq!(reloaded.active_building_plan().unwrap().id, site);
            assert_eq!(
                (live.player(), live.player_level()),
                (reloaded.player(), reloaded.player_level())
            );
            assert_eq!(live.active_stock(), reloaded.active_stock());
            assert_eq!(live.inventory(), reloaded.inventory());
            assert_eq!(live.inhabitants(), reloaded.inhabitants());
        }
    }
}
