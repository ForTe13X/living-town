//! The standing HM08 outfits include closed ankle boots. The bare forefoot
//! has a separate toe joint, while the outsole follows the foot. During
//! push-off an exposed toe can otherwise come through a rigid outsole.
use bevy::{
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

// The closed upper is 133 to 138 mm high on the four fitted skins.
// Omit covered faces in the local copy. Leave the indices of every
// vertex, joint weight, UV and expressive shape untouched.
pub(crate) fn covered_skin(mesh: &mut Mesh) {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    let Some(VertexAttributeValues::Float32x3(xyz)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let Some(indices) = mesh.indices() else {
        return;
    };
    let keep = |i: usize| xyz.get(i).is_none_or(|p| p[1] >= 0.094);
    fn visible<T: Copy>(
        idx: &[T],
        id: impl Fn(T) -> usize,
        keep: impl Fn(usize) -> bool,
    ) -> Vec<T> {
        let mut out = Vec::with_capacity(idx.len());
        for face in idx.chunks_exact(3) {
            if face.iter().any(|&i| keep(id(i))) {
                out.extend_from_slice(face);
            }
        }
        out
    }
    let trimmed = match indices {
        Indices::U16(idx) => Indices::U16(visible(idx, usize::from, keep)),
        Indices::U32(idx) => Indices::U32(visible(idx, |v| v as usize, keep)),
    };
    if trimmed.len() < indices.len() && !trimmed.is_empty() {
        mesh.insert_indices(trimmed);
    }
}

// A dark sole under a worn welt and a soft instep. Use actual heights in
// the model, without relying on the order of mirrored or split UV seams.
pub(super) fn leather(mesh: &mut Mesh) -> bool {
    let Some(VertexAttributeValues::Float32x3(xyz)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    if xyz.len() != 534
        || mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        || xyz.iter().any(|p| !(-0.001..0.139).contains(&p[1]))
    {
        return false;
    }
    let colors = xyz
        .iter()
        .map(|v| match v[1] {
            h if h < 0.009 => [0.085_f32, 0.074, 0.068, 1.],
            h if h < 0.026 => [0.36, 0.285, 0.22, 1.],
            h if h < 0.047 => [0.92, 0.84, 0.77, 1.],
            h if h < 0.077 => [1.09, 1., 0.945, 1.],
            _ => [0.74, 0.68, 0.63, 1.],
        })
        .collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    true
}

#[test]
fn closed_shoe_omits_only_covered_faces_without_renumbering_the_skin() {
    use bevy::asset::RenderAssetUsages;
    for indices in [
        Indices::U16(vec![0, 2, 1, 1, 2, 3, 3, 4, 5]),
        Indices::U32(vec![0, 2, 1, 1, 2, 3, 3, 4, 5]),
    ] {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let pos = vec![
            [0., 0., 0.],
            [0., 0.025, 0.],
            [0., 0.070, 0.],
            [0., 0.106, 0.],
            [0., 0.16, 0.],
            [0., 1.58, 0.],
        ];
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_indices(indices);
        covered_skin(&mut mesh);
        assert_eq!(mesh.count_vertices(), 6);
        assert_eq!(
            mesh.indices()
                .expect("covered boot keeps an indexed mesh")
                .iter()
                .collect::<Vec<_>>(),
            [1, 2, 3, 3, 4, 5]
        );
        assert!(!leather(&mut mesh));
    }
}
