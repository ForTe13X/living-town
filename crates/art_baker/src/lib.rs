//! Offline procedural asset and light-field baking library primitives for Survival Lab.
//!
//! `tensor_field` enforces `#![forbid(unsafe_code)]`; `unsafe` is strictly encapsulated inside
//! [`f16c_simd`] (hardware `F16C` `vcvtph2ps` leaf) and [`fortran_gi`] (optional dynamic C-ABI
//! Fortran 2018 radiosity bridge).
#![warn(clippy::unwrap_used)]

pub mod f16c_simd;
pub mod fortran_gi;
pub mod material_ontology;
pub mod tensor_field;

pub use f16c_simd::{f16c_simd_isa, unpack_f16_slice_to_f32};
pub use fortran_gi::{
    EXPECTED_FORTRAN_GI_VERSION, FortranGiApi, RadiosityResult, bake_ambient_cubes,
    bake_ambient_cubes_with_api, bake_radiosity_5b, bake_radiosity_5b_with_api,
    bake_radiosity_to_smooth_gi_tt, bake_radiosity_to_smooth_gi_tt_with_api,
    compile_optional_fortran_dll, fortran_gi_api, is_fortran_gi_active, load_fortran_gi_from_path,
};
pub use material_ontology::{
    AcousticClass, FabAssetType, FabCollisionKind, FabQualityTier, FabSurfaceMetadata,
    FabTexelDensityBand, FootfallTimbre, MaterialOntologyManifest, PhysicalMaterialSpec,
    REQUIRED_DEDICATED_SEMANTIC_FAMILIES, build_ontology_manifest, canonical_material_ontology,
    canonical_material_ontology_map, discover_shared_pbr_families, lookup_material_spec,
    verify_shared_pbr_directory_parity,
};
pub use tensor_field::{
    DEFAULT_TT_BOND_RANK, MAX_AMORTIZED_FMAS, MAX_PACKED_SLGI_BYTES, MAX_TT_BOND_RANK,
    SLGI_FORMAT_VERSION, SLGI_MAGIC, SMOOTH_GI_DENSE_F16_BYTES, SMOOTH_GI_DENSE_FLOATS,
    SMOOTH_GI_NH, SMOOTH_GI_NS, SMOOTH_GI_NX, SMOOTH_GI_NY, SmoothGiMetrics, SmoothGiTemporalSlice,
    SmoothGiTensorTrain, compute_canyon_svf_16x16, f16_to_f32, f32_to_f16, grid_index,
    synthesize_smooth_gi_field_4d, synthesize_urban_canyon_height_grid, tensor_index,
};
