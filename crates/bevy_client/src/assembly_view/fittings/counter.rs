//! A floor supplies an installation and its working side. The same body
//! transform locates its loose stock, mounted loads and the cook's hands.
use super::*;
use crate::assembly_view::ViewAssets;
use models::PadKind;
use std::f32::consts::FRAC_PI_2;
use worldgen::furnishing::kitchen::KitchenCounter;

#[derive(Clone)]
pub(in crate::assembly_view) struct Cabinet {
    body: Fitted,
    hob: Option<Fitted>,
    drinks: Option<Fitted>,
}

impl Cabinet {
    pub(in crate::assembly_view) fn new(bank: KitchenCounter) -> Self {
        let p = bank.side.at.point;
        let q = bank.side.approach;
        let front = run::delta(p, q);
        let body = Self::case(Vec3::ZERO, front, bank.cold);
        Self {
            hob: bank
                .hob
                .then(|| Self::appliance(&body, PadKind::Cooktop, Model::Cooktop)),
            drinks: bank
                .breakfast
                .then(|| Self::appliance(&body, PadKind::Refreshments, Model::Refreshments)),
            body,
        }
    }

    pub(in crate::assembly_view) fn case(origin: Vec3, front: Vec3, cold: bool) -> Fitted {
        let case = if cold {
            Model::ColdDrawer
        } else {
            Model::Cupboard
        };
        Fitted {
            frame: Frame {
                origin,
                rot: Quat::from_rotation_y(front.x.atan2(front.z)),
            },
            scale: Vec3::ONE,
            model: library().pieces[&case].clone(),
        }
    }

    fn appliance(body: &Fitted, slot: PadKind, name: Model) -> Fitted {
        let pad = body.support(slot).expect("counter socket");
        Fitted {
            frame: body.on_pad(pad),
            scale: body.scale,
            model: library().pieces[&name].clone(),
        }
    }

    /// The stock container uses the original prop's facing. Transform
    /// the unoccupied part of the stone back into that frame. A full
    /// worktop leaves its inventory inside the closed cabinet.
    pub(in crate::assembly_view) fn stock(&self, facing: u8) -> Option<(Vec3, Vec2)> {
        let inverse = Quat::from_rotation_y(FRAC_PI_2 * f32::from(facing));
        let (origin, size) = match (self.hob.is_none(), self.drinks.is_none()) {
            (false, false) => return None,
            (true, true) => {
                let left = self.body.support(PadKind::Cooktop)?.center();
                let right = self.body.support(PadKind::Refreshments)?.center();
                ((left + right) * 0.5, Vec2::new(0.83, 0.54))
            }
            (empty, _) => {
                let role = if empty {
                    PadKind::Cooktop
                } else {
                    PadKind::Refreshments
                };
                (self.body.support(role)?.center(), Vec2::new(0.36, 0.54))
            }
        };
        let rot = inverse * self.body.frame.rot;
        let size = if (rot * Vec3::X).x.abs() > 0.5 {
            size
        } else {
            Vec2::new(size.y, size.x)
        };
        Some((rot * origin, size))
    }

    pub(in crate::assembly_view) fn cooktop(front: Vec3, cold: bool) -> Fitted {
        let body = Self::case(-front, front, cold);
        Self::appliance(&body, PadKind::Cooktop, Model::Cooktop)
    }
}

impl Run {
    pub(in crate::assembly_view) fn install_counter(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        bank: KitchenCounter,
    ) {
        let cabinet = Cabinet::new(bank);
        self.install_at(
            commands,
            meshes,
            assets,
            parent,
            bank.side.at,
            [Some(cabinet.body), cabinet.hob, cabinet.drinks]
                .into_iter()
                .flatten(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{Point, furnishing::service::WorkingSide, storeys::StoreyPosition};

    #[test]
    fn each_configuration_faces_its_operator_and_only_exposes_unused_supports() {
        let point = Point::new(-288_512, 193_372);
        for (facing, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
            let side = WorkingSide {
                at: StoreyPosition { point, level: -2 },
                approach: Point::new(point.x + dx, point.y + dy),
                facing: facing as u8,
            };
            let front = Vec3::new(dx as f32, 0., dy as f32);
            for flags in 1..8 {
                let bank = KitchenCounter {
                    side,
                    cold: flags & 1 != 0,
                    hob: flags & 2 != 0,
                    breakfast: flags & 4 != 0,
                };
                let assembly = Cabinet::new(bank);
                let frame = assembly.body.frame;
                assert!(frame.point(Vec3::Z).distance(front) < 1e-6);
                assert_eq!(assembly.hob.is_some(), bank.hob);
                assert_eq!(assembly.drinks.is_some(), bank.breakfast);
                for piece in [&assembly.hob, &assembly.drinks].into_iter().flatten() {
                    let [w, d] = piece.model.footprint;
                    let position = frame.rot.inverse() * piece.frame.origin;
                    assert!(position.y > 0.8 && position.y < 1.);
                    for (center, load, base) in [
                        (position.x, w, assembly.body.model.footprint[0]),
                        (position.z, d, assembly.body.model.footprint[1]),
                    ] {
                        assert!(2. * center.abs() + f32::from(load) * MM <= f32::from(base) * MM);
                    }
                }
                for original in 0..4 {
                    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(original));
                    let support = assembly.stock(original);
                    assert_eq!(support.is_some(), !bank.hob || !bank.breakfast);
                    if let Some((center, size)) = support {
                        for i in [-0.5, 0.5] {
                            for j in [-0.5, 0.5] {
                                let local = frame.rot.inverse()
                                    * (turn * (center + Vec3::new(i * size.x, 0., j * size.y)));
                                assert!(local.x.abs() < 0.47 && local.z.abs() < 0.37);
                                assert!(!bank.hob || local.x > 0.);
                                assert!(!bank.breakfast || local.x < 0.);
                            }
                        }
                    }
                }
                if let Some(hob) = assembly.hob {
                    let cook = Cabinet::cooktop(front, bank.cold);
                    for item in [
                        sandbox_world::stock::ItemKind::Egg,
                        sandbox_world::stock::ItemKind::Beans,
                    ] {
                        for t in 0..12 {
                            let grips = |fit| {
                                cook::Utensils::at(fit, item, t as f32 * 0.11)
                                    .unwrap()
                                    .grips()
                                    .unwrap()
                            };
                            for (target, actual) in grips(&cook).into_iter().zip(grips(&hob)) {
                                assert!((target + front).distance(actual) < 1e-6);
                            }
                        }
                    }
                }
            }
        }
    }
}
