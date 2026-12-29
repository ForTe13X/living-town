//! Entry architecture and furniture built from the same district commission.
//! Exposed joinery follows the [V&A account of Arts and Crafts homes](https://www.vam.ac.uk/articles/arts-and-crafts-design-for-the-home).
//! Stepped display cases draw on the [High Museum's Skyscraper Bookcase](https://high.org/collection/skyscraper-bookcase/).
//! Cantilevers follow the [Bauhaus Dessau collection's tubular furniture](https://bauhaus-dessau.de/en/events/out-of-the-display-case-september/).
use super::*;
use worldgen::design::DesignSchool;

struct Joinery<'a> {
    mesh: &'a mut Batch,
    origin: Vec3,
    rotation: Quat,
    size: Vec3,
}

impl Joinery<'_> {
    fn panel(&mut self, at: [f32; 3], size: [f32; 3], tint: Tint) {
        self.mesh.oriented_box(
            self.origin + self.rotation * (Vec3::from_array(at) * self.size),
            Vec3::from_array(size) * self.size,
            self.rotation,
            tint,
        );
    }
    /// Six faces catch the highlights of a circular steel runner at play scale.
    fn tube(&mut self, from: [f32; 3], to: [f32; 3], radius: f32, tint: Tint) {
        const HEXAGON: [(f32, f32); 6] = [
            (1.0, 0.0),
            (0.5, 0.8660254),
            (-0.5, 0.8660254),
            (-1.0, 0.0),
            (-0.5, -0.8660254),
            (0.5, -0.8660254),
        ];
        let a = Vec3::from_array(from) * self.size;
        let b = Vec3::from_array(to) * self.size;
        let frame = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
        let radius = radius * self.size.min_element();
        let ring = HEXAGON.map(|(x, z)| frame * Vec3::new(x * radius, 0., z * radius));
        for i in 0..6 {
            let j = (i + 1) % 6;
            self.mesh.face(
                [a + ring[i], b + ring[i], b + ring[j], a + ring[j]]
                    .map(|p| self.origin + self.rotation * p),
                tint,
            );
        }
    }
    fn brace(&mut self, from: [f32; 3], to: [f32; 3], width: f32, tint: Tint) {
        let a = Vec3::from_array(from) * self.size;
        let b = Vec3::from_array(to) * self.size;
        let axis = b - a;
        self.mesh.oriented_box(
            self.origin + self.rotation * ((a + b) * 0.5),
            Vec3::new(width * self.size.x, axis.length(), width * self.size.z),
            self.rotation * Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            tint,
        );
    }
}

pub(crate) fn school(world: &Sandbox, id: Point) -> DesignSchool {
    match world.worldgen() {
        WorldSource::Region(region) => region.design_school_at(id),
        _ => DesignSchool::at(world.seed(), id),
    }
}

fn outer_normal(plan: &BuildingPlan) -> Option<(i32, i32)> {
    SIDES.iter().copied().find(|&(dx, dy)| {
        let outside = Point::new(plan.door.x + dx, plan.door.y + dy);
        let inside = Point::new(plan.door.x - dx, plan.door.y - dy);
        !plan.tiles.contains(&outside) && plan.tiles.contains(&inside)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EntranceHead {
    Original,
    WallMounted,
    LibraryPortico,
    WorkshopHood,
}

// The entrance chunk owns the entire lintel. All projecting work spans
// overhead; the original opening and adjoining traversable tiles stay clear.
pub(super) fn entry(
    mesh: &mut Batch,
    plan: &BuildingPlan,
    origin: Point,
    kit: &Kit,
    school: DesignSchool,
    lod: Lod,
    head: EntranceHead,
) {
    let library_portico = head == EntranceHead::LibraryPortico;
    let Some((dx, dy)) = outer_normal(plan) else {
        return;
    };
    let door = plan.door;
    let face = Quat::from_rotation_y((dx as f32).atan2(dy as f32));
    let toward = Vec3::new(dx as f32, 0., dy as f32);
    let h = match plan.kind {
        BuildingKind::Outpost(_) => kit.style(Role::Wall).size[1] + 0.10,
        BuildingKind::Hotel => 3.07,
        BuildingKind::Civic if library_portico => super::civic::PORTICO_TOP + 0.08,
        BuildingKind::Workshop | BuildingKind::Civic => 2.47,
        _ => 2.17,
    };
    let mut j = Joinery {
        mesh,
        origin: ground(door) - ground(origin)
            + toward
                * if plan.kind == BuildingKind::Hotel {
                    2.75
                } else if library_portico {
                    1.64
                } else {
                    0.51
                }
            + Vec3::Y * FLOOR,
        rotation: face,
        size: Vec3::ONE,
    };
    let wall = kit.style(Role::Wall);
    let door = kit.style(Role::Door);
    let wood = mix_color(door.accent, [0.38, 0.22, 0.12], 0.66);
    let stone = mix_color(wall.color, [0.67, 0.63, 0.55], 0.58);
    let dark = mix_color(wall.accent, [0.12, 0.21, 0.21], 0.67);
    let brass = mix_color(door.accent, [0.87, 0.68, 0.33], 0.68);
    let light = mix_color(wall.color, [0.86, 0.86, 0.77], 0.65);
    let enamel = mix_color(door.color, [0.65, 0.20, 0.13], 0.65);
    // Only a solid flanking wall may receive a projecting jamb or side panel.
    let sides = [-1, 1].map(|side| {
        let p = Point::new(plan.door.x + side * dy, plan.door.y - side * dx);
        (
            side as f32,
            !library_portico
                && plan.kind != BuildingKind::Hotel
                && plan.tiles.contains(&p)
                && !plan.room_tiles.iter().any(|(cell, _)| *cell == p),
        )
    });
    if let Some(venue) = plan.civic_venue() {
        venue_marquee(&mut j, venue, h, lod);
        return;
    }
    if head == EntranceHead::WorkshopHood {
        folded_hood(
            &mut j,
            commercial_entry::WORKSHOP_HOOD,
            lod,
            [dark, color([0.48, 0.52, 0.49], 1.)],
            sides,
        );
        return;
    }
    match school {
        DesignSchool::ArtsAndCrafts if head == EntranceHead::WallMounted => {
            folded_hood(&mut j, h, lod, [wood, dark], sides);
        }
        DesignSchool::ArtsAndCrafts => {
            j.panel([0., h, 0.10], [1.77, 0.145, 0.36], wood);
            for side in [-1., 1.] {
                j.brace(
                    [side * 0.94, h + 0.08, 0.33],
                    [0., h + 0.48, 0.33],
                    0.125,
                    wood,
                );
                let ridge = Vec3::new(0., h + 0.56, 0.);
                let eave = Vec3::new(side * 1.06, h + 0.11, 0.);
                let rise = ridge - eave;
                j.mesh.oriented_box(
                    j.origin + j.rotation * ((ridge + eave) * 0.5 + Vec3::Z * 0.23),
                    Vec3::new(rise.length() + 0.045, 0.105, 0.75),
                    j.rotation * Quat::from_rotation_z(rise.y.atan2(rise.x)),
                    dark,
                );
            }
            if lod != Lod::Far {
                for (sign, _) in sides.into_iter().filter(|(_, wall)| *wall) {
                    j.panel([sign * 0.65, h * 0.51, 0.035], [0.16, h, 0.17], wood);
                    j.brace(
                        [sign * 0.65, h - 0.50, 0.10],
                        [sign * 0.65, h - 0.08, 0.41],
                        0.085,
                        wood,
                    );
                    j.panel([sign * 0.65, h - 0.18, 0.14], [0.085, 0.08, 0.06], brass);
                }
                j.panel([0., h + 0.20, 0.28], [0.13, 0.38, 0.13], wood);
            }
        }
        DesignSchool::ArtDeco => {
            for (width, y, depth) in [
                (2.03, 0., 0.32),
                (1.62, 0.12, 0.29),
                (1.18, 0.24, 0.25),
                (0.68, 0.36, 0.20),
            ] {
                j.panel([0., h + y, 0.075], [width, 0.13, depth], dark);
                j.panel(
                    [0., h + y + 0.051, 0.10],
                    [width + 0.035, 0.032, depth + 0.025],
                    brass,
                );
            }
            for (sign, _) in sides.into_iter().filter(|(_, wall)| *wall) {
                j.panel([sign * 0.68, h * 0.5, 0.04], [0.27, h, 0.15], stone);
                j.panel([sign * 0.68, 0.20, 0.05], [0.37, 0.40, 0.22], dark);
                if lod == Lod::Near {
                    for offset in [-0.07, 0., 0.07] {
                        j.panel(
                            [sign * 0.68 + offset, h * 0.57, 0.133],
                            [0.032, h * 0.81, 0.06],
                            brass,
                        );
                    }
                }
            }
        }
        DesignSchool::Bauhaus => {
            j.panel([0.14, h + 0.04, 0.30], [1.98, 0.122, 0.81], light);
            j.panel([0.14, h - 0.034, 0.55], [1.98, 0.037, 0.27], dark);
            j.panel([-0.36, h + 0.18, 0.026], [0.94, 0.14, 0.144], enamel);
            for (sign, _) in sides.into_iter().filter(|(_, wall)| *wall) {
                j.panel([sign * 0.57, h * 0.50, 0.024], [0.056, h, 0.08], dark);
                if sign < 0. && lod != Lod::Far {
                    j.panel([-0.771, h * 0.48, 0.057], [0.26, h * 0.88, 0.068], enamel);
                    j.panel([-0.72, h * 0.62, 0.094], [0.16, 0.071, 0.023], light);
                }
            }
        }
    }
}

fn folded_hood(
    j: &mut Joinery<'_>,
    height: f32,
    lod: Lod,
    [bracket, sheet]: [Tint; 2],
    supports: [(f32, bool); 2],
) {
    let at = |x, y, z| j.origin + j.rotation * Vec3::new(x, y, z);
    let back = height + 0.134;
    let front = height + 0.038;
    let underside = [
        at(-0.63, front, 0.350),
        at(0.63, front, 0.350),
        at(0.63, back, -0.008),
        at(-0.63, back, -0.008),
    ];
    j.mesh
        .prism(underside, underside.map(|p| p + Vec3::Y * 0.023), sheet);
    j.panel([0., front - 0.008, 0.346], [1.26, 0.034, 0.020], bracket);
    j.panel([0., back + 0.020, 0.009], [1.26, 0.042, 0.035], sheet);
    if lod != Lod::Far {
        for (sign, _) in supports.into_iter().filter(|(_, wall)| *wall) {
            let x = sign * 0.547;
            j.panel([x, height + 0.057, 0.016], [0.039, 0.158, 0.043], bracket);
            j.brace(
                [x, height - 0.012, 0.031],
                [x, front, 0.295],
                0.030,
                bracket,
            );
        }
    }
}

pub(super) fn palette(school: DesignSchool) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match school {
        DesignSchool::ArtsAndCrafts => ([0.75, 0.69, 0.53], [0.32, 0.21, 0.13], [0.47, 0.30, 0.18]),
        DesignSchool::ArtDeco => ([0.72, 0.78, 0.73], [0.82, 0.64, 0.35], [0.24, 0.38, 0.35]),
        DesignSchool::Bauhaus => ([0.85, 0.85, 0.79], [0.67, 0.23, 0.15], [0.28, 0.33, 0.35]),
    }
}

/// Fit the structural palette before building the walls and roof.
pub(super) fn dress_facade(facade: &mut RegionalFacade, school: DesignSchool) {
    let (wall, trim, frame) = palette(school);
    facade.school = Some(school);
    facade.skin = std::array::from_fn(|i| facade.skin[i] * 0.54 + wall[i] * 0.46);
    let paint = |old: Tint, rgb: [f32; 3]| {
        let fresh = color(rgb, 1.);
        std::array::from_fn(|i| old[i] + (fresh[i] - old[i]) * 0.66)
    };
    facade.accent = paint(facade.accent, trim);
    facade.frame = paint(facade.frame, frame);
}
/// Fabricated letters on a street-facing sign. Each horizontal stroke is
/// a single piece of brass or enamel at the same scale as the entrance.
fn venue_marquee(j: &mut Joinery, venue: worldgen::regional::CivicVenue, h: f32, lod: Lod) {
    use worldgen::regional::CivicVenue;
    let cinema = venue == CivicVenue::Cinema;
    let dark = color(
        if cinema {
            [0.38, 0.095, 0.09]
        } else {
            [0.18, 0.25, 0.22]
        },
        1.,
    );
    let metal = color(
        if cinema {
            [0.91, 0.73, 0.48]
        } else {
            [0.76, 0.62, 0.35]
        },
        1.,
    );
    let enamel = color([0.99, 0.90, 0.66], 1.);
    let depth = if cinema { 1.05 } else { 0.38 };
    j.panel([0., h + 0.22, depth / 2.], [4.30, 0.73, depth], dark);
    for y in [h - 0.12, h + 0.56] {
        j.panel([0., y, depth / 2.], [4.45, 0.060, depth + 0.10], metal);
    }
    if lod == Lod::Far {
        return;
    }
    let word = if cinema { "CINEMA" } else { "BANK" };
    let pitch = 0.085;
    for (index, ch) in word.chars().enumerate() {
        let rows = match ch {
            'B' => [30, 17, 17, 30, 17, 17, 30],
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'K' => [17, 18, 20, 24, 20, 18, 17],
            'C' => [14, 17, 16, 16, 16, 17, 14],
            'I' => [31, 4, 4, 4, 4, 4, 31],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            _ => unreachable!(),
        };
        for (row, bits) in rows.into_iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                if bits & (16 >> col) == 0 {
                    col += 1;
                    continue;
                }
                let first = col;
                while col < 5 && bits & (16 >> col) != 0 {
                    col += 1;
                }
                let x = (index as f32 * 6.0 + (first + col) as f32 * 0.5
                    - (word.len() * 6 - 1) as f32 * 0.5)
                    * pitch;
                j.panel(
                    [x, h + 0.22 + (3. - row as f32) * pitch, depth + 0.018],
                    [(col - first) as f32 * pitch, 0.083, 0.028],
                    enamel,
                );
            }
        }
    }
}

/// The frieze follows the existing storefront wall above its glazing.
pub(super) fn street_bay_has_vertical_trim(school: DesignSchool, bay: i32) -> bool {
    let interval = match school {
        DesignSchool::ArtsAndCrafts => 2,
        DesignSchool::ArtDeco => 3,
        DesignSchool::Bauhaus => 5,
    };
    bay.rem_euclid(interval) == 0
}

pub(super) fn street_bay(
    mesh: &mut Batch,
    face: &FacadeFace,
    h: f32,
    bay: i32,
    facade: &RegionalFacade,
    school: DesignSchool,
) {
    let mut j = Joinery {
        mesh,
        origin: face.base,
        rotation: face.rotation,
        size: Vec3::ONE,
    };
    match school {
        DesignSchool::ArtsAndCrafts => {
            j.panel([0., h - 0.094, -0.55], [1., 0.155, 0.10], facade.frame);
            if street_bay_has_vertical_trim(school, bay) {
                j.panel([0., h - 0.22, -0.555], [0.115, 0.36, 0.105], facade.frame);
                j.panel([0., h - 0.24, -0.612], [0.076, 0.069, 0.022], facade.accent);
            }
        }
        DesignSchool::ArtDeco => {
            j.panel([0., h - 0.115, -0.55], [1., 0.19, 0.095], facade.frame);
            j.panel([0., h - 0.07, -0.607], [1., 0.036, 0.036], facade.accent);
            if street_bay_has_vertical_trim(school, bay) {
                for (x, drop) in [(-0.135, 0.27), (0., 0.41), (0.135, 0.27)] {
                    j.panel(
                        [x, h - drop * 0.50, -0.616],
                        [0.067, drop, 0.039],
                        facade.accent,
                    );
                }
            }
        }
        DesignSchool::Bauhaus => {
            j.panel([0., h - 0.075, -0.577], [1., 0.08, 0.166], facade.frame);
            if street_bay_has_vertical_trim(school, bay) {
                j.panel([-0.19, h - 0.24, -0.56], [0.62, 0.22, 0.071], facade.accent);
            }
        }
    }
}

// School-specific silhouettes share the installed fixture's footprint and
// normalised stock deck heights, including the shelf's two usable tiers.
pub(super) fn furniture(
    mesh: &mut Batch,
    at: ModelPlacement,
    style: &Style,
    school: DesignSchool,
) -> bool {
    let role = at.role;
    if !matches!(
        role,
        Role::Chair | Role::Table | Role::Counter | Role::Shelf
    ) {
        return false;
    }
    let mut j = Joinery {
        mesh,
        origin: at.origin,
        rotation: at.rotation,
        size: Vec3::from_array(style.size) * at.scale,
    };
    let body = style.color;
    let accent = style.accent;
    let chair = role == Role::Chair;
    let shelf = role == Role::Shelf;
    let top = if chair {
        0.48
    } else if shelf {
        super::inhabited::stock::SHELF_DECKS[1]
    } else {
        1.0
    };
    let board = match school {
        DesignSchool::ArtsAndCrafts => mix_color(body, [0.58, 0.38, 0.21], 0.50),
        DesignSchool::ArtDeco => mix_color(body, [0.23, 0.33, 0.32], 0.66),
        DesignSchool::Bauhaus => mix_color(body, [0.79, 0.79, 0.70], 0.62),
    };
    let edge = match school {
        DesignSchool::ArtsAndCrafts => mix_color(accent, [0.32, 0.20, 0.13], 0.62),
        DesignSchool::ArtDeco => mix_color(accent, [0.86, 0.70, 0.42], 0.70),
        DesignSchool::Bauhaus => mix_color(accent, [0.26, 0.35, 0.36], 0.65),
    };
    let decks = if shelf {
        super::inhabited::stock::SHELF_DECKS.as_slice()
    } else {
        std::slice::from_ref(&top)
    };
    for &y in decks {
        j.panel([0., y - 0.045, 0.], [0.98, 0.09, 0.94], board);
    }
    match school {
        DesignSchool::ArtsAndCrafts => {
            for x in [-0.405, 0.405] {
                for z in [-0.39, 0.39] {
                    j.panel([x, top * 0.5, z], [0.12, top, 0.125], edge);
                    j.panel([x, top * 0.67, z * 1.17], [0.069, 0.07, 0.038], board);
                }
                j.panel([x, top * 0.33, 0.], [0.10, 0.10, 0.87], edge);
            }
            j.panel([0., top * 0.32, 0.21], [0.88, 0.11, 0.08], edge);
            if chair {
                for x in [-0.39, -0.13, 0.13, 0.39] {
                    j.panel([x, 0.735, 0.39], [0.076, 0.49, 0.076], edge);
                }
                j.panel([0., 0.953, 0.39], [0.91, 0.093, 0.11], board);
            } else {
                for x in [-0.40, 0.40] {
                    j.brace([x, top * 0.52, -0.36], [x, top - 0.08, 0.04], 0.071, edge);
                }
            }
        }
        DesignSchool::ArtDeco => {
            j.panel([0., 0.048, 0.], [0.98, 0.096, 0.93], board);
            j.panel([0., 0.114, 0.], [0.85, 0.045, 0.81], edge);
            for side in [-1., 1.] {
                let (x, width) = if shelf {
                    (side * 0.469, 0.050)
                } else {
                    (side * 0.402, 0.14)
                };
                j.panel([x, (top + 0.11) / 2., 0.], [width, top - 0.11, 0.83], board);
                for delta in [-0.014, 0.014] {
                    j.panel(
                        [x + delta, (top + 0.15) * 0.5, -0.425],
                        [0.026, top - 0.22, 0.032],
                        edge,
                    );
                }
            }
            j.panel([0., top - 0.062, -0.47], [0.98, 0.025, 0.025], edge);
            if chair {
                for (w, y, h) in [(0.83, 0.635, 0.35), (0.66, 0.837, 0.17), (0.41, 0.95, 0.10)] {
                    j.panel([0., y, 0.39], [w, h, 0.10], board);
                }
                j.panel([0., 0.733, 0.33], [0.055, 0.41, 0.018], edge);
            }
        }
        DesignSchool::Bauhaus => {
            let enamel = mix_color(accent, [0.64, 0.24, 0.16], 0.65);
            for x in [-0.419, 0.419] {
                // Continuous runners and a front upright leave the rear free on chairs.
                j.tube([x, 0.034, -0.40], [x, 0.034, 0.44], 0.034, edge);
                j.tube([x, 0.034, -0.40], [x, top - 0.093, -0.40], 0.034, edge);
                j.tube([x, top - 0.093, -0.40], [x, top - 0.093, 0.41], 0.034, edge);
                if !chair {
                    j.tube([x, 0.034, 0.40], [x, top - 0.093, 0.40], 0.034, edge);
                }
            }
            if chair {
                for x in [-0.419, 0.419] {
                    j.tube([x, top - 0.096, 0.40], [x, 0.89, 0.40], 0.034, edge);
                }
                j.panel([0., 0.872, 0.39], [0.92, 0.155, 0.067], enamel);
            } else {
                j.panel(
                    [-0.358, top * 0.56, 0.395],
                    [0.21, top * 0.68, 0.07],
                    enamel,
                );
                j.panel([0., 0.044, 0.39], [0.90, 0.068, 0.065], edge);
            }
        }
    }
    if role == Role::Counter {
        j.panel([0., top * 0.52, 0.04], [0.68, top * 0.69, 0.67], board);
        j.panel([0., top * 0.74, -0.315], [0.31, 0.044, 0.056], edge);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn furniture_silhouettes_stay_inside_the_fixture_and_support_the_same_stock() {
        for kit in ["coastal", "survey"].map(|id| Kit::builtin(id).unwrap()) {
            for role in [Role::Chair, Role::Table, Role::Counter, Role::Shelf] {
                let style = kit.style(role);
                let size = Vec3::from_array(style.size);
                let at = ModelPlacement {
                    role,
                    rotation: Quat::IDENTITY,
                    origin: Vec3::ZERO,
                    scale: 1.,
                };
                let meshes = DesignSchool::ALL.map(|school| {
                    let mut mesh = Batch::default();
                    assert!(furniture(&mut mesh, at, style, school));
                    for p in mesh
                        .positions
                        .iter()
                        .copied()
                        .map(|p| Vec3::from_array(p) / size)
                    {
                        assert!(
                            p.is_finite()
                                && p.x.abs() <= 0.501
                                && p.z.abs() <= 0.501
                                && (-0.001..=1.001).contains(&p.y),
                            "{school:?} {role:?} {p:?}"
                        );
                    }
                    if role != Role::Chair {
                        let decks = if role == Role::Shelf {
                            super::super::inhabited::stock::SHELF_DECKS.as_slice()
                        } else {
                            &[1.]
                        };
                        for deck in decks {
                            assert!(mesh.positions.chunks_exact(4).any(|face| {
                                face.iter().all(|p| (p[1] / size.y - deck).abs() < 0.0001)
                                    && (face[0][0] - face[2][0]).abs() > size.x * 0.8
                            }));
                        }
                    }
                    mesh
                });
                for i in 0..3 {
                    assert_ne!(meshes[i].positions, meshes[(i + 1) % 3].positions);
                    assert_ne!(meshes[i].colors, meshes[(i + 1) % 3].colors);
                }
            }
        }
    }
    #[test]
    fn folded_hood_sheds_water_and_its_brackets_stay_on_the_jambs() {
        let mut mesh = Batch::default();
        let mut joinery = Joinery {
            mesh: &mut mesh,
            origin: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            size: Vec3::ONE,
        };
        let head = 2.47;
        folded_hood(
            &mut joinery,
            head,
            Lod::Near,
            [[1.; 4]; 2],
            [(-1., true), (1., true)],
        );
        assert!(mesh.normals[0][1] > 0.9);
        assert!(mesh.positions[0][1] < mesh.positions[3][1]);
        for [x, y, z] in mesh.positions {
            assert!(z <= 0.36);
            assert!(y >= head || x.abs() > 0.49);
        }
    }

    #[test]
    fn every_entrance_direction_leaves_a_clear_opening_at_all_lods() {
        let world = Sandbox::new(70153);
        let id = world.first_outpost();
        let mut plan = world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        let door = Point::new(-48, 72);
        plan.door = door;
        plan.id = door;
        for (dx, dy) in SIDES {
            plan.tiles = (-2..=2)
                .flat_map(|side| {
                    (0..=3).map(move |back| {
                        Point::new(
                            door.x + side * dy - back * dx,
                            door.y - side * dx - back * dy,
                        )
                    })
                })
                .collect();
            plan.room_tiles = vec![(door, RoomKind::Circulation)];
            assert_eq!(outer_normal(&plan), Some((dx, dy)));
            for kit in ["coastal", "survey"].map(|id| Kit::builtin(id).unwrap()) {
                for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                    let meshes = DesignSchool::ALL.map(|school| {
                        let mut m = Batch::default();
                        entry(
                            &mut m,
                            &plan,
                            door,
                            &kit,
                            school,
                            lod,
                            EntranceHead::Original,
                        );
                        assert!(!m.positions.is_empty());
                        for face in m.positions.chunks_exact(4) {
                            let mut low = f32::INFINITY;
                            let mut left = f32::INFINITY;
                            let mut right = f32::NEG_INFINITY;
                            for &[x, y, z] in face {
                                low = low.min(y);
                                let side = x * dy as f32 - z * dx as f32;
                                left = left.min(side);
                                right = right.max(side);
                            }
                            assert!(
                                low >= kit.style(Role::Wall).size[1] - 0.05
                                    || left > 0.44
                                    || right < -0.44,
                                "{school:?} {low} {left} {right}"
                            );
                        }
                        m
                    });
                    for i in 0..3 {
                        assert_ne!(meshes[i].positions, meshes[(i + 1) % 3].positions);
                    }
                }
            }
        }
    }
}
