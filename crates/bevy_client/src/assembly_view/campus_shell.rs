//! Exterior elevations follow each occupied hospital pavilion independently.
//! A supported roof may sit below a later floor that regains the same footprint.
use super::*;
use worldgen::storeys::{BuildingStoreys, FloorCell};

pub(super) fn fitted(world: &Sandbox, plan: &BuildingPlan) -> bool {
    plan.kind == BuildingKind::Hospital
        && world.generation_version() >= worldgen::regional::MEDICAL_CAMPUS_REGION_GENERATOR_VERSION
        && matches!(world.worldgen(), WorldSource::Region(r) if r.medical_campuses().iter().any(|c|c.entrance==plan.id))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FaceUse {
    Wall,
    Window,
    PublicDoor,
    ReceivingDoor,
}

#[derive(Clone, Copy, Default)]
struct Frontage {
    service: bool,
    jamb: bool,
}

type Frontages = std::collections::BTreeMap<(Point, usize), Frontage>;

struct Layer<'a> {
    floor: &'a FloorPlan,
    below: Option<&'a FloorPlan>,
    above: Option<&'a FloorPlan>,
}

impl<'a> Layer<'a> {
    fn new(stack: &'a BuildingStoreys, floor: &'a FloorPlan) -> Self {
        Self {
            floor,
            below: stack.floor(floor.level - 1),
            above: stack.floor(floor.level + 1),
        }
    }

    fn roof(&self, cell: &FloorCell, covered_opening: bool) -> bool {
        (cell.kind != FloorCellKind::Opening || covered_opening)
            && self.above.and_then(|f| f.cell(cell.point)).is_none()
    }

    fn soffit(&self, cell: &FloorCell) -> bool {
        self.floor.level > 0
            && cell.kind != FloorCellKind::Opening
            && self.below.and_then(|f| f.cell(cell.point)).is_none()
    }

    fn face(
        &self,
        cell: &FloorCell,
        normal: (i32, i32),
        door: Point,
        cadence: i32,
    ) -> Option<FaceUse> {
        let at = cell.point;
        let (dx, dy) = normal;
        if self.floor.cell(Point::new(at.x + dx, at.y + dy)).is_some() {
            return None;
        }
        let backing = self.floor.cell(Point::new(at.x - dx, at.y - dy));
        let portal = cell.kind == FloorCellKind::Door && self.floor.level == 0;
        let role = match backing {
            Some(FloorCellKind::Room(room)) if portal => {
                if room == RoomKind::Storage {
                    FaceUse::ReceivingDoor
                } else {
                    FaceUse::PublicDoor
                }
            }
            Some(FloorCellKind::Room(_))
                if interior_light::clinical_sight::window(
                    self.floor, at, normal, door, cadence, 3.10,
                )
                .is_some() =>
            {
                FaceUse::Window
            }
            _ => FaceUse::Wall,
        };
        Some(role)
    }
}

pub(super) struct Shell<'a> {
    pub(super) stack: &'a BuildingStoreys,
    pub(super) lift: &'a [Point],
    pub(super) facade: &'a RegionalFacade,
    pub(super) kit: &'a Kit,
    pub(super) origin: Vec3,
    pub(super) lod: Lod,
}

impl Shell<'_> {
    /// Follow the actual outside edge to each end of the receiving elevation.
    /// The public entrance keeps its own finish. A full jamb return runs two
    /// bays to either side of each door when the isometric view sections it.
    fn frontages(&self) -> Frontages {
        let mut found = Frontages::new();
        let Some(grade) = self.stack.floor(0) else {
            return found;
        };
        let layer = Layer::new(self.stack, grade);
        for door in grade.cells.iter().filter(|c| c.kind == FloorCellKind::Door) {
            for (side, normal @ (dx, dy)) in SIDES.into_iter().enumerate() {
                let role = layer.face(door, normal, self.facade.door, self.facade.cadence);
                if !matches!(role, Some(FaceUse::PublicDoor | FaceUse::ReceivingDoor)) {
                    continue;
                }
                let service = role == Some(FaceUse::ReceivingDoor);
                for direction in [-1, 1] {
                    for span in 0.. {
                        let p = Point::new(
                            door.point.x + dy * direction * span,
                            door.point.y - dx * direction * span,
                        );
                        if grade.cell(p).is_none()
                            || grade.cell(Point::new(p.x + dx, p.y + dy)).is_some()
                            || !service && span > 2
                        {
                            break;
                        }
                        found.insert(
                            (p, side),
                            Frontage {
                                service,
                                jamb: span <= 2,
                            },
                        );
                    }
                }
            }
        }
        found
    }

    /// Draw all levels below the limit. A terrace is stamped at the next
    /// elevation only when that actual floor has no structure at this point.
    pub(super) fn draw(
        &self,
        mut out: FacadeOutput<'_>,
        limit: i8,
        include: impl Fn(Point) -> bool,
        open: impl Fn(StoreyPosition) -> bool,
    ) {
        let height = storey_elevation(BuildingKind::Hospital, 1);
        let roof_tint = mix_color(self.kit.style(Role::Roof).color, [0.55, 0.54, 0.51], 0.65);
        let trim = mix_color(self.kit.style(Role::Wall).accent, [0.68, 0.69, 0.67], 0.60);
        let soffit = color([0.60, 0.61, 0.57], 0.84);
        let frontages = self.frontages();
        for floor in self
            .stack
            .floors
            .iter()
            .filter(|f| f.level >= 0 && f.level < limit)
        {
            let layer = Layer::new(self.stack, floor);
            let y = FLOOR + storey_elevation(BuildingKind::Hospital, floor.level);
            let index = floor.level as u8;
            for c in floor.cells.iter().filter(|c| include(c.point)) {
                let p = c.point;
                let base = ground(p) - self.origin + Vec3::Y * y;
                let roof = layer.roof(c, self.lift.contains(&p));
                if roof {
                    out.at(index + 1).surface_top(
                        base + Vec3::Y * height,
                        Vec2::ONE,
                        roof_tint,
                        Surface::Felt,
                    );
                }
                if layer.soffit(c) {
                    let at = |x, z| base + Vec3::new(x, -0.14, z);
                    out.at(index).surface_face(
                        [at(-0.5, -0.5), at(0.5, -0.5), at(0.5, 0.5), at(-0.5, 0.5)],
                        soffit,
                        Surface::Concrete,
                    );
                }
                for (side, normal) in SIDES.into_iter().enumerate() {
                    let Some(role) = layer.face(c, normal, self.facade.door, self.facade.cadence)
                    else {
                        continue;
                    };
                    let face = FacadeFace {
                        base,
                        rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                    };
                    if floor.level == 0 {
                        face.wall_finish(out.at(0), -FLOOR, 0., trim, Surface::Concrete);
                    }
                    let opened = matches!(role, FaceUse::PublicDoor | FaceUse::ReceivingDoor)
                        && open(StoreyPosition {
                            point: p,
                            level: floor.level,
                        });
                    let frontage = frontages.get(&(p, side)).copied().unwrap_or_default();
                    self.bay(
                        out.at(index),
                        &face,
                        StoreyPosition {
                            point: p,
                            level: floor.level,
                        },
                        role,
                        opened,
                        frontage,
                    );
                    if roof {
                        // A shallow metal coping has an actual top edge in the
                        // cutaway and remains part of this local roof's bounds.
                        let batch = out.at(index + 1);
                        let center = base + face.rotation * Vec3::new(0., height + 0.065, -0.462);
                        batch.oriented_box(center, Vec3::new(1., 0.13, 0.076), face.rotation, trim);
                    }
                }
            }
        }
    }

    fn bay(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        at: StoreyPosition,
        role: FaceUse,
        open: bool,
        frontage: Frontage,
    ) {
        let height = storey_elevation(BuildingKind::Hospital, 1);
        let (wall, material) = if frontage.service {
            (color([0.52, 0.53, 0.52], 1.), Surface::Brick)
        } else {
            (
                mix_color(self.facade.skin, [0.81, 0.79, 0.72], 0.65),
                Surface::Concrete,
            )
        };
        let plinth = mix_color(self.facade.skin, [0.60, 0.62, 0.58], 0.7);
        let frame = mix_color(self.kit.style(Role::Door).accent, [0.38, 0.42, 0.41], 0.65);
        let lining = inside_face(face);
        let aperture = window_opening(height);
        if at.level == 0 {
            if frontage.jamb {
                wall_face(batch, &lining, role, wall, material);
                if role == FaceUse::Window {
                    aperture.fit(
                        batch,
                        &lining,
                        at.point,
                        self.lod,
                        frame,
                        self.facade.glazing,
                    );
                }
            } else {
                // A tall reverse face across the entire near wing triggers a
                // building-wide foreground cut when it crosses the actor ray.
                lining.wall_finish(batch, 0., 0.30, wall, material);
            }
        }
        match role {
            FaceUse::PublicDoor | FaceUse::ReceivingDoor => {
                face.wall_finish(batch, 2.30, height, wall, material);
                self.door(batch, face, role, open, frame);
                return;
            }
            FaceUse::Window => {
                aperture.wall(batch, face, 0., height, wall, material);
                aperture.fit(batch, face, at.point, self.lod, frame, self.facade.glazing);
            }
            FaceUse::Wall => face.wall_finish(batch, 0., height, wall, material),
        }
        if self.lod != Lod::Far {
            face.panel(
                batch,
                Vec3::new(0., 0.205, -0.501),
                Vec2::new(1., 0.41),
                plinth,
            );
            face.panel(
                batch,
                Vec3::new(0., height - 0.10, -0.502),
                Vec2::new(1., 0.15),
                frame,
            );
        }
    }

    fn door(&self, batch: &mut Batch, face: &FacadeFace, role: FaceUse, open: bool, frame: Tint) {
        let block = |batch: &mut Batch, x, y, z, w, h, d, tint| {
            batch.oriented_box(
                face.base + face.rotation * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                face.rotation,
                tint,
            )
        };
        for x in [-0.467, 0.467] {
            block(batch, x, 1.14, -0.45, 0.066, 2.28, 0.14, frame);
        }
        block(batch, 0., 2.24, -0.45, 0.90, 0.12, 0.14, frame);
        let rotation = if open {
            face.rotation * Quat::from_rotation_y(-FRAC_PI_2)
        } else {
            face.rotation
        };
        let hinge = face.base + face.rotation * Vec3::new(-0.433, 0., -0.435);
        let leaf = |batch: &mut Batch, x, y, z, w, h, d, tint| {
            batch.oriented_box(
                hinge + rotation * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                rotation,
                tint,
            )
        };
        let panel = mix_color(self.kit.style(Role::Door).color, [0.54, 0.58, 0.55], 0.68);
        if role == FaceUse::ReceivingDoor {
            leaf(batch, 0.43, 1.08, 0., 0.86, 2.16, 0.065, panel);
            leaf(batch, 0.43, 0.19, -0.04, 0.78, 0.32, 0.02, frame);
        } else {
            leaf(batch, 0.43, 0.39, 0., 0.86, 0.78, 0.065, panel);
            for x in [0.04, 0.82] {
                leaf(batch, x, 1.47, 0., 0.08, 1.38, 0.065, frame);
            }
            leaf(batch, 0.43, 2.12, 0., 0.72, 0.08, 0.065, frame);
            let glass = |x, y| hinge + rotation * Vec3::new(x, y, 0.);
            let [a, b, c, d] = [
                glass(0.78, 0.78),
                glass(0.08, 0.78),
                glass(0.08, 2.08),
                glass(0.78, 2.08),
            ];
            for pane in [[a, b, c, d], [d, c, b, a]] {
                batch.surface_face(pane, self.facade.glazing, Surface::Glass);
            }
        }
        if self.lod != Lod::Far {
            leaf(batch, 0.73, 1.02, -0.066, 0.17, 0.035, 0.055, frame);
        }
    }
    pub(super) fn ground_cutaway(
        &self,
        mesh: &mut Batch,
        grade: &FloorPlan,
        point: Point,
        open: bool,
    ) {
        let kit = self.kit;
        let base = ground(point) - self.origin + Vec3::Y * FLOOR;
        let outer =
            SIDES.map(|(dx, dy)| grade.cell(Point::new(point.x + dx, point.y + dy)).is_none());
        tile_foundation(mesh, base, outer, color(kit.style(Role::Floor).color, 0.74));
        match grade.cell(point) {
            Some(FloorCellKind::Wall) => {
                cutaway_partition(mesh, grade, point, base, outer, self.facade);
            }
            Some(FloorCellKind::Door) => {
                if let Some(side) = outer.iter().position(|v| *v) {
                    let layer = Layer::new(self.stack, grade);
                    let cell = FloorCell {
                        point,
                        kind: FloorCellKind::Door,
                    };
                    if let Some(role @ (FaceUse::PublicDoor | FaceUse::ReceivingDoor)) =
                        layer.face(&cell, SIDES[side], self.facade.door, self.facade.cadence)
                    {
                        let face = FacadeFace {
                            base,
                            rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                        };
                        // The far leaf remains legible from inside; the near leaf cuts down.
                        let inside = mesh.exterior_details.entry((side + 2) % 4).or_default();
                        let frame =
                            mix_color(kit.style(Role::Door).accent, [0.38, 0.42, 0.41], 0.65);
                        inside_wall(inside, &inside_face(&face), role);
                        self.door(inside, &face, role, open, frame);

                        // Only the far entrance retains these two adjoining wall bays.
                        // Use the signed floor so a courtyard gap cannot become a return.
                        let (dx, dy) = SIDES[side];
                        for step in [-1, 1] {
                            let p = Point::new(point.x + dy * step, point.y - dx * step);
                            if grade.cell(p) != Some(FloorCellKind::Wall) {
                                continue;
                            }
                            let cell = FloorCell {
                                point: p,
                                kind: FloorCellKind::Wall,
                            };
                            if let Some(bay) =
                                layer.face(&cell, (dx, dy), self.facade.door, self.facade.cadence)
                            {
                                let adjoining = FacadeFace {
                                    base: ground(p) - self.origin + Vec3::Y * FLOOR,
                                    rotation: face.rotation,
                                };
                                inside_wall(inside, &inside_face(&adjoining), bay);
                            }
                        }
                    }
                }
                Entry {
                    base,
                    facing: outer
                        .iter()
                        .position(|&x| x)
                        .unwrap_or_else(|| partition_door_face(grade, point)),
                    exterior: outer.contains(&true),
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open,
                }
                .draw(mesh, 0.78, self.lod)
            }
            _ => {}
        }
    }
}

fn inside_face(face: &FacadeFace) -> FacadeFace {
    // The outer finish lies at -0.50 m and the inner face of the door jamb at -0.38 m.
    FacadeFace {
        base: face.base + face.rotation * Vec3::new(0., 0., -0.88),
        rotation: face.rotation * Quat::from_rotation_y(std::f32::consts::PI),
    }
}

fn window_opening(height: f32) -> Opening {
    Opening::new(Sash::Steel, 0.78, 1.18, (height - 0.1) * 0.62)
}

fn inside_wall(batch: &mut Batch, face: &FacadeFace, role: FaceUse) {
    wall_face(
        batch,
        face,
        role,
        color([0.84, 0.82, 0.75], 1.),
        Surface::ClinicalPlaster,
    );
}

fn wall_face(batch: &mut Batch, face: &FacadeFace, role: FaceUse, tint: Tint, material: Surface) {
    let height = storey_elevation(BuildingKind::Hospital, 1);
    match role {
        FaceUse::Wall => face.wall_finish(batch, 0., height, tint, material),
        FaceUse::PublicDoor | FaceUse::ReceivingDoor => {
            face.wall_finish(batch, 2.30, height, tint, material)
        }
        FaceUse::Window => window_opening(height).wall(batch, face, 0., height, tint, material),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, RegionalWorld};

    #[test]
    fn back_of_wall_meets_the_jamb_and_leaves_the_portal_and_window_open() {
        let height = storey_elevation(BuildingKind::Hospital, 1);
        let aperture = window_opening(height);
        for side in 0..4 {
            let face = FacadeFace {
                base: Vec3::new(3., 1., -7.),
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
            };
            for (role, expected_area) in [
                (FaceUse::Wall, height),
                (FaceUse::ReceivingDoor, height - 2.30),
                (FaceUse::PublicDoor, height - 2.30),
                (FaceUse::Window, height - aperture.width * aperture.height),
            ] {
                let mut mesh = Batch::default();
                inside_wall(&mut mesh, &inside_face(&face), role);
                let mut area = 0.;
                for quad in mesh.positions.chunks_exact(4) {
                    let local: Vec<_> = quad
                        .iter()
                        .map(|v| face.rotation.inverse() * (Vec3::from_array(*v) - face.base))
                        .collect();
                    assert!(local.iter().all(|p| (p.z + 0.38).abs() < 0.0001));
                    let normal = (local[1] - local[0]).cross(local[3] - local[0]);
                    assert!(normal.z > 0.);
                    area += normal.z;
                    match role {
                        FaceUse::PublicDoor | FaceUse::ReceivingDoor => {
                            assert!(local.iter().all(|p| p.y > 2.2999))
                        }
                        FaceUse::Window => assert!(
                            local
                                .iter()
                                .all(|p| p.y < aperture.center - aperture.height / 2. + 0.0001)
                                || local
                                    .iter()
                                    .all(|p| p.y > aperture.center + aperture.height / 2. - 0.0001)
                                || local.iter().all(|p| p.x > aperture.width / 2. - 0.0001)
                                || local.iter().all(|p| p.x < -aperture.width / 2. + 0.0001)
                        ),
                        FaceUse::Wall => {}
                    }
                }
                assert!((area - expected_area).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn actual_exterior_doors_and_glazing_follow_each_floor() {
        let region =
            RegionalWorld::with_version(42, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION).unwrap();
        let campus = &region.medical_campuses()[0];
        let plan = campus.building();
        let stack = plan.resolved_storeys.as_ref().unwrap();
        let kit = Kit::builtin("survey").unwrap();
        let facade = RegionalFacade::new(
            plan,
            &plan.tiles.iter().copied().collect(),
            kit.style(Role::Wall),
            kit.style(Role::Door),
            42,
        )
        .unwrap();
        let shell = Shell {
            stack,
            lift: &[],
            facade: &facade,
            kit: &kit,
            origin: ground(plan.door),
            lod: Lod::Near,
        };
        let frontages = shell.frontages();
        let cadence = worldgen::windows::window_cadence(42, plan.door);
        let mut doors = Vec::new();
        let mut windows = [0; 4];
        let mut terraces = 0;
        for floor in &stack.floors {
            let layer = Layer::new(stack, floor);
            for cell in &floor.cells {
                if layer.roof(cell, false) && floor.level + 1 < i8::try_from(plan.storeys).unwrap()
                {
                    terraces += 1;
                }
                for (i, normal) in SIDES.into_iter().enumerate() {
                    match layer.face(cell, normal, plan.door, cadence) {
                        Some(FaceUse::ReceivingDoor | FaceUse::PublicDoor) => {
                            assert_eq!(floor.level, 0);
                            let exterior =
                                Point::new(cell.point.x + normal.0, cell.point.y + normal.1);
                            assert!(floor.cell(exterior).is_none());
                            let approach = campus
                                .approaches
                                .iter()
                                .find(|a| a.door == cell.point)
                                .unwrap();
                            assert_eq!(
                                approach.receiving,
                                layer.face(cell, normal, plan.door, cadence)
                                    == Some(FaceUse::ReceivingDoor)
                            );
                            let front = frontages[&(cell.point, i)];
                            assert_eq!(front.service, approach.receiving);
                            assert!(front.jamb);
                            let (dx, dy) = normal;
                            for step in [-2, -1, 1, 2] {
                                let p =
                                    Point::new(cell.point.x + dy * step, cell.point.y - dx * step);
                                let beside = frontages[&(p, i)];
                                assert_eq!(beside.service, approach.receiving);
                                assert!(beside.jamb);
                            }
                            let mut section = Batch::default();
                            shell.ground_cutaway(&mut section, floor, cell.point, false);
                            assert!(section.positions.iter().all(|v| v[1] < FLOOR + 0.9));
                            assert_eq!(section.exterior_details.len(), 1);
                            let inside = &section.exterior_details[&((i + 2) % 4)];
                            assert!(inside.positions.iter().any(|v| v[1] > FLOOR + 2.3));
                            doors.push(cell.point);
                        }
                        Some(FaceUse::Window) => {
                            let tangent = if normal.0 == 0 {
                                cell.point.x - plan.door.x
                            } else {
                                cell.point.y - plan.door.y
                            };
                            assert_eq!(tangent.rem_euclid(cadence), 0);
                            windows[i] += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        doors.sort_unstable();
        let mut expected: Vec<_> = campus.approaches.iter().map(|a| a.door).collect();
        expected.sort_unstable();
        assert_eq!(doors, expected);
        assert!(windows.iter().all(|n| *n > 0));
        assert!(terraces > 1000);
    }

    #[test]
    fn regrown_storey_has_a_soffit_above_the_lower_terrace() {
        let region =
            RegionalWorld::with_version(42, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION).unwrap();
        let plan = region.medical_campuses()[0].building();
        let kit = Kit::builtin("survey").unwrap();
        let footprint = plan.tiles.iter().copied().collect();
        let facade = RegionalFacade::new(
            plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            42,
        )
        .unwrap();
        let p = Point::new(7, 11);
        let hall = Point::new(8, 11);
        let cell = FloorCell {
            point: p,
            kind: FloorCellKind::Room(RoomKind::Nursing),
        };
        let make = |level, kind: Option<FloorCellKind>| {
            let mut cells = Vec::new();
            if let Some(kind) = kind {
                cells.push(FloorCell { point: p, kind });
            }
            cells.push(FloorCell {
                point: hall,
                kind: FloorCellKind::Room(RoomKind::Circulation),
            });
            FloorPlan {
                level,
                cells,
                props: vec![],
                edges: vec![],
            }
        };
        let stack = BuildingStoreys {
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
            id: plan.id,
            floors: vec![
                make(0, Some(cell.kind)),
                make(1, None),
                make(2, Some(cell.kind)),
            ],
            stairs: vec![],
        };
        let shell = Shell {
            stack: &stack,
            lift: &[],
            facade: &facade,
            kit: &kit,
            origin: ground(p),
            lod: Lod::Far,
        };
        assert!(Layer::new(&stack, &stack.floors[0]).roof(&cell, false));
        assert!(Layer::new(&stack, &stack.floors[2]).soffit(&cell));
        let mut exterior = ExteriorLevels::new(3);
        shell.draw(
            FacadeOutput::Levels(&mut exterior),
            3,
            |point| point == p,
            |_| false,
        );
        let h = storey_elevation(BuildingKind::Hospital, 1);
        let elevations = |batch: &Batch| batch.positions.iter().map(|v| v[1]).collect::<Vec<_>>();
        let gap = elevations(exterior.at(1));
        assert!(gap.contains(&(FLOOR + h)));
        assert!(gap.iter().all(|y| *y < FLOOR + h + 0.14));
        assert!(
            elevations(exterior.at(2))
                .iter()
                .any(|y| (*y - (FLOOR + 2. * h - 0.14)).abs() < 0.001)
        );
        assert!(
            elevations(exterior.at(3))
                .iter()
                .any(|y| (*y - (FLOOR + 3. * h)).abs() < 0.001)
        );
        let mut section = Batch::default();
        shell.draw(
            FacadeOutput::Whole(&mut section),
            1,
            |point| point == p,
            |_| false,
        );
        assert!(elevations(&section).iter().all(|y| *y < FLOOR + h + 0.14));
        let continuous = BuildingStoreys {
            floors: vec![
                make(0, Some(cell.kind)),
                make(1, Some(FloorCellKind::Opening)),
                make(2, Some(cell.kind)),
            ],
            ..stack
        };
        assert!(!Layer::new(&continuous, &continuous.floors[0]).roof(&cell, false));
        assert!(!Layer::new(&continuous, &continuous.floors[2]).soffit(&cell));
        let shaft = BuildingStoreys {
            floors: (0..3)
                .map(|level| make(level, Some(FloorCellKind::Opening)))
                .collect(),
            ..continuous
        };
        for (level, floor) in shaft.floors.iter().enumerate() {
            let opening = floor.cells.iter().find(|cell| cell.point == p).unwrap();
            let layer = Layer::new(&shaft, floor);
            assert!(!layer.roof(opening, false));
            assert_eq!(layer.roof(opening, true), level == 2);
        }
    }
}
