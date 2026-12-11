use super::*;
use worldgen::windows::CurtainBay;

impl Sandbox {
    /// Check the signed physical elevation for buildings that provide one.
    pub fn admits_upper_curtain(&self, building: Point, curtain: CurtainBay) -> bool {
        match self.worldgen() {
            WorldSource::Region(region) => {
                region.highstreet_facade(building).is_none_or(|facade| {
                    facade.bays.iter().any(|bay| {
                        bay.opening == worldgen::regional::HighStreetFacadeOpening::Curtain(curtain)
                    })
                })
            }
            WorldSource::Expedition(_) => true,
        }
    }

    pub fn curtain_in_reach(&self) -> Option<CurtainBay> {
        if self.player_level() > 0 {
            return self
                .reachable_upper_curtains()
                .min_by_key(|bay| (bay.inside != self.player(), bay.wall));
        }
        let building = self.active_building_plan()?;
        if building.kind != BuildingKind::House || self.player_level() != 0 {
            return None;
        }
        let floor = self.active_interior()?.floor(0)?;
        let p = self.player();
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .filter_map(|(dx, dy)| {
                building.curtain_bay(self.seed(), floor, Point::new(p.x + dx, p.y + dy))
            })
            .find(|b| b.inside == p)
    }

    fn reachable_upper_curtains(&self) -> impl Iterator<Item = CurtainBay> + '_ {
        let p = self.player();
        let level = self.player_level();
        let building = self.active_building_plan();
        let storeys = self.active_interior();
        storeys
            .and_then(|s| s.upper_home.get(&level))
            .into_iter()
            .flatten()
            .flat_map(|r| r.frontage.as_deref().unwrap_or_default())
            .copied()
            .filter(move |bay| {
                building.is_some_and(|plan| self.admits_upper_curtain(plan.id, *bay))
            })
            .filter(move |bay| {
                let (dx, dy) = bay.outward;
                let tangent = (p.x - bay.inside.x, p.y - bay.inside.y);
                bay.inside == p
                    || ((tangent == (dy, -dx) || tangent == (-dy, dx))
                        && storeys.and_then(|s| s.floor(level)).is_some_and(|f| {
                            matches!(f.cell(p), Some(FloorCellKind::Room(_)))
                                && f.edge_between(p, bay.inside).is_none()
                        }))
            })
    }

    /// Select a particular upper window from its operating square or beside it on the same wall.
    pub fn upper_curtain_in_reach_at(&self, point: Point) -> Option<CurtainBay> {
        self.reachable_upper_curtains()
            .filter(|bay| bay.wall.point == point || bay.inside == point)
            .min_by_key(|bay| (bay.wall.point != point, bay.wall))
    }

    /// Can the occupied room see out through the center of this signed opening?
    /// Trace architectural cells up to its inside face. A closed curtain blocks the last edge.
    pub fn can_see_through_upper_window(&self, bay: CurtainBay) -> bool {
        if self.player_level() != bay.wall.level || self.curtain_closed(bay.wall) {
            return false;
        }
        let Some(storeys) = self.active_interior() else {
            return false;
        };
        let Some(floor) = storeys.floor(bay.wall.level) else {
            return false;
        };
        let registered = storeys
            .upper_home
            .get(&bay.wall.level)
            .is_some_and(|rooms| {
                rooms
                    .iter()
                    .any(|r| r.frontage.as_ref().is_some_and(|bays| bays.contains(&bay)))
            });
        registered
            && self
                .active_building_plan()
                .is_some_and(|plan| self.admits_upper_curtain(plan.id, bay))
            && crate::hall_discovery::grid_sightline(self.player(), bay.wall.point, |a, b| {
                if b == bay.wall.point {
                    return a == bay.inside;
                }
                let edge_clear = match floor.edge_between(a, b).map(|e| e.kind) {
                    Some(FloorEdgeKind::Wall) => false,
                    Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                        point: anchor,
                        level: floor.level,
                    }),
                    _ => true,
                };
                edge_clear
                    && match floor.cell(b) {
                        Some(FloorCellKind::Room(_)) => true,
                        Some(FloorCellKind::Door) => self.door_open_at(StoreyPosition {
                            point: b,
                            level: floor.level,
                        }),
                        _ => false,
                    }
            })
    }

    pub fn curtain_closed(&self, wall: StoreyPosition) -> bool {
        self.closed_curtains.contains(&wall)
    }

    /// Returns the new closed state of the reachable curtain.
    pub fn toggle_nearby_curtain(&mut self) -> Option<bool> {
        if !self.activity.is_free() {
            return None;
        }
        let wall = self.curtain_in_reach()?.wall;
        Some(self.toggle_curtain(wall))
    }

    pub fn toggle_upper_curtain_at(&mut self, point: Point) -> Option<bool> {
        if !self.activity.is_free() {
            return None;
        }
        let wall = self.upper_curtain_in_reach_at(point)?.wall;
        Some(self.toggle_curtain(wall))
    }

    pub fn toggle_curtain_for(
        &mut self,
        agent: crate::agents::AgentId,
        wall: StoreyPosition,
    ) -> Option<bool> {
        if agent == crate::agents::AgentId(0) {
            if !self.activity.is_free() {
                return None;
            }
            if !self.valid_curtain(wall) {
                return None;
            }
            return Some(self.toggle_curtain(wall));
        }
        if !self.agents.is_alive(agent) || !self.valid_curtain(wall) {
            return None;
        }
        Some(self.toggle_curtain(wall))
    }

    fn toggle_curtain(&mut self, wall: StoreyPosition) -> bool {
        if self.closed_curtains.remove(&wall) {
            false
        } else {
            self.closed_curtains.insert(wall);
            true
        }
    }

    pub(crate) fn valid_curtain(&self, wall: StoreyPosition) -> bool {
        if !wall.point.in_bounds() || wall.level < 0 {
            return false;
        }
        if wall.level > 0 {
            if self.generation_version()
                < worldgen::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            {
                return false;
            }
            // An edge window can be keyed to the air square beyond the floor outline.
            // Resolve the floor owner from its neighboring inside square.
            return [(0, -1), (1, 0), (0, 1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| {
                    let inside = Point::new(wall.point.x + dx, wall.point.y + dy);
                    self.interior_at(StoreyPosition {
                        point: inside,
                        level: wall.level,
                    })
                    .and_then(|i| {
                        i.storeys().upper_home.get(&wall.level).map(|rooms| {
                            rooms
                                .iter()
                                .flat_map(|r| r.frontage.as_deref().unwrap_or_default())
                                .any(|b| {
                                    b.wall == wall
                                        && b.inside == inside
                                        && self.admits_upper_curtain(i.building.id, *b)
                                })
                        })
                    })
                    .unwrap_or(false)
                });
        }
        self.interior_at(wall).is_some_and(|i| {
            i.storeys()
                .floor(0)
                .is_some_and(|f| i.building.curtain_bay(self.seed(), f, wall.point).is_some())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use worldgen::regional::{
        REGION_GENERATOR_VERSION, RegionalWorld, SIDE_STREET_REGION_GENERATOR_VERSION, SiteKind,
    };

    #[test]
    fn room_side_action_survives_loading_and_restores_original_bytes() {
        for version in [
            SIDE_STREET_REGION_GENERATOR_VERSION,
            REGION_GENERATOR_VERSION,
        ] {
            verify_curtain_roundtrip(version);
        }
    }

    fn verify_curtain_roundtrip(version: u32) {
        let seed = 17;
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let stand = region
            .find_site(region.spawn(), SiteKind::Home, 512, |house| {
                let plan = plan_building(house);
                let floor = plan.floor(0)?;
                floor
                    .cells
                    .iter()
                    .filter_map(|c| house.curtain_bay(seed, floor, c.point))
                    .map(|b| b.inside)
                    .find(|p| region.building_id_at(*p) == Some(house.id))
            })
            .expect("reachable home with a room-side curtain");
        let mut world = Sandbox::from_region_at(region, stand).unwrap();
        let fitted = world.curtain_in_reach().unwrap();
        assert_eq!(fitted.inside, stand);
        assert!(!world.is_walkable(fitted.wall.point));
        let before = world.to_json().unwrap();
        assert!(!before.contains("closed_curtains"));
        assert_eq!(world.toggle_nearby_curtain(), Some(true));
        let closed = world.to_json().unwrap();
        let mut cold = world.restore_json(&closed).unwrap();
        assert_eq!(cold.player(), stand);
        assert!(cold.curtain_closed(fitted.wall));
        assert_eq!(cold.toggle_nearby_curtain(), Some(false));
        assert_eq!(cold.to_json().unwrap(), before);

        let mut invalid: Value = serde_json::from_str(&closed).unwrap();
        invalid["closed_curtains"] = json!([fitted.wall, fitted.wall]);
        assert!(world.restore_json(&invalid.to_string()).is_err());
        invalid["closed_curtains"] = json!([StoreyPosition {
            level: 1,
            ..fitted.wall
        }]);
        assert!(world.restore_json(&invalid.to_string()).is_err());
        let mut outside = Sandbox::new(17);
        assert_eq!(outside.toggle_nearby_curtain(), None);
    }
}
