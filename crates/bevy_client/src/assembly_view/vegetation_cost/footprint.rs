//! Project the last completed view after the clock stops. Clip before
//! dividing by w. A single grass triangle can straddle the eye plane.
use super::{Census, Cost, DistantLodState, Layer, LodRing};
use bevy::{
    ecs::system::SystemParam,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use serde::Serialize;

// Viewport coordinates run from -1 to 1, depth from 0 to 1 (including
// reverse Z). Each clipping plane can add at most one vertex.
const PLANES: [Vec4; 6] = [
    Vec4::Z,
    Vec4::new(0., 0., -1., 1.),
    Vec4::new(1., 0., 0., 1.),
    Vec4::new(-1., 0., 0., 1.),
    Vec4::new(0., 1., 0., 1.),
    Vec4::new(0., -1., 0., 1.),
];

/// Signed fraction of the viewport. Keep both windings so a card with
/// explicit reversed faces can be distinguished from a two-sided material.
fn clipped_area(triangle: [Vec4; 3]) -> f32 {
    let mut poly = [Vec4::ZERO; 3 + PLANES.len()];
    poly[..3].copy_from_slice(&triangle);
    let mut count = 3;
    for plane in PLANES {
        if poly[..count].iter().all(|p| p.dot(plane) >= 0.) {
            continue;
        }
        let input = poly;
        let mut previous = input[count - 1];
        let mut a = previous.dot(plane);
        let mut out = 0;
        for &current in &input[..count] {
            let b = current.dot(plane);
            if (a < 0. && b > 0.) || (a > 0. && b < 0.) {
                poly[out] = previous.lerp(current, a / (a - b));
                out += 1;
            }
            if b >= 0. {
                poly[out] = current;
                out += 1;
            }
            previous = current;
            a = b;
        }
        if out < 3 {
            return 0.;
        }
        count = out;
    }
    let ndc = |p: Vec4| p.xy() / p.w;
    let origin = ndc(poly[0]);
    let mut area = 0.;
    let mut arm = ndc(poly[1]) - origin;
    for &point in &poly[2..count] {
        let next = ndc(point) - origin;
        area += arm.perp_dot(next);
        arm = next;
    }
    // Twice the signed area, in a square of area four.
    (area * 0.125).clamp(-1., 1.)
}

#[derive(Default, Serialize, Clone, Copy)]
struct Footprint {
    meshes: u32,
    unavailable: u32,
    triangles: u64,
    in_frame: u64,
    below_one_pixel: u64,
    front_px: f64,
    back_px: f64,
}

impl Footprint {
    fn measure(
        &mut self,
        mesh: &Mesh,
        clip: Mat4,
        pixels: f64,
        forest: bool,
        expected: u32,
    ) -> Option<()> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let vertices = mesh
            .try_attribute(Mesh::ATTRIBUTE_POSITION)
            .ok()?
            .as_float3()?;
        let mut indices = mesh.try_indices().ok()?.iter();
        // Distant terrain shares the same mesh. The fourth channel tags
        // the profile triangles in both distant_cover shader passes.
        let tags = if forest {
            let VertexAttributeValues::Unorm8x4(tags) =
                mesh.try_attribute(Mesh::ATTRIBUTE_COLOR).ok()?
            else {
                return None;
            };
            Some(tags)
        } else {
            None
        };
        let point = |i: usize| Some(clip * Vec3::from_array(*vertices.get(i)?).extend(1.));
        let before = self.triangles;
        while let Some(i) = indices.next() {
            let j = indices.next()?;
            let k = indices.next()?;
            if let Some(tags) = tags
                && tags.get(i)?[3] > 112
            {
                continue;
            }
            self.triangles += 1;
            let area = f64::from(clipped_area([point(i)?, point(j)?, point(k)?])) * pixels;
            if !area.is_finite() {
                return None;
            }
            if area == 0. {
                continue;
            }
            self.in_frame += 1;
            self.below_one_pixel += u64::from(area.abs() < 1.);
            self.front_px += area.max(0.);
            self.back_px += (-area).max(0.);
        }
        (self.triangles - before == u64::from(expected)).then_some(())
    }
}

// All access is read-only. Reuse the scene at report time rather than
// retaining copies of streamed geometry or timing a second traversal.
#[derive(SystemParam)]
pub(crate) struct RouteView<'w, 's> {
    census: Option<Res<'w, Census>>,
    state: Option<Res<'w, DistantLodState>>,
    meshes: Option<Res<'w, Assets<Mesh>>>,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    models: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static GlobalTransform,
            &'static ViewVisibility,
            Option<&'static Cost>,
        ),
    >,
}

impl RouteView<'_, '_> {
    /// Last completed terrain census. An incomplete tile survey is still unknown.
    pub(crate) fn terrain_pending(&self) -> Option<usize> {
        self.census.as_ref()?.terrain.outstanding
    }

    pub(crate) fn report(&self) -> Option<serde_json::Value> {
        let mut report = self.census.as_ref()?.report();
        if let Some(view) = self.project() {
            report["end_view"] = view;
        }
        Some(report)
    }

    fn project(&self) -> Option<serde_json::Value> {
        let meshes = self.meshes.as_ref()?;
        let (camera, pose) = self.camera.single().ok()?;
        let size = camera.physical_viewport_size()?;
        if !camera.is_active || size.min_element() == 0 {
            return None;
        }
        let pixels = f64::from(size.x) * f64::from(size.y);
        let clip = camera.clip_from_view() * pose.to_matrix().inverse();
        let started = std::time::Instant::now();
        let mut layers = std::collections::BTreeMap::<Layer, Footprint>::new();
        let mut add = |layer, count, mesh: &Mesh3d, transform: &GlobalTransform| {
            let total = layers.entry(layer).or_default();
            total.meshes += 1;
            let forest = matches!(layer, Layer::Inner | Layer::Outer);
            let mut next = *total;
            if let Some(source) = meshes.get(mesh.id())
                && next
                    .measure(source, clip * transform.to_matrix(), pixels, forest, count)
                    .is_some()
            {
                *total = next;
            } else {
                total.unavailable += 1;
            }
        };
        for (mesh, transform, visible, cost) in &self.models {
            if visible.get()
                && let Some(c) = cost
            {
                add(c.layer, c.triangles, mesh, transform);
            }
        }
        if let Some(state) = self.state.as_ref() {
            for (ring, entity, tile) in state.resident_forest() {
                if tile.index_count != 0
                    && let Ok((mesh, transform, visible, _)) = self.models.get(entity)
                    && visible.get()
                {
                    let layer = match ring {
                        LodRing::Ring2 => Layer::Inner,
                        LodRing::Ring3 => Layer::Outer,
                    };
                    add(layer, tile.index_count / 3, mesh, transform);
                }
            }
        }
        Some(serde_json::json!({
            "viewport": [size.x, size.y],
            "layers": layers,
            "projection_us": started.elapsed().as_micros(),
            "scope": "last completed 3D view, mesh positions before wind, face culling, depth, cutout and shading",
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_in_homogeneous_space_and_keep_the_winding() {
        let a = Vec4::new(-1., -1., 0.5, 1.);
        let b = Vec4::new(1., -1., 0.5, 1.);
        let c = Vec4::new(-1., 1., 0.5, 1.);
        assert_eq!(clipped_area([a, b, c]), 0.5);
        assert_eq!(clipped_area([a, c, b]), -0.5);
        assert_eq!(clipped_area([a, b, a]), 0.);
        // A full-screen triangle through the right and top clip planes.
        let wide = [a, Vec4::new(3., -1., 0.5, 1.), Vec4::new(-1., 3., 0.5, 1.)];
        assert_eq!(clipped_area(wide), 1.);
        for plane in PLANES {
            let hidden = [a, b, c].map(|v| v - 4. * plane);
            assert_eq!(clipped_area(hidden), 0.);
        }
        // The far or near plane cuts the two edges to c in half.
        for dz in [-1., 1.] {
            assert_eq!(clipped_area([a, b, c + Vec4::Z * dz]), 0.375);
        }
        // The last vertex is behind the eye. Projection before clipping
        // could turn the triangle inside out or give it unlimited area.
        let eye = Vec4::new(0., 2., 0.5, -1.);
        let area = clipped_area([a, b, eye]);
        assert!(area > 0. && area <= 1.);
    }

    #[test]
    fn a_mixed_tile_counts_only_its_canopy_and_retains_explicit_back_faces() {
        use bevy::{
            asset::RenderAssetUsages,
            mesh::{AttributeQuantization, Indices},
        };
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-1., -1., 0.5],
                [1., -1., 0.5],
                [-1., 1., 0.5],
                [-1., -1., 0.4],
                [1., -1., 0.4],
                [-1., 1., 0.4],
            ],
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            [[[0.5_f32; 4]; 3], [[0.07_f32; 4]; 3]].concat(),
        )
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5, 5, 4, 3]));
        mesh.quantize_colors(AttributeQuantization::Unorm8).unwrap();
        let mut stats = Footprint::default();
        stats.measure(&mesh, Mat4::IDENTITY, 200., true, 2).unwrap();
        assert_eq!((stats.front_px, stats.back_px), (100., 100.));
        assert_eq!((stats.triangles, stats.in_frame), (2, 2));
        stats
            .measure(&mesh, Mat4::from_scale(Vec3::splat(0.01)), 200., true, 2)
            .unwrap();
        assert_eq!(stats.below_one_pixel, 2);
    }
}
