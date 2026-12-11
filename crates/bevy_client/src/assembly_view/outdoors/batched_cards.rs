//! Combine the existing crossed atlas cards using their signed chunk transforms.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::f32::consts::FRAC_PI_2;

#[derive(Default)]
pub(super) struct CardBatch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    uv_b: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

pub(super) fn prototype(cell: usize) -> Mesh {
    let mut cards = CardBatch::default();
    cards.push(cell, None);
    cards.into_mesh()
}

impl CardBatch {
    pub(super) fn push(&mut self, cell: usize, pose: Option<Transform>) {
        let left = (cell % 2) as f32 * 0.5 + 0.0015;
        let top = (cell / 2) as f32 * 0.5 + 0.0015;
        let root_normal = pose.map_or(Vec3::Y, |pose| pose.rotation * Vec3::Y);
        for angle in [0.0_f32, FRAC_PI_2] {
            let side = Vec3::new(angle.cos(), 0., angle.sin()) * 0.5;
            let start = self.positions.len() as u32;
            let corners = [-side, side, side + Vec3::Y, -side + Vec3::Y];
            let corners = pose.map_or(corners, |pose| corners.map(|p| pose.transform_point(p)));
            self.positions.extend(corners.map(|p| p.to_array()));
            // Keep authored root normal on the mesh (ground-to-tip normal blend runs in grass_wind.wesl)
            // and store root AO (0.60 at base -> 1.0 at tip) in COLOR_0.
            self.normals.extend([root_normal.to_array(); 4]);
            self.colors.extend([
                [0.60, 0.60, 0.60, 1.0],
                [0.60, 0.60, 0.60, 1.0],
                [1.0, 1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ]);
            self.uv.extend([
                [left, top + 0.497],
                [left + 0.497, top + 0.497],
                [left + 0.497, top],
                [left, top],
            ]);
            self.uv_b
                .extend([[0.0, 0.0], [0.0, 0.0], [1.0, 0.0], [1.0, 0.0]]);
            self.indices
                .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub(super) fn into_mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.uv_b)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_cards_keep_atlas_cells_and_chunk_local_ground_anchors() {
        let mut cards = CardBatch::default();
        cards.push(0, None);
        let pose = Transform::from_xyz(7.25, 3.1, 12.75)
            .with_rotation(Quat::from_rotation_z(0.06) * Quat::from_rotation_y(0.8))
            .with_scale(Vec3::new(0.7, 1.2, 0.7));
        cards.push(3, Some(pose));
        assert_eq!(cards.positions.len(), 16);
        assert_eq!(cards.indices.len(), 24);
        assert_eq!(
            cards.indices[12..],
            [8, 9, 10, 8, 10, 11, 12, 13, 14, 12, 14, 15]
        );

        let mut source = CardBatch::default();
        source.push(3, None);
        assert_eq!(cards.uv[8..], source.uv);
        assert!(cards.uv[..8].iter().flatten().all(|&uv| uv < 0.5));
        assert!(cards.uv[8..].iter().flatten().all(|&uv| uv > 0.5));
        for (&position, local) in cards.positions[8..].iter().zip(source.positions) {
            let expected = pose.transform_point(Vec3::from_array(local));
            assert!(Vec3::from_array(position).distance(expected) < 0.000_01);
        }
        for &normal in &cards.normals[8..] {
            assert!(Vec3::from_array(normal).distance(pose.rotation * Vec3::Y) < 0.000_01);
        }
        for i in [8, 12] {
            let root = Vec3::from_array(cards.positions[i])
                .midpoint(Vec3::from_array(cards.positions[i + 1]));
            assert!(root.distance(pose.translation) < 0.000_01);
        }
    }
}
