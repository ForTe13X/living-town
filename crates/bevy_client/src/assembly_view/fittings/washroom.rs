//! Local +Z faces the user's side. Two-cell baths are centered between
//! their ends. Their head and valve set stay on the accessible end.
use super::*;
use crate::assembly_view::ViewAssets;
use worldgen::{
    Point,
    furnishing::service::{WashFitting, WashStation},
};

pub(super) fn fitting(at: Point, approach: Point, fitting: WashFitting) -> Fitted {
    let front = run::delta(at, approach);
    let rot = Quat::from_rotation_y(front.x.atan2(front.z));
    let (origin, name) = match fitting {
        WashFitting::Toilet => (-front * 0.095, Model::Closet),
        WashFitting::Basin => (-front * 0.167, Model::Basin),
        WashFitting::Combined => (-front * 0.095, Model::CompactSuite),
        WashFitting::RinseRail => (front * 0.5, Model::RinseRail),
        WashFitting::Shower => (Vec3::ZERO, Model::Rain),
        WashFitting::Tub { other } => {
            let offset = run::delta(at, other) * 0.5;
            let head = if (rot.inverse() * -offset).x < 0. {
                Model::BathLeft
            } else {
                Model::BathRight
            };
            (offset, head)
        }
    };
    Fitted {
        frame: Frame { origin, rot },
        scale: Vec3::ONE,
        model: library().pieces[&name].clone(),
    }
}

impl Run {
    pub(in crate::assembly_view) fn install_plumbing(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        station: WashStation,
        backed: impl FnOnce() -> bool,
    ) {
        let side = station.side;
        let model = fitting(side.at.point, side.approach, station.fitting).with_backing(backed);
        self.install_at(commands, meshes, assets, parent, side.at, [model]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::fittings::{
        contact::Site, operation::Installation, operation::StationTask,
    };
    use sandbox_world::routines::atomic::AtomicKind;

    #[test]
    fn every_accessible_end_keeps_the_user_under_the_same_head_after_rebasing() {
        for at in [Point::new(0, 0), Point::new(-304122, 308623)] {
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let work = Point::new(at.x + dx, at.y + dy);
                let front = run::delta(at, work);
                let local = |kind| {
                    let mut fit = fitting(at, work, kind);
                    fit.frame.origin -= front;
                    fit
                };
                let pose = |fit, activity| {
                    Installation {
                        fit,
                        cell: Vec3::ZERO,
                        approach: Vec3::ZERO,
                        stance: None,
                    }
                    .pose(activity, 2., 10.)
                    .unwrap()
                };
                for hand in [-1, 1] {
                    let other = Point::new(at.x + dy * hand, at.y - dx * hand);
                    let bath = local(WashFitting::Tub { other });
                    let alignment = pose(bath.clone(), AtomicKind::TakeShower);
                    assert_eq!(alignment.task, StationTask::Shower);
                    assert_eq!(bath.jets().count(), 9);
                    assert!(alignment.feet.distance(-front * 0.970 + Vec3::Y * 0.094) < 0.001);
                    let spray = alignment.spray_center.unwrap();
                    assert!(spray.distance(-front * 0.881 + Vec3::Y * 1.967) < 0.0015);
                    assert!(
                        alignment
                            .sill
                            .unwrap()
                            .distance(Vec3::new(0.297, 0.426, 0.463))
                            < 0.001
                    );
                }
                let shower = pose(local(WashFitting::Shower), AtomicKind::TakeShower);
                assert!(
                    shower
                        .sill
                        .unwrap()
                        .distance(Vec3::new(0.396, 0.414, 0.094))
                        < 0.001
                );
                assert!(shower.feet.distance(-front * 0.945 + Vec3::Y * 0.094) < 0.001);
                let wet = pose(local(WashFitting::RinseRail), AtomicKind::TakeShower);
                assert!(wet.sill.is_none());
                assert!(wet.feet.distance(Vec3::Y * 0.008) < 0.001);
                assert!(
                    wet.spray_center
                        .unwrap()
                        .distance(front * 0.089 + Vec3::Y * 1.967)
                        < 0.0015
                );
                let combined = local(WashFitting::Combined);
                let seat = combined.contact(Site::Grid(at), 3).expect("seat");
                let sink = pose(combined.clone(), AtomicKind::WashHands);
                let lateral = Vec3::Y.cross(front);
                assert!((seat.offset.dot(lateral) + 0.225).abs() < 0.001);
                assert!((sink.hands[0].dot(lateral) - 0.247).abs() < 0.001);
                assert_eq!(combined.jets().count(), 1);
                assert_eq!(sink.hands[0], sink.hands[1]);
                assert!(sink.hands[0].with_y(0.).distance(sink.feet) < 0.51);
            }
        }
    }
}
