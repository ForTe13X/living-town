//! Compact metalshop equipment, with metric pivots measured from the signed front cell.
use super::*;
use sandbox_world::{
    inhabitants::{Activity, Resident},
    stock::{ItemKind, Process},
};
use worldgen::{
    furnishing::InteriorUse,
    regional::{FactoryMachine, FactoryMachineKind},
};

#[derive(Clone, Copy)]
pub(super) enum Station {
    Cutoff,
    Turning,
    Inspection,
}

impl Station {
    pub(super) fn for_kind(kind: FactoryMachineKind) -> Option<Self> {
        match kind {
            FactoryMachineKind::MetalCutoff => Some(Self::Cutoff),
            FactoryMachineKind::TurningCenter => Some(Self::Turning),
            FactoryMachineKind::InspectionBench => Some(Self::Inspection),
            _ => None,
        }
    }

    fn item(self) -> ItemKind {
        let process = match self {
            Self::Cutoff => Process::CutSteel,
            Self::Turning => Process::TurnSleeve,
            Self::Inspection => Process::InspectSleeve,
        };
        process.goods().1
    }

    pub(super) fn operator(self, machine: FactoryMachine, person: &Resident) -> bool {
        person.activity == Activity::Working
            && person.at.level == 0
            && person.at.point == machine.operator
            && person.carrying == Some(self.item())
    }

    pub(super) fn pose(self, index: usize, seconds: f32) -> Transform {
        let cycle = (1. - (seconds * 1.29).cos()) * 0.5;
        match (self, index) {
            (Self::Cutoff, 0) => Transform::from_xyz(0.34, 0.735, 1.08)
                .with_rotation(Quat::from_rotation_x(0.38 - cycle * 0.48)),
            (Self::Cutoff, _) => Transform::from_xyz(0.23, 0.7523, 0.361)
                .with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(0.46, 0.88, 0.46)),
            (Self::Turning, 0) => Transform::from_xyz(-0.39, 1.245, 0.61)
                .with_rotation(Quat::from_rotation_x(seconds * 5.8)),
            (Self::Turning, _) => Transform::from_xyz(-0.31, 1.245, 0.61)
                .with_rotation(
                    Quat::from_rotation_x(seconds * 5.8)
                        * Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
                )
                .with_scale(Vec3::splat(0.40)),
            (Self::Inspection, 0) => Transform::from_xyz(-0.17, 1.13675 - cycle * 0.030, 0.055),
            (Self::Inspection, _) => {
                // The probe lands on the top annulus, offset from its open bore.
                Transform::from_xyz(-0.218, 0.902, 0.055).with_scale(Vec3::splat(0.25))
            }
        }
    }
}

/// The operator owns one parcel. It appears on the machine during the operation
/// and returns to their hands when they step away from the signed contact.
pub(super) fn operating(world: &Sandbox, person: &Resident) -> bool {
    if person.interior_use != InteriorUse::Metalworking || person.activity != Activity::Working {
        return false;
    }
    world
        .industrial_site_at(person.at.point)
        .is_some_and(|site| {
            site.machines().any(|machine| {
                Station::for_kind(machine.kind)
                    .is_some_and(|station| station.operator(machine, person))
            })
        })
}

#[derive(Default)]
pub(super) struct Models {
    cutoff: [Handle<WorldAsset>; 2],
    turning: [Handle<WorldAsset>; 2],
    inspection: [Handle<WorldAsset>; 2],
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let pair = |body: &str, head: &str| {
            [body, head].map(|name| {
                server.load(
                    GltfAssetLabel::Scene(0).from_asset(format!("kits/models/metal168-{name}.glb")),
                )
            })
        };
        Self {
            cutoff: pair("cutoff", "bow"),
            turning: pair("turning", "spindle"),
            inspection: pair("inspection", "gauge"),
        }
    }

    pub(super) fn spawn(
        &self,
        station: Station,
        machine: FactoryMachine,
        root: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
    ) -> Vec<Entity> {
        let [shell, moving] = match station {
            Station::Cutoff => &self.cutoff,
            Station::Turning => &self.turning,
            Station::Inspection => &self.inspection,
        };
        woodworks::attach(
            commands,
            meshes,
            &assets.material,
            root,
            shell,
            industry::machine_fallback(machine),
        );
        let head = commands
            .spawn((
                WorldAssetRoot(moving.clone()),
                station.pose(0, 0.),
                ChildOf(root),
            ))
            .id();
        let mut stock = Batch::default();
        stock_shape(&mut stock, station.item());
        let workpiece = commands
            .spawn((
                Mesh3d(meshes.add(stock.into_mesh())),
                MeshMaterial3d(assets.material.clone()),
                station.pose(1, 0.),
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        vec![head, workpiece]
    }
}

/// Local origin is always the point of support. The same blank, stock, sleeve
/// and bore silhouettes therefore work on a rack, in a resident's hand and in a jig.
pub(super) fn stock_shape(mesh: &mut Batch, item: ItemKind) {
    use ItemKind::*;
    let stock = item == SteelStock;
    let raw = stock || item == SteelBlank;
    let rows: &[(f32, f32)] = match item {
        SteelStock => &[(0., 0.), (0., 0.105), (0.92, 0.105), (0.92, 0.)],
        SteelBlank => &[
            (0., 0.),
            (0., 0.255),
            (0.19, 0.255),
            (0.20, 0.248),
            (0.20, 0.),
        ],
        TurnedSleeve | BearingSleeve => &[
            (0., 0.16),
            (0., 0.266),
            (0.02, 0.285),
            (0.25, 0.285),
            (0.25, 0.26),
            (0.34, 0.26),
            (0.355, 0.245),
            (0.355, 0.155),
            (0.339, 0.142),
            (0.018, 0.142),
            (0., 0.16),
        ],
        _ => unreachable!("metal stock profile"),
    };
    let point = |(y, r): (f32, f32), i: usize| {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / 16.).sin_cos();
        if stock {
            Vec3::new(y - 0.46, 0.105 - cos * r, sin * r)
        } else {
            Vec3::new(cos * r, y, sin * r)
        }
    };
    for (band, pair) in rows.windows(2).enumerate() {
        for i in 0..16 {
            let rgb = if raw && band == 1 {
                [0.25, 0.30, 0.31]
            } else if item == BearingSleeve && band == 4 && i < 4 {
                [0.19, 0.48, 0.48]
            } else if !raw && band >= 7 {
                [0.27, 0.33, 0.34]
            } else {
                [0.65, 0.70, 0.71]
            };
            let mut face = [
                point(pair[0], i),
                point(pair[1], i),
                point(pair[1], i + 1),
                point(pair[0], i + 1),
            ];
            if pair[1].1 == 0. {
                face.rotate_right(1);
            }
            mesh.face(face, color(rgb, 1.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_metal_stock_states_have_supported_geometry_and_open_sleeve_bores() {
        for item in [
            ItemKind::SteelStock,
            ItemKind::SteelBlank,
            ItemKind::TurnedSleeve,
            ItemKind::BearingSleeve,
        ] {
            let mut mesh = Batch::default();
            stock_shape(&mut mesh, item);
            let points: Vec<_> = mesh
                .positions
                .iter()
                .copied()
                .map(Vec3::from_array)
                .collect();
            let bottom = points.iter().map(|p| p.y).reduce(f32::min).unwrap();
            assert!(bottom.abs() < 1e-5, "{item:?} must rest on the support");
            if matches!(item, ItemKind::TurnedSleeve | ItemKind::BearingSleeve) {
                assert!(
                    points.iter().all(|p| p.x.hypot(p.z) >= 0.1419),
                    "{item:?} has a blocked bore"
                );
            } else if item == ItemKind::SteelBlank {
                assert!(
                    points.iter().any(|p| p.x == 0. && p.z == 0.),
                    "blank must have a solid cut face"
                );
            }
            assert!(mesh.normals.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn measuring_probe_contacts_the_finished_annulus() {
        let station = Station::Inspection;
        let bottom_of_stroke = std::f32::consts::PI / 1.29;
        let probe = station
            .pose(0, bottom_of_stroke)
            .transform_point(Vec3::new(0., -0.116, 0.));
        let part = station.pose(1, bottom_of_stroke);
        let local = part.compute_affine().inverse().transform_point3(probe);
        assert!((local.y - 0.355).abs() < 1e-4);
        assert!((0.155..0.245).contains(&local.x.hypot(local.z)));
    }

    #[test]
    fn operated_stock_stays_on_each_machine_pad() {
        for station in [Station::Cutoff, Station::Turning, Station::Inspection] {
            let mut stock = Batch::default();
            stock_shape(&mut stock, station.item());
            for time in [0., 0.95, 2.435, 4.] {
                let pose = station.pose(1, time);
                let (right, back) = match station {
                    Station::Cutoff => (1.5, 1.5),
                    Station::Turning => (1.5, 2.5),
                    Station::Inspection => (0.5, 1.5),
                };
                for &point in &stock.positions {
                    let p = pose.transform_point(Vec3::from_array(point));
                    assert!(
                        (-1.5..right).contains(&p.x) && (-0.5..back).contains(&p.z) && p.y >= 0.
                    );
                }
            }
        }
    }
}
