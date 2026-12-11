//! Exterior shell for fitted detached houses with independently planned storeys.

use std::collections::HashSet;

use super::{
    Batch, BuildingPlan, ExteriorLevels, Kit, Lod, Point, RegionalFacade, RoofProfile, Vec3, color,
    exterior_faces, house_finish::HouseFinish, mix_color,
};

pub(super) struct DetachedExterior<'a> {
    upper: HashSet<Point>,
    roof: RoofProfile<'a>,
    roof_limits: [f32; 2],
    ground_limits: [f32; 2],
    ground_wall_top: f32,
}

impl<'a> DetachedExterior<'a> {
    pub(super) fn from_plan(
        plan: &BuildingPlan,
        kit: &'a Kit,
        facade: &RegionalFacade,
    ) -> Option<Self> {
        plan.detached_family?;
        let floor = plan.resolved_storeys.as_deref()?.floor(1)?;
        // A stair opening is inside the upper envelope and needs a roof above it.
        let upper: HashSet<_> = floor.cells.iter().map(|cell| cell.point).collect();
        let min_x = upper.iter().map(|point| point.x).min()?;
        let max_x = upper.iter().map(|point| point.x).max()?;
        let mut roof = RoofProfile::from_plan(plan, kit, Some(facade));
        roof.ridge = (min_x + max_x) as f32 * 0.5;
        roof.half_span = (max_x - min_x + 1) as f32 * 0.5;
        Some(Self {
            roof_limits: depth_limits(upper.iter())?,
            ground_limits: depth_limits(plan.tiles.iter())?,
            upper,
            roof,
            ground_wall_top: facade.storey_height,
        })
    }

    pub(super) fn with_house_finish(mut self, finish: Option<HouseFinish>) -> Self {
        if let Some(finish) = finish {
            finish.finish_gable(&mut self.roof);
        }
        self
    }

    pub(super) fn tile(
        &self,
        exterior: &mut ExteriorLevels,
        point: Point,
        base: Vec3,
        ground_edges: [bool; 4],
        lod: Lod,
        single_storey: &RegionalFacade,
    ) {
        if self.upper.contains(&point) {
            let edges = exterior_faces(&self.upper, point);
            self.roof.tile(exterior.at(2), point, base, edges, lod);
            single_storey.tile(
                exterior.at(1),
                point,
                base + Vec3::Y * self.ground_wall_top,
                edges,
                lod,
                false,
            );
        } else {
            self.shed_roof(exterior.at(1), point, base, ground_edges);
        }
    }

    pub(super) fn lower_roof(&self, batch: &mut Batch, point: Point, base: Vec3, edges: [bool; 4]) {
        if !self.upper.contains(&point) {
            self.shed_roof(batch, point, base, edges);
        }
    }

    fn shed_roof(&self, batch: &mut Batch, point: Point, base: Vec3, edges: [bool; 4]) {
        let [north, east, south, west] = edges;
        let edge = |outer: bool| if outer { 0.61 } else { 0.50 };
        let at = |x, z| base + Vec3::new(x, self.shed_height(point.y as f32 + z), z);
        let corners = [
            at(-edge(west), -edge(north)),
            at(-edge(west), edge(south)),
            at(edge(east), edge(south)),
            at(edge(east), -edge(north)),
        ];
        batch.surface_face(
            corners,
            mix_color(self.roof.roof_tint, [0.36, 0.39, 0.38], 0.35),
            super::Surface::RoofTile,
        );
        for (visible, a, b) in [(north, 3, 0), (east, 2, 3), (south, 1, 2), (west, 0, 1)] {
            if visible {
                let [a, b] = [corners[a], corners[b]];
                let lip = Vec3::Y * 0.09;
                batch.face(
                    [a, a - lip, b - lip, b],
                    color(self.roof.style.accent, 0.80),
                );

                let inside = |p: Vec3| {
                    at(
                        (p.x - base.x).clamp(-0.5, 0.5),
                        (p.z - base.z).clamp(-0.5, 0.5),
                    )
                };
                let [a, b] = [inside(a), inside(b)];
                let wall_top = |p: Vec3| Vec3::new(p.x, base.y + self.ground_wall_top - 0.01, p.z);
                batch.face([a, wall_top(a), wall_top(b), b], self.roof.wall_tint);
            }
        }
    }

    fn shed_height(&self, world_z: f32) -> f32 {
        let [front, rear] = self.roof_limits;
        let [ground_front, ground_rear] = self.ground_limits;
        let fraction = if world_z < front {
            (front - world_z) / (front - ground_front).max(1.0)
        } else {
            (world_z - rear) / (ground_rear - rear).max(1.0)
        };
        self.ground_wall_top + 0.12 + 0.46 * (1.0 - fraction.clamp(0.0, 1.0))
    }
}

fn depth_limits<'a>(points: impl Iterator<Item = &'a Point>) -> Option<[f32; 2]> {
    let mut depth = points.map(|point| point.y);
    let first = depth.next()?;
    let (front, rear) = depth.fold((first, first), |(lo, hi), value| {
        (lo.min(value), hi.max(value))
    });
    Some([front as f32 - 0.5, rear as f32 + 0.5])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::{BuildingKind, Role, ground};
    use worldgen::{
        DetachedHouseFamily, RoomKind,
        storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
    };

    #[test]
    fn roof_levels_follow_support_and_match_across_a_signed_chunk_seam() {
        let kit = Kit::default();
        let door = Point::new(0, -4);
        let tiles: Vec<_> = (-4..5)
            .flat_map(|y| (-3..3).map(move |x| Point::new(x, y)))
            .collect();
        let footprint = tiles.iter().copied().collect();
        let stair_opening = Point::new(0, 0);
        let mut upstairs: Vec<_> = tiles
            .iter()
            .filter(|point| point.y >= -1)
            .copied()
            .map(|point| FloorCell {
                point,
                kind: if point == stair_opening {
                    FloorCellKind::Opening
                } else {
                    FloorCellKind::Room(RoomKind::Rest)
                },
            })
            .collect();
        upstairs.sort_unstable_by_key(|cell| cell.point);
        let building = BuildingPlan {
            id: door,
            kind: BuildingKind::House,
            storeys: 2,
            door,
            supply: Point::new(0, 3),
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            dwellings: Vec::new(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                upper_home: Default::default(),
                lodging: Default::default(),
                seating: Default::default(),
                id: door,
                floors: vec![
                    FloorPlan {
                        edges: Vec::new(),
                        level: 0,
                        cells: Vec::new(),
                        props: Vec::new(),
                    },
                    FloorPlan {
                        edges: Vec::new(),
                        level: 1,
                        cells: upstairs,
                        props: Vec::new(),
                    },
                ],
                stairs: Vec::new(),
            })),
            detached_family: Some(DetachedHouseFamily::RearStair),
            storefront: None,
        };
        let mut facade = RegionalFacade::new(
            &building,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            731,
        )
        .unwrap();
        let shell = DetachedExterior::from_plan(&building, &kit, &facade).unwrap();
        facade.storeys = 1;
        let seam = |point: Point, lod, level| {
            let mut exterior = ExteriorLevels::new(2);
            let origin = ground(point.chunk().origin());
            shell.tile(
                &mut exterior,
                point,
                ground(point) - origin,
                exterior_faces(&footprint, point),
                lod,
                &facade,
            );
            let mut edge: Vec<_> = exterior
                .at(level)
                .positions
                .iter()
                .map(|&vertex| Vec3::from_array(vertex) + origin)
                .filter(|vertex| vertex.x == -0.5)
                .map(|vertex| (vertex.y, vertex.z))
                .collect();
            edge.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            edge.dedup();
            edge
        };
        let low = seam(Point::new(-1, -3), Lod::Near, 1);
        let high = seam(Point::new(-1, 0), Lod::Near, 2);
        assert!(!low.is_empty() && !high.is_empty());
        assert_eq!(low, seam(Point::new(0, -3), Lod::Far, 1));
        assert_eq!(high, seam(stair_opening, Lod::Far, 2));
        assert!(seam(Point::new(-1, -3), Lod::Near, 2).is_empty());
        assert!(seam(Point::new(-1, 0), Lod::Near, 0).is_empty());
        assert!(low.iter().all(|&(y, _)| y < facade.wall_top() * 2.0));
        assert!(high.iter().all(|&(y, _)| y > facade.wall_top() * 2.0));
    }
}
