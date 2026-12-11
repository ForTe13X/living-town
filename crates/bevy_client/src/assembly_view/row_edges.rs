//! Draw native compact-house partitions at the physical edge between two squares.
use super::*;
use worldgen::storeys::FloorEdgeKind;

pub(super) struct RowWalls<'a> {
    pub front_door: Point,
    pub mirrored: bool,
    pub floor: &'a FloorPlan,
    pub facade: &'a RegionalFacade,
    pub kit: &'a Kit,
    pub lod: Lod,
}

impl RowWalls<'_> {
    /// The physical separating segment is batched once. Either adjoining home's
    /// cutaway can then replace that segment with its own low interior section.
    pub(super) fn exterior(
        &self,
        geometry: &mut BuildingGeometry,
        translation: Vec3,
        coord: ChunkCoord,
        world: &Sandbox,
        opened: impl Fn(Point) -> bool,
    ) {
        let mut shared = std::collections::BTreeMap::new();
        for edge in &self.floor.edges {
            let outside = match (self.floor.cell(edge.a), self.floor.cell(edge.b)) {
                (Some(_), None) if edge.a.chunk() == coord => edge.b,
                (None, Some(_)) if edge.b.chunk() == coord => edge.a,
                _ => continue,
            };
            if let Some(other) = world.compact_owner_at(outside, self.floor.level) {
                shared.insert(outside, other);
            }
        }
        self.draw(
            geometry.exterior.at(self.floor.level as u8),
            translation,
            false,
            |inside, outside| inside.chunk() == coord && !shared.contains_key(&outside),
            &opened,
        );
        let neighbors = shared
            .values()
            .copied()
            .filter(|&other| self.front_door < other)
            .collect::<std::collections::BTreeSet<_>>();
        for other in neighbors {
            self.draw(
                geometry
                    .party_walls
                    .entry((other, self.floor.level))
                    .or_default(),
                translation,
                false,
                |inside, outside| inside.chunk() == coord && shared.get(&outside) == Some(&other),
                &opened,
            );
        }
    }

    pub(super) fn draw(
        &self,
        mesh: &mut Batch,
        translation: Vec3,
        cutaway: bool,
        include: impl Fn(Point, Point) -> bool,
        opened: impl Fn(Point) -> bool,
    ) {
        for edge in &self.floor.edges {
            let has_a = self.floor.cell(edge.a).is_some();
            let has_b = self.floor.cell(edge.b).is_some();
            let exterior = has_a != has_b;
            if (!cutaway && !exterior) || (!has_a && !has_b) {
                continue;
            }
            let (inside, outside) = if has_a {
                (edge.a, edge.b)
            } else {
                (edge.b, edge.a)
            };
            if !include(inside, outside) {
                continue;
            }
            let side = SIDES
                .iter()
                .position(|&(dx, dy)| (inside.x + dx, inside.y + dy) == (outside.x, outside.y))
                .expect("cardinal compact partition");
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let at = ground(inside) + translation;
            let face = FacadeFace { base: at, rotation };
            if exterior
                && !cutaway
                && self.facade.upper_front.draw(
                    mesh,
                    &face,
                    inside,
                    (self.floor.level, side, 0.),
                    self.facade,
                    self.lod,
                )
            {
                continue;
            }
            let wall = self.kit.style(Role::Wall);
            // Give each face its own inward thickness at a shared party line.
            let center = at + rotation * Vec3::new(0.0, 0.0, if exterior { -0.46 } else { -0.50 });
            let h = if cutaway {
                0.36
            } else {
                self.facade.storey_height
            };
            let block = |mesh: &mut Batch, x: f32, y: f32, z: f32, size: Vec3, paint: Tint| {
                mesh.oriented_box(
                    center + rotation * Vec3::new(x, y, z),
                    size,
                    rotation,
                    paint,
                );
            };
            let plaster = mix_color(wall.accent, [0.78, 0.75, 0.65], 0.68);
            let tint = if exterior {
                color(self.facade.skin, 1.0)
            } else {
                plaster
            };
            let trim = self.facade.frame;
            match edge.kind {
                FloorEdgeKind::Door { anchor } => {
                    // The passage lies between the cells. Keeping the hinge on that line
                    // preserves the visible opening in both directions of travel.
                    let door = Entry {
                        base: center,
                        facing: side,
                        exterior: false,
                        wall,
                        door: self.kit.style(Role::Door),
                        open: opened(anchor),
                    };
                    let front = exterior && anchor == self.front_door && self.floor.level == 0;
                    // The low partitions reveal each branch. Keep its private entries
                    // tall enough to read which way the door opens from either side.
                    let h = if cutaway
                        && self
                            .facade
                            .studio
                            .as_ref()
                            .is_some_and(|s| s.hall_door(self.floor.level, anchor))
                    {
                        1.45
                    } else {
                        h
                    };
                    door.draw_with_skin(
                        mesh,
                        h,
                        self.lod,
                        if exterior {
                            mix_color(
                                door.door.color,
                                if self.mirrored {
                                    [0.18, 0.32, 0.27]
                                } else {
                                    [0.42, 0.25, 0.19]
                                },
                                0.73,
                            )
                        } else {
                            color(door.door.color, 0.95)
                        },
                    );
                    if front && !cutaway {
                        block(mesh, 0.0, 0.06, -0.28, Vec3::new(1.26, 0.12, 0.54), trim);
                        block(
                            mesh,
                            0.0,
                            h - 0.15,
                            -0.34,
                            Vec3::new(1.28, 0.10, 0.74),
                            mix_color(wall.accent, [0.21, 0.35, 0.31], 0.78),
                        );
                        for x in [-0.44, 0.44] {
                            block(mesh, x, h - 0.28, -0.19, Vec3::new(0.065, 0.19, 0.20), trim);
                        }
                    }
                }
                kind => {
                    block(mesh, 0.0, h * 0.5, 0.0, Vec3::new(1.0, h, 0.078), tint);
                    block(
                        mesh,
                        0.0,
                        h - 0.028,
                        0.0,
                        Vec3::new(1.0, 0.056, 0.087),
                        trim,
                    );
                    if cutaway {
                        continue;
                    }
                    if self.lod == Lod::Near {
                        let mortar = mix_color(self.facade.skin, [0.72, 0.63, 0.53], 0.27);
                        for n in 1..13 {
                            let y = h * n as f32 / 13.0;
                            face.panel(
                                mesh,
                                Vec3::new(0.0, y, -0.501),
                                Vec2::new(1.0, 0.012),
                                mortar,
                            );
                            let stagger = if n % 2 == 0 { -0.24 } else { 0.0 };
                            for x in [stagger, stagger + 0.42] {
                                face.panel(
                                    mesh,
                                    Vec3::new(x, y - h / 26.0, -0.502),
                                    Vec2::new(0.012, h / 13.0),
                                    mortar,
                                );
                            }
                        }
                    }
                    if kind == FloorEdgeKind::Window {
                        let bath =
                            self.floor.cell(inside) == Some(FloorCellKind::Room(RoomKind::Bath));
                        let cy = if bath { h * 0.71 } else { h * 0.60 };
                        let wh = if bath { 0.65 } else { 1.13 };
                        block(mesh, 0.0, cy, -0.052, Vec3::new(0.78, wh, 0.08), trim);
                        block(
                            mesh,
                            0.0,
                            cy,
                            -0.102,
                            Vec3::new(0.68, wh - 0.12, 0.02),
                            self.facade.glazing,
                        );
                        block(
                            mesh,
                            0.0,
                            cy,
                            -0.12,
                            Vec3::new(0.028, wh - 0.11, 0.022),
                            trim,
                        );
                        block(
                            mesh,
                            0.0,
                            cy + 0.09,
                            -0.12,
                            Vec3::new(0.68, 0.027, 0.022),
                            trim,
                        );
                        block(
                            mesh,
                            0.0,
                            cy - wh * 0.5,
                            -0.093,
                            Vec3::new(0.89, 0.074, 0.19),
                            trim,
                        );
                    }
                }
            }
        }
    }
}
