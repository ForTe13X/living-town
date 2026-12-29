//! Combine the existing crossed atlas cards using their signed chunk transforms.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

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
        self.emit(
            cell,
            pose.unwrap_or(Transform::IDENTITY),
            [[0.6, 0.6, 0.6, 1.], [1.; 4]],
            1.,
        );
    }

    pub(super) fn patch(
        &mut self,
        cell: usize,
        base: Vec3,
        yaw: f32,
        [width, height]: [f32; 2],
        colors: [[f32; 4]; 2],
    ) {
        let pose = Transform::from_translation(base)
            .with_rotation(Quat::from_rotation_y(-yaw))
            .with_scale(Vec3::new(width, height, width));
        self.emit(cell, pose, colors, (height / 0.45).clamp(0.25, 1.));
    }

    fn emit(&mut self, cell: usize, pose: Transform, [root, tip]: [[f32; 4]; 2], flex: f32) {
        let left = (cell % 2) as f32 * 0.5 + 0.0015;
        let top = (cell / 2) as f32 * 0.5 + 0.0015;
        // The lower margin of every prairie atlas cell is transparent.
        // Put the first covered part of the stems at ground level.
        let soil = top + 0.464;
        let axis = pose.rotation * Vec3::Y;
        let stem = axis * pose.scale.y;
        let base = pose.translation;
        for direction in [Vec3::X, Vec3::Z] {
            let side = pose.rotation * (direction * pose.scale) * 0.5;
            let start = self.positions.len() as u32;
            let corners = [
                base - side,
                base + side,
                base + side + stem,
                base - side + stem,
            ];
            self.positions.extend(corners.map(|p| p.to_array()));
            self.normals.extend([axis.to_array(); 4]);
            self.colors.extend([root, root, tip, tip]);
            self.uv.extend([
                [left, soil],
                [left + 0.497, soil],
                [left + 0.497, top],
                [left, top],
            ]);
            // Batched cards bake the local rise. An instanced prototype
            // has a unit stem and picks up its scale from the model matrix.
            self.uv_b
                .extend([[0., 0.], [0., 0.], [flex, stem.y], [flex, stem.y]]);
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
            let top = Vec3::from_array(cards.positions[i + 2])
                .midpoint(Vec3::from_array(cards.positions[i + 3]));
            let rise = cards.uv_b[i + 2][1];
            assert!((top.y - root.y - rise).abs() < 0.000_01);
            let model_y = pose.to_matrix().y_axis.y;
            assert!((rise - model_y * source.uv_b[i - 8 + 2][1]).abs() < 0.000_01);
            assert_eq!(cards.uv_b[i], [0.; 2]);
        }
    }
}
