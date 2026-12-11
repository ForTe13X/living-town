//! Timber joinery for a solid house door, drawn in the existing hinge frame.

use super::*;

pub(super) fn draw(mesh: &mut Batch, leaf: Joinery, portal: &Portal, skin: Tint, lod: Lod) {
    let (stile_width, panels, panel_value) = match portal.school {
        DesignSchool::ArtsAndCrafts => (0.117, &[(0.263, 0.865), (1.115, 1.901)][..], 1.13),
        DesignSchool::ArtDeco => (0.112, &[(0.234, 0.844), (1.109, 1.942)][..], 1.10),
        DesignSchool::Bauhaus => (0.132, &[(0.249, 1.932)][..], 1.08),
    };
    let finish = finish(skin, portal.school);
    let panel = shade(finish, panel_value);
    let top = LEAF_TOP - 0.006;
    let left = LEAF_LEFT + stile_width;
    let right = LEAF_RIGHT - stile_width;
    leaf.timber_plank(mesh, [LEAF_LEFT, LEAF_BOTTOM], [left, top], finish, false);
    leaf.timber_plank(mesh, [right, LEAF_BOTTOM], [LEAF_RIGHT, top], finish, false);

    let mut rail_bottom = LEAF_BOTTOM;
    for &(bottom, head) in panels {
        leaf.timber_plank(mesh, [left, rail_bottom], [right, bottom], finish, true);
        leaf.recessed_panel(mesh, [[left, bottom], [right, head]], [finish, panel]);
        rail_bottom = head;
    }
    leaf.timber_plank(mesh, [left, rail_bottom], [right, top], finish, true);

    if lod == Lod::Far {
        return;
    }
    if portal.school == DesignSchool::ArtDeco {
        // A single compact lock plate unites the lever and lower escutcheon.
        for face in [-1., 1.] {
            leaf.block(
                mesh,
                [0.681, 0.982, face * 0.031],
                [0.060, 0.151, 0.006],
                shade(portal.hardware, 0.67),
            );
        }
    }
    portal.lever(mesh, leaf);
}

pub(super) fn finish(skin: Tint, school: DesignSchool) -> Tint {
    let (grain, amount) = match school {
        DesignSchool::ArtsAndCrafts => ([0.46, 0.34, 0.24], 0.34),
        DesignSchool::ArtDeco => ([0.31, 0.41, 0.39], 0.72),
        DesignSchool::Bauhaus => ([0.35, 0.40, 0.44], 0.74),
    };
    let grain = color(grain, 1.);
    std::array::from_fn(|i| skin[i] + (grain[i] - skin[i]) * amount)
}
