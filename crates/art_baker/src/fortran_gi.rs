//! Zero-dependency optional offline Fortran 2018 Radiosity & Ambient Cube dynamic C-ABI bridge
//! (`afterlight_radiosity.dll` / `libafterlight_radiosity.so` / `.dylib`) + bit-equivalent
//! pure-Rust fallback solver.
//!
//! Neither `gfortran` nor any `.dll`/`.so` is ever required at build time or runtime. When the
//! optional library is absent (default), [`bake_radiosity_5b`] and [`bake_ambient_cubes`]
//! transparently execute the bit-equivalent pure-Rust implementation (`used_fortran = false`).

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::tensor_field::{
    SMOOTH_GI_DENSE_FLOATS, SMOOTH_GI_NH, SMOOTH_GI_NS, SMOOTH_GI_NX, SMOOTH_GI_NY,
    SmoothGiTensorTrain, compute_canyon_svf_16x16, grid_index, synthesize_smooth_gi_field_4d,
    tensor_index,
};

/// Expected ABI version stamp returned by `sl_f90_version()`.
pub const EXPECTED_FORTRAN_GI_VERSION: i32 = 20261225;

type FnVersion = unsafe extern "C" fn() -> c_int;
type FnRadiosity5b = unsafe extern "C" fn(
    c_int,
    c_int,
    *const f64,
    *const f64,
    *const f64,
    *const f64,
    *const f64,
    *mut f64,
    *mut f64,
    *mut f64,
);
type FnAmbientCubes = unsafe extern "C" fn(
    c_int,
    c_int,
    *const f64,
    *const f64,
    *const f64,
    *const f64,
    *const f64,
    *mut f64,
);

/// Dynamically loaded handle to the optional offline Fortran 2018 GI shared library.
pub struct FortranGiApi {
    pub version: i32,
    pub path: String,
    handle: *mut c_void,
    radiosity_5b: FnRadiosity5b,
    ambient_cubes: FnAmbientCubes,
}

// SAFETY: The loaded C-ABI library holds no per-thread mutable state; all Fortran procedures are
// re-entrant pure array kernels over caller-provided buffers.
unsafe impl Send for FortranGiApi {}
unsafe impl Sync for FortranGiApi {}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    fn FreeLibrary(h_module: *mut c_void) -> c_int;
}

#[cfg(unix)]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

impl Drop for FortranGiApi {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was returned by `LoadLibraryA` / `dlopen` and is owned
            // exclusively by this `FortranGiApi` instance.
            unsafe {
                #[cfg(windows)]
                {
                    let _ = FreeLibrary(self.handle);
                }
                #[cfg(unix)]
                {
                    let _ = dlclose(self.handle);
                }
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

fn free_handle(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: `handle` came from a successful `LoadLibraryA` / `dlopen` call.
        unsafe {
            #[cfg(windows)]
            {
                let _ = FreeLibrary(handle);
            }
            #[cfg(unix)]
            {
                let _ = dlclose(handle);
            }
        }
    }
}

fn load_symbol(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c_name =
        CString::new(name).map_err(|_| format!("symbol name contains NUL byte: {name}"))?;
    // SAFETY: `handle` is a valid shared library handle and `c_name` is a valid NUL-terminated C string.
    let ptr = unsafe {
        #[cfg(windows)]
        {
            GetProcAddress(handle, c_name.as_ptr())
        }
        #[cfg(unix)]
        {
            dlsym(handle, c_name.as_ptr())
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = (handle, c_name);
            std::ptr::null_mut()
        }
    };
    if ptr.is_null() {
        Err(format!("missing exported Fortran symbol `{name}`"))
    } else {
        Ok(ptr)
    }
}

/// Dynamically load the optional Fortran 2018 GI library from an explicit path.
pub fn load_fortran_gi_from_path(path: &Path) -> Result<FortranGiApi, String> {
    if !path.exists() {
        return Err(format!(
            "Fortran GI library does not exist at {}",
            path.display()
        ));
    }
    let path_str = path.to_string_lossy().to_string();
    let c_path = CString::new(path_str.as_str())
        .map_err(|_| format!("library path contains NUL byte: {path_str}"))?;

    // SAFETY: `c_path` is a valid NUL-terminated path string; OS loader returns null on failure.
    let handle = unsafe {
        #[cfg(windows)]
        {
            LoadLibraryA(c_path.as_ptr())
        }
        #[cfg(unix)]
        {
            // RTLD_NOW = 2 on Linux/macOS/BSD.
            dlopen(c_path.as_ptr(), 2)
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = c_path;
            std::ptr::null_mut()
        }
    };
    if handle.is_null() {
        return Err(format!("failed to dynamically load `{path_str}`"));
    }

    let ver_ptr = match load_symbol(handle, "sl_f90_version") {
        Ok(p) => p,
        Err(e) => {
            free_handle(handle);
            return Err(e);
        }
    };
    let rad_ptr = match load_symbol(handle, "sl_f90_radiosity_5b") {
        Ok(p) => p,
        Err(e) => {
            free_handle(handle);
            return Err(e);
        }
    };
    let cubes_ptr = match load_symbol(handle, "sl_f90_ambient_cubes") {
        Ok(p) => p,
        Err(e) => {
            free_handle(handle);
            return Err(e);
        }
    };

    // SAFETY: Exported symbol signatures match `fortran/afterlight_radiosity.f90` `ISO_C_BINDING`.
    let (version, radiosity_5b, ambient_cubes) = unsafe {
        let ver_fn = std::mem::transmute::<*mut c_void, FnVersion>(ver_ptr);
        let radiosity_5b = std::mem::transmute::<*mut c_void, FnRadiosity5b>(rad_ptr);
        let ambient_cubes = std::mem::transmute::<*mut c_void, FnAmbientCubes>(cubes_ptr);
        (ver_fn() as i32, radiosity_5b, ambient_cubes)
    };

    Ok(FortranGiApi {
        version,
        path: path_str,
        handle,
        radiosity_5b,
        ambient_cubes,
    })
}

fn default_lib_filename() -> &'static str {
    if cfg!(windows) {
        "afterlight_radiosity.dll"
    } else if cfg!(target_os = "macos") {
        "libafterlight_radiosity.dylib"
    } else {
        "libafterlight_radiosity.so"
    }
}

fn try_load_default() -> Option<FortranGiApi> {
    let lib_name = default_lib_filename();
    let mut candidates = Vec::new();

    if let Some(env_path) = std::env::var_os("SL_FORTRAN_GI_DLL")
        && !env_path.is_empty()
    {
        candidates.push(PathBuf::from(env_path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(lib_name));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(lib_name));

    for cand in candidates {
        if cand.exists()
            && let Ok(api) = load_fortran_gi_from_path(&cand)
        {
            return Some(api);
        }
    }
    None
}

static F90_GI: OnceLock<Option<FortranGiApi>> = OnceLock::new();

/// Returns the cached default-discovered optional Fortran 2018 GI library, if present.
pub fn fortran_gi_api() -> Option<&'static FortranGiApi> {
    F90_GI.get_or_init(try_load_default).as_ref()
}

/// Returns `true` if the optional Fortran 2018 GI shared library was discovered and loaded.
pub fn is_fortran_gi_active() -> bool {
    fortran_gi_api().is_some()
}

/// Compile `crates/art_baker/fortran/afterlight_radiosity.f90` into `out_dll` using `gfortran_path`.
///
/// Routes Fortran module (`.mod`) output into `out_dll.parent()` via `-J` so no stray `.mod`
/// artifacts ever pollute the workspace root.
pub fn compile_optional_fortran_dll(
    gfortran_path: &Path,
    out_dll: &Path,
) -> Result<PathBuf, String> {
    let f90_src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fortran")
        .join("afterlight_radiosity.f90");
    if !f90_src.exists() {
        return Err(format!(
            "Fortran source file not found: {}",
            f90_src.display()
        ));
    }

    let abs_out_dll = if out_dll.is_absolute() {
        out_dll.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("failed to query current_dir: {e}"))?
            .join(out_dll)
    };

    let mod_dir = abs_out_dll
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("invalid output DLL path: {}", abs_out_dll.display()))?;
    std::fs::create_dir_all(&mod_dir)
        .map_err(|e| format!("failed to create output dir {}: {e}", mod_dir.display()))?;

    let mut cmd = Command::new(gfortran_path);
    cmd.current_dir(&mod_dir).args([
        "-O3",
        "-march=native",
        "-funroll-loops",
        "-fno-math-errno",
        "-fno-trapping-math",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-shared",
    ]);
    if cfg!(windows) {
        cmd.arg("-static");
    } else {
        cmd.arg("-fPIC");
    }
    cmd.arg("-J")
        .arg(&mod_dir)
        .arg(&f90_src)
        .arg("-o")
        .arg(&abs_out_dll);

    let output = cmd.output().map_err(|e| {
        format!(
            "failed to spawn gfortran at {}: {e}",
            gfortran_path.display()
        )
    })?;

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "gfortran failed with status {}:\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        ));
    }
    if !abs_out_dll.exists() {
        return Err(format!(
            "gfortran succeeded but output DLL missing at {}",
            abs_out_dll.display()
        ));
    }

    Ok(abs_out_dll)
}

/// Output of the 5-bounce progressive diffuse radiosity solver.
#[derive(Clone, Debug, PartialEq)]
pub struct RadiosityResult {
    /// Column-major `(n, 3)` accumulated indirect bounce RGB (`[0..n]=R, [n..2n]=G, [2n..3n]=B`).
    pub bounce_rgb: Vec<f64>,
    /// Column-major `(n, 3)` signed normalized incoming irradiance gradient vector.
    pub grad_xyz: Vec<f64>,
    /// Total area-weighted radiant flux per bounce (energy conservation check).
    pub bounce_energy: Vec<f64>,
    /// `true` if computed via the optional Fortran 2018 DLL, `false` for pure-Rust fallback.
    pub used_fortran: bool,
}

/// Column-major SoA multi-bounce progressive radiosity solver with explicit optional API handle.
#[allow(clippy::too_many_arguments)]
pub fn bake_radiosity_5b_with_api(
    api: Option<&FortranGiApi>,
    n: usize,
    n_bounces: usize,
    pos: &[f64],
    nrm: &[f64],
    area: &[f64],
    albedo: &[f64],
    direct: &[f64],
) -> RadiosityResult {
    let mut out_bounce = vec![0.0_f64; 3 * n];
    let mut out_grad = vec![0.0_f64; 3 * n];
    let mut out_energy = vec![0.0_f64; n_bounces];

    if n == 0 {
        return RadiosityResult {
            bounce_rgb: out_bounce,
            grad_xyz: out_grad,
            bounce_energy: out_energy,
            used_fortran: api.is_some(),
        };
    }

    let valid_slices = pos.len() >= 3 * n
        && nrm.len() >= 3 * n
        && area.len() >= n
        && albedo.len() >= 3 * n
        && direct.len() >= 3 * n
        && n <= c_int::MAX as usize
        && n_bounces <= c_int::MAX as usize;

    if let Some(loaded) = api
        && valid_slices
    {
        // SAFETY: All input and output slices have verified lengths >= required Fortran dimensions.
        unsafe {
            (loaded.radiosity_5b)(
                n as c_int,
                n_bounces as c_int,
                pos.as_ptr(),
                nrm.as_ptr(),
                area.as_ptr(),
                albedo.as_ptr(),
                direct.as_ptr(),
                out_bounce.as_mut_ptr(),
                out_grad.as_mut_ptr(),
                out_energy.as_mut_ptr(),
            );
        }
        return RadiosityResult {
            bounce_rgb: out_bounce,
            grad_xyz: out_grad,
            bounce_energy: out_energy,
            used_fortran: true,
        };
    }

    // Pure-Rust bit-equivalent fallback.
    let pi = std::f64::consts::PI;
    let mut ff = vec![0.0_f64; n * n];
    for i in 0..n {
        let (px, py, pz) = (pos[i], pos[n + i], pos[2 * n + i]);
        let (nx, ny, nz) = (nrm[i], nrm[n + i], nrm[2 * n + i]);
        let mut rsum = 0.0_f64;
        let col = i * n;
        for j in 0..n {
            if i == j {
                continue;
            }
            let dx = pos[j] - px;
            let dy = pos[n + j] - py;
            let dz = pos[2 * n + j] - pz;
            let r2 = dx * dx + dy * dy + dz * dz + 0.15;
            let inv_r = 1.0 / r2.sqrt();
            let ci = (dx * nx + dy * ny + dz * nz) * inv_r;
            if ci <= 0.0 {
                continue;
            }
            let cj = -(dx * nrm[j] + dy * nrm[n + j] + dz * nrm[2 * n + j]) * inv_r;
            if cj <= 0.0 {
                continue;
            }
            let fv = (ci * cj * area[j]) / (pi * r2 + area[j]);
            ff[col + j] = fv;
            rsum += fv;
        }
        if rsum > 1.0 {
            let inv = 1.0 / rsum;
            for j in 0..n {
                ff[col + j] *= inv;
            }
        }
    }

    let mut rad = direct[..3 * n].to_vec();
    let mut nxt = vec![0.0_f64; 3 * n];
    for energy_slot in out_energy.iter_mut().take(n_bounces) {
        let mut eb = 0.0_f64;
        for i in 0..n {
            let col = i * n;
            let (mut ir, mut ig, mut ib) = (0.0_f64, 0.0_f64, 0.0_f64);
            for j in 0..n {
                let fv = ff[col + j];
                ir += fv * rad[j];
                ig += fv * rad[n + j];
                ib += fv * rad[2 * n + j];
            }
            nxt[i] = ir * albedo[i];
            nxt[n + i] = ig * albedo[n + i];
            nxt[2 * n + i] = ib * albedo[2 * n + i];
            out_bounce[i] += nxt[i];
            out_bounce[n + i] += nxt[n + i];
            out_bounce[2 * n + i] += nxt[2 * n + i];
            eb += (nxt[i] + nxt[n + i] + nxt[2 * n + i]) * area[i] / 3.0;
        }
        *energy_slot = eb;
        rad.copy_from_slice(&nxt);
    }

    for i in 0..n {
        let col = i * n;
        let (px, py, pz) = (pos[i], pos[n + i], pos[2 * n + i]);
        let (mut gx, mut gy, mut gz) = (0.0_f64, 0.0_f64, 0.0_f64);
        for j in 0..n {
            let fv = ff[col + j];
            if fv > 1e-7 {
                let lj = 0.2126 * (direct[j] + out_bounce[j])
                    + 0.7152 * (direct[n + j] + out_bounce[n + j])
                    + 0.0722 * (direct[2 * n + j] + out_bounce[2 * n + j]);
                let dx = pos[j] - px;
                let dy = pos[n + j] - py;
                let dz = pos[2 * n + j] - pz;
                let inv_r = 1.0 / (dx * dx + dy * dy + dz * dz + 1e-4).sqrt();
                let wj = fv * lj * inv_r;
                gx += dx * wj;
                gy += dy * wj;
                gz += dz * wj;
            }
        }
        let gn = (gx * gx + gy * gy + gz * gz).sqrt() + 1e-6;
        out_grad[i] = gx / gn;
        out_grad[n + i] = gy / gn;
        out_grad[2 * n + i] = gz / gn;
    }

    RadiosityResult {
        bounce_rgb: out_bounce,
        grad_xyz: out_grad,
        bounce_energy: out_energy,
        used_fortran: false,
    }
}

/// Column-major SoA multi-bounce progressive radiosity solver (`sl_f90_radiosity_5b` or Rust fallback).
#[allow(clippy::too_many_arguments)]
pub fn bake_radiosity_5b(
    n: usize,
    n_bounces: usize,
    pos: &[f64],
    nrm: &[f64],
    area: &[f64],
    albedo: &[f64],
    direct: &[f64],
    prefer_fortran: bool,
) -> RadiosityResult {
    let api = if prefer_fortran {
        fortran_gi_api()
    } else {
        None
    };
    bake_radiosity_5b_with_api(api, n, n_bounces, pos, nrm, area, albedo, direct)
}

/// 3D 6-Lobe Ambient Cube probe volume baker (`out_cubes`: `n_probes * 18` floats
/// `[probe][lobe 0..6][rgb]`) with explicit optional API handle.
#[allow(clippy::too_many_arguments)]
pub fn bake_ambient_cubes_with_api(
    api: Option<&FortranGiApi>,
    n_probes: usize,
    n_patches: usize,
    probe_pos: &[f64],
    patch_pos: &[f64],
    patch_nrm: &[f64],
    patch_area: &[f64],
    patch_total_rad: &[f64],
) -> (Vec<f64>, bool) {
    let mut out = vec![0.0_f64; n_probes * 18];
    if n_probes == 0 || n_patches == 0 {
        return (out, api.is_some());
    }

    let valid_slices = probe_pos.len() >= 3 * n_probes
        && patch_pos.len() >= 3 * n_patches
        && patch_nrm.len() >= 3 * n_patches
        && patch_area.len() >= n_patches
        && patch_total_rad.len() >= 3 * n_patches
        && n_probes <= c_int::MAX as usize
        && n_patches <= c_int::MAX as usize;

    if let Some(loaded) = api
        && valid_slices
    {
        // SAFETY: All input and output slices have verified lengths >= required Fortran dimensions.
        unsafe {
            (loaded.ambient_cubes)(
                n_probes as c_int,
                n_patches as c_int,
                probe_pos.as_ptr(),
                patch_pos.as_ptr(),
                patch_nrm.as_ptr(),
                patch_area.as_ptr(),
                patch_total_rad.as_ptr(),
                out.as_mut_ptr(),
            );
        }
        return (out, true);
    }

    let pi = std::f64::consts::PI;
    for p in 0..n_probes {
        let (px, py, pz) = (
            probe_pos[p],
            probe_pos[n_probes + p],
            probe_pos[2 * n_probes + p],
        );
        let mut c = [0.0_f64; 18];
        for j in 0..n_patches {
            let dx = patch_pos[j] - px;
            let dy = patch_pos[n_patches + j] - py;
            let dz = patch_pos[2 * n_patches + j] - pz;
            let r2 = dx * dx + dy * dy + dz * dz + 0.25;
            let inv_r = 1.0 / r2.sqrt();
            let (ux, uy, uz) = (dx * inv_r, dy * inv_r, dz * inv_r);
            let cj = (-(ux * patch_nrm[j]
                + uy * patch_nrm[n_patches + j]
                + uz * patch_nrm[2 * n_patches + j]))
                .max(0.0);
            let w = (cj * patch_area[j]) / (pi * r2 + patch_area[j]);
            let rr = patch_total_rad[j] * w;
            let rg = patch_total_rad[n_patches + j] * w;
            let rb = patch_total_rad[2 * n_patches + j] * w;

            let pxw = ux.max(0.0);
            let nxw = (-ux).max(0.0);
            let pyw = uy.max(0.0);
            let nyw = (-uy).max(0.0);
            let pzw = uz.max(0.0);
            let nzw = (-uz).max(0.0);

            c[0] += rr * pxw;
            c[1] += rg * pxw;
            c[2] += rb * pxw;
            c[3] += rr * nxw;
            c[4] += rg * nxw;
            c[5] += rb * nxw;
            c[6] += rr * pyw;
            c[7] += rg * pyw;
            c[8] += rb * pyw;
            c[9] += rr * nyw;
            c[10] += rg * nyw;
            c[11] += rb * nyw;
            c[12] += rr * pzw;
            c[13] += rg * pzw;
            c[14] += rb * pzw;
            c[15] += rr * nzw;
            c[16] += rg * nzw;
            c[17] += rb * nzw;
        }
        out[p * 18..(p + 1) * 18].copy_from_slice(&c);
    }
    (out, false)
}

/// 3D 6-Lobe Ambient Cube probe volume baker (`sl_f90_ambient_cubes` or Rust fallback).
#[allow(clippy::too_many_arguments)]
pub fn bake_ambient_cubes(
    n_probes: usize,
    n_patches: usize,
    probe_pos: &[f64],
    patch_pos: &[f64],
    patch_nrm: &[f64],
    patch_area: &[f64],
    patch_total_rad: &[f64],
    prefer_fortran: bool,
) -> (Vec<f64>, bool) {
    let api = if prefer_fortran {
        fortran_gi_api()
    } else {
        None
    };
    bake_ambient_cubes_with_api(
        api,
        n_probes,
        n_patches,
        probe_pos,
        patch_pos,
        patch_nrm,
        patch_area,
        patch_total_rad,
    )
}

struct CanyonPatchMesh {
    n: usize,
    pos: Vec<f64>,
    nrm: Vec<f64>,
    area: Vec<f64>,
    albedo: Vec<f64>,
    direct: Vec<f64>,
}

fn build_canyon_radiosity_mesh(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
) -> CanyonPatchMesh {
    let n = SMOOTH_GI_NX * SMOOTH_GI_NY;
    let spacing = f64::from(cell_spacing_m.max(4.0));
    let svf = compute_canyon_svf_16x16(height_grid_m, cell_spacing_m);

    let mut pos = vec![0.0_f64; 3 * n];
    let mut nrm = vec![0.0_f64; 3 * n];
    let mut area = vec![0.0_f64; n];
    let mut albedo = vec![0.0_f64; 3 * n];
    let mut direct = vec![0.0_f64; 3 * n];

    for y in 0..SMOOTH_GI_NY {
        for x in 0..SMOOTH_GI_NX {
            let i = grid_index(x, y);
            let h = f64::from(height_grid_m[i]);
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(SMOOTH_GI_NX - 1);
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(SMOOTH_GI_NY - 1);

            let dx_span = ((xp - xm).max(1) as f64) * spacing;
            let dy_span = ((yp - ym).max(1) as f64) * spacing;
            let gx = (f64::from(height_grid_m[grid_index(xp, y)])
                - f64::from(height_grid_m[grid_index(xm, y)]))
                / dx_span;
            let gy = (f64::from(height_grid_m[grid_index(x, yp)])
                - f64::from(height_grid_m[grid_index(x, ym)]))
                / dy_span;

            // Surface normal of the 3D urban canyon canopy (-dh/dx, 1, -dh/dz).
            let norm = (gx * gx + 1.0 + gy * gy).sqrt();
            let nx = -gx / norm;
            let ny = 1.0 / norm;
            let nz = -gy / norm;

            pos[i] = (x as f64) * spacing;
            pos[n + i] = h;
            pos[2 * n + i] = (y as f64) * spacing;

            nrm[i] = nx;
            nrm[n + i] = ny;
            nrm[2 * n + i] = nz;

            area[i] = spacing * spacing * norm;

            // Physically bounded urban stone/plaster reflectance (< 0.65 -> strict energy decay).
            let elev_t = ((h - 4.0) / 110.0).clamp(0.0, 1.0);
            albedo[i] = 0.48 + 0.10 * (1.0 - elev_t);
            albedo[n + i] = 0.44 + 0.08 * (1.0 - elev_t);
            albedo[2 * n + i] = 0.39 + 0.07 * elev_t;

            // Sky-view-weighted direct skylight/sunlight excitation.
            let sv = f64::from(svf[i]);
            let sky_exc = 0.25 + 0.75 * sv;
            direct[i] = 1.08 * sky_exc;
            direct[n + i] = 1.00 * sky_exc;
            direct[2 * n + i] = 0.90 * sky_exc;
        }
    }

    CanyonPatchMesh {
        n,
        pos,
        nrm,
        area,
        albedo,
        direct,
    }
}

fn fuse_radiosity_into_smooth_gi_4d(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
    rad: &RadiosityResult,
) -> (Vec<f32>, f32) {
    let n = SMOOTH_GI_NX * SMOOTH_GI_NY;
    let (base_dense, base_scale) = synthesize_smooth_gi_field_4d(height_grid_m, cell_spacing_m);
    let scale_f64 = f64::from(base_scale.max(1e-6));

    // Extract per-cell 5-bounce indirect luminance & horizontal gradient from radiosity output.
    let mut bounce_lum = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
    let mut grad_x = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
    let mut grad_z = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
    let mut max_bounce_lum = 1e-12_f64;
    for i in 0..n {
        let lum = 0.2126 * rad.bounce_rgb[i]
            + 0.7152 * rad.bounce_rgb[n + i]
            + 0.0722 * rad.bounce_rgb[2 * n + i];
        bounce_lum[i] = lum.max(0.0);
        if bounce_lum[i] > max_bounce_lum {
            max_bounce_lum = bounce_lum[i];
        }
        grad_x[i] = rad.grad_xyz[i];
        grad_z[i] = rad.grad_xyz[2 * n + i];
    }

    // Seasonal urban canyon reflectance weighting [Winter, Spring, Summer, Autumn].
    const SEASON_BOUNCE_GAIN: [f64; SMOOTH_GI_NS] = [1.28, 0.96, 0.88, 1.04];

    let mut raw = vec![0.0_f64; SMOOTH_GI_DENSE_FLOATS];
    let mut peak = 1e-12_f64;

    for s in 0..SMOOTH_GI_NS {
        let s_gain = SEASON_BOUNCE_GAIN[s];
        for h in 0..SMOOTH_GI_NH {
            let mut mean_base = 0.0_f64;
            for x in 0..SMOOTH_GI_NX {
                for y in 0..SMOOTH_GI_NY {
                    mean_base += f64::from(base_dense[tensor_index(x, y, h, s)]);
                }
            }
            mean_base /= n as f64;

            let hour_angle = (15.0 * ((h as f64) + 0.5 - 12.0)).to_radians();
            let sun_dx = hour_angle.sin();
            let sun_dz = -hour_angle.cos();

            for x in 0..SMOOTH_GI_NX {
                for y in 0..SMOOTH_GI_NY {
                    let gi = grid_index(x, y);
                    let idx = tensor_index(x, y, h, s);
                    let base_val = f64::from(base_dense[idx]) * scale_f64;
                    let norm_bounce = bounce_lum[gi] / max_bounce_lum;
                    let dir_bias = 0.88 + 0.12 * (grad_x[gi] * sun_dx + grad_z[gi] * sun_dz);
                    let multi_bounce =
                        0.28 * scale_f64 * mean_base * s_gain * norm_bounce * dir_bias.max(0.5);
                    let val = base_val + multi_bounce;
                    raw[idx] = val;
                    if val > peak {
                        peak = val;
                    }
                }
            }
        }
    }

    let inv_peak = 1.0 / peak;
    let dense_f32: Vec<f32> = raw.into_iter().map(|v| (v * inv_peak) as f32).collect();
    (dense_f32, peak as f32)
}

/// End-to-end radiosity-to-`SLGI01` Tensor Train bridge using an explicit optional
/// [`FortranGiApi`] handle.
///
/// Builds the `16 x 16` (`256`-patch) urban canyon radiosity mesh from `height_grid_m`, solves
/// `n_bounces` progressive diffuse radiosity (Fortran 2018 DLL when `api.is_some()`, pure-Rust
/// fallback when `None`), fuses the 5-bounce irradiance & directional gradient into the 4D smooth
/// GI tensor, and compresses it via [`SmoothGiTensorTrain::compress_from_dense`] (`SLGI01`).
pub fn bake_radiosity_to_smooth_gi_tt_with_api(
    api: Option<&FortranGiApi>,
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
    seed: u64,
    n_bounces: usize,
    max_rank: usize,
) -> Result<(SmoothGiTensorTrain, RadiosityResult), String> {
    let mesh = build_canyon_radiosity_mesh(height_grid_m, cell_spacing_m);
    let rad = bake_radiosity_5b_with_api(
        api,
        mesh.n,
        n_bounces.max(1),
        &mesh.pos,
        &mesh.nrm,
        &mesh.area,
        &mesh.albedo,
        &mesh.direct,
    );
    let (fused_dense, peak_scale) =
        fuse_radiosity_into_smooth_gi_4d(height_grid_m, cell_spacing_m, &rad);
    let tt = SmoothGiTensorTrain::compress_from_dense(&fused_dense, peak_scale, seed, max_rank)?;
    Ok((tt, rad))
}

/// End-to-end radiosity-to-`SLGI01` Tensor Train bridge (`sl_f90_radiosity_5b` when optional
/// Fortran 2018 DLL is present and `prefer_fortran == true`, or bit-equivalent pure-Rust fallback).
pub fn bake_radiosity_to_smooth_gi_tt(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
    seed: u64,
    n_bounces: usize,
    max_rank: usize,
    prefer_fortran: bool,
) -> Result<(SmoothGiTensorTrain, RadiosityResult), String> {
    let api = if prefer_fortran {
        fortran_gi_api()
    } else {
        None
    };
    bake_radiosity_to_smooth_gi_tt_with_api(
        api,
        height_grid_m,
        cell_spacing_m,
        seed,
        n_bounces,
        max_rank,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestScene {
        n_patches: usize,
        pos: Vec<f64>,
        nrm: Vec<f64>,
        area: Vec<f64>,
        albedo: Vec<f64>,
        direct: Vec<f64>,
        n_probes: usize,
        probe_pos: Vec<f64>,
    }

    /// Synthesize a closed 6-wall architectural room (3x3 patches per face = 54 patches)
    /// with sunlit warm stone floor + colored plaster walls and 8 interior 3D probes.
    fn build_courtyard_room_scene() -> TestScene {
        let grid = 3_usize;
        let face_patches = grid * grid;
        let n_patches = 6 * face_patches;
        let mut pos = vec![0.0_f64; 3 * n_patches];
        let mut nrm = vec![0.0_f64; 3 * n_patches];
        let mut area = vec![0.0_f64; n_patches];
        let mut albedo = vec![0.0_f64; 3 * n_patches];
        let mut direct = vec![0.0_f64; 3 * n_patches];

        let size = 6.0_f64;
        let step = size / (grid as f64);
        let patch_area = step * step;

        let mut idx = 0_usize;
        for face in 0..6 {
            for v in 0..grid {
                for u in 0..grid {
                    let a = -3.0 + (u as f64 + 0.5) * step;
                    let b = -3.0 + (v as f64 + 0.5) * step;
                    let (p, n_vec, alb, dir) = match face {
                        // Floor (y = 0, normal +Y): sunlit warm limestone
                        0 => (
                            [a, 0.0, b],
                            [0.0, 1.0, 0.0],
                            [0.68, 0.62, 0.52],
                            [3.6, 3.1, 2.4],
                        ),
                        // Ceiling (y = 6, normal -Y): limewash plaster
                        1 => (
                            [a, 6.0, b],
                            [0.0, -1.0, 0.0],
                            [0.74, 0.72, 0.68],
                            [0.18, 0.22, 0.30],
                        ),
                        // Left wall (x = -3, normal +X): terracotta ochre
                        2 => (
                            [-3.0, 3.0 + b, a],
                            [1.0, 0.0, 0.0],
                            [0.72, 0.34, 0.24],
                            [0.95, 0.65, 0.45],
                        ),
                        // Right wall (x = +3, normal -X): sage stone
                        3 => (
                            [3.0, 3.0 + b, a],
                            [-1.0, 0.0, 0.0],
                            [0.28, 0.56, 0.38],
                            [0.40, 0.55, 0.48],
                        ),
                        // Back wall (z = -3, normal +Z): cool slate
                        4 => (
                            [a, 3.0 + b, -3.0],
                            [0.0, 0.0, 1.0],
                            [0.44, 0.50, 0.62],
                            [0.55, 0.60, 0.72],
                        ),
                        // Front wall (z = +3, normal -Z): cream facade
                        _ => (
                            [a, 3.0 + b, 3.0],
                            [0.0, 0.0, -1.0],
                            [0.66, 0.64, 0.58],
                            [0.25, 0.25, 0.28],
                        ),
                    };
                    pos[idx] = p[0];
                    pos[n_patches + idx] = p[1];
                    pos[2 * n_patches + idx] = p[2];

                    nrm[idx] = n_vec[0];
                    nrm[n_patches + idx] = n_vec[1];
                    nrm[2 * n_patches + idx] = n_vec[2];

                    area[idx] = patch_area;

                    albedo[idx] = alb[0];
                    albedo[n_patches + idx] = alb[1];
                    albedo[2 * n_patches + idx] = alb[2];

                    direct[idx] = dir[0];
                    direct[n_patches + idx] = dir[1];
                    direct[2 * n_patches + idx] = dir[2];

                    idx += 1;
                }
            }
        }

        let probe_coords: [[f64; 3]; 8] = [
            [-1.4, 1.5, -1.4],
            [1.4, 1.5, -1.4],
            [-1.4, 1.5, 1.4],
            [1.4, 1.5, 1.4],
            [-1.2, 4.2, -1.2],
            [1.2, 4.2, -1.2],
            [-1.2, 4.2, 1.2],
            [1.2, 4.2, 1.2],
        ];
        let n_probes = probe_coords.len();
        let mut probe_pos = vec![0.0_f64; 3 * n_probes];
        for (p, coord) in probe_coords.iter().enumerate() {
            probe_pos[p] = coord[0];
            probe_pos[n_probes + p] = coord[1];
            probe_pos[2 * n_probes + p] = coord[2];
        }

        TestScene {
            n_patches,
            pos,
            nrm,
            area,
            albedo,
            direct,
            n_probes,
            probe_pos,
        }
    }

    #[test]
    fn default_rust_fallback_preserves_monotonic_5b_energy_and_finite_gradients() {
        let scene = build_courtyard_room_scene();
        let res = bake_radiosity_5b(
            scene.n_patches,
            5,
            &scene.pos,
            &scene.nrm,
            &scene.area,
            &scene.albedo,
            &scene.direct,
            false,
        );
        assert!(!res.used_fortran, "prefer_fortran=false must run pure Rust");
        assert_eq!(res.bounce_rgb.len(), 3 * scene.n_patches);
        assert_eq!(res.grad_xyz.len(), 3 * scene.n_patches);
        assert_eq!(res.bounce_energy.len(), 5);

        assert!(
            res.bounce_energy[0] > 0.0 && res.bounce_energy[0].is_finite(),
            "first bounce energy must be positive and finite: {:?}",
            res.bounce_energy
        );
        for b in 0..4 {
            assert!(
                res.bounce_energy[b + 1] > 0.0 && res.bounce_energy[b + 1] < res.bounce_energy[b],
                "bounce energy must decay strictly monotonically across 5 bounces: {:?}",
                res.bounce_energy
            );
        }

        for &v in &res.bounce_rgb {
            assert!(v.is_finite() && v >= 0.0, "invalid bounce value: {v}");
        }
        for i in 0..scene.n_patches {
            let gx = res.grad_xyz[i];
            let gy = res.grad_xyz[scene.n_patches + i];
            let gz = res.grad_xyz[2 * scene.n_patches + i];
            assert!(gx.is_finite() && gy.is_finite() && gz.is_finite());
            let norm = (gx * gx + gy * gy + gz * gz).sqrt();
            assert!(norm <= 1.0 + 1e-6, "gradient norm exceeded 1.0: {norm}");
        }

        // Verify pure-Rust 6-lobe ambient cubes are finite and non-trivial.
        let total_rad: Vec<f64> = scene
            .direct
            .iter()
            .zip(res.bounce_rgb.iter())
            .map(|(&d, &b)| d + b)
            .collect();
        let (cubes, used_f90) = bake_ambient_cubes(
            scene.n_probes,
            scene.n_patches,
            &scene.probe_pos,
            &scene.pos,
            &scene.nrm,
            &scene.area,
            &total_rad,
            false,
        );
        assert!(!used_f90);
        assert_eq!(cubes.len(), scene.n_probes * 18);
        assert!(cubes.iter().all(|v| v.is_finite() && *v >= 0.0));
        let sum: f64 = cubes.iter().sum();
        assert!(sum > 1.0, "ambient cubes must integrate non-zero radiance");
    }

    #[test]
    fn live_optional_fortran_2018_dll_compiles_loads_and_matches_rust_within_1e13() {
        let gfortran = Path::new(r"D:\Strawberry\c\bin\gfortran.exe");
        if !gfortran.exists() {
            println!(
                "[art_baker fortran_gi] skipping live gfortran DLL compile test ({} absent)",
                gfortran.display()
            );
            return;
        }

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir =
            std::env::temp_dir().join(format!("sl_f90_gi_{}_{}", std::process::id(), nanos));
        let out_dll = temp_dir.join(default_lib_filename());

        let compiled = compile_optional_fortran_dll(gfortran, &out_dll)
            .expect("compile_optional_fortran_dll must compile afterlight_radiosity.f90 cleanly");
        assert_eq!(compiled, out_dll);

        // Confirm no stray .mod file polluted the crate directory.
        assert!(
            !Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("sl_afterlight_radiosity.mod")
                .exists(),
            "stray .mod file must never pollute CARGO_MANIFEST_DIR"
        );

        let scene = build_courtyard_room_scene();
        let rust_rad = bake_radiosity_5b_with_api(
            None,
            scene.n_patches,
            5,
            &scene.pos,
            &scene.nrm,
            &scene.area,
            &scene.albedo,
            &scene.direct,
        );
        assert!(!rust_rad.used_fortran);

        let total_rad: Vec<f64> = scene
            .direct
            .iter()
            .zip(rust_rad.bounce_rgb.iter())
            .map(|(&d, &b)| d + b)
            .collect();
        let (rust_cubes, rust_cubes_f90) = bake_ambient_cubes_with_api(
            None,
            scene.n_probes,
            scene.n_patches,
            &scene.probe_pos,
            &scene.pos,
            &scene.nrm,
            &scene.area,
            &total_rad,
        );
        assert!(!rust_cubes_f90);

        {
            let api = load_fortran_gi_from_path(&compiled)
                .expect("load_fortran_gi_from_path must load compiled Fortran DLL");
            assert_eq!(api.version, EXPECTED_FORTRAN_GI_VERSION);

            let f90_rad = bake_radiosity_5b_with_api(
                Some(&api),
                scene.n_patches,
                5,
                &scene.pos,
                &scene.nrm,
                &scene.area,
                &scene.albedo,
                &scene.direct,
            );
            assert!(f90_rad.used_fortran);

            let max_bounce_diff = rust_rad
                .bounce_rgb
                .iter()
                .zip(f90_rad.bounce_rgb.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            let max_grad_diff = rust_rad
                .grad_xyz
                .iter()
                .zip(f90_rad.grad_xyz.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            let max_energy_diff = rust_rad
                .bounce_energy
                .iter()
                .zip(f90_rad.bounce_energy.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);

            let f90_total_rad: Vec<f64> = scene
                .direct
                .iter()
                .zip(f90_rad.bounce_rgb.iter())
                .map(|(&d, &b)| d + b)
                .collect();
            let (f90_cubes, f90_cubes_used) = bake_ambient_cubes_with_api(
                Some(&api),
                scene.n_probes,
                scene.n_patches,
                &scene.probe_pos,
                &scene.pos,
                &scene.nrm,
                &scene.area,
                &f90_total_rad,
            );
            assert!(f90_cubes_used);

            let max_cubes_diff = rust_cubes
                .iter()
                .zip(f90_cubes.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);

            println!(
                "[art_baker fortran_gi LIVE DLL] version={} bounce_diff={:.3e} grad_diff={:.3e} energy_diff={:.3e} cubes_diff={:.3e} bounce_energy={:?}",
                api.version,
                max_bounce_diff,
                max_grad_diff,
                max_energy_diff,
                max_cubes_diff,
                f90_rad.bounce_energy,
            );

            assert!(
                max_bounce_diff < 1e-13,
                "radiosity bounce parity exceeded 1e-13: {max_bounce_diff:.3e}"
            );
            assert!(
                max_grad_diff < 1e-13,
                "radiosity gradient parity exceeded 1e-13: {max_grad_diff:.3e}"
            );
            assert!(
                max_energy_diff < 1e-13,
                "radiosity energy parity exceeded 1e-13: {max_energy_diff:.3e}"
            );
            assert!(
                max_cubes_diff < 1e-13,
                "ambient cubes parity exceeded 1e-13: {max_cubes_diff:.3e}"
            );
        }

        // `api` dropped -> DLL unloaded via FreeLibrary/dlclose; clean up temp artifacts.
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn bake_radiosity_to_smooth_gi_tt_preserves_slgi01_gates_and_fortran_rust_parity() {
        use crate::tensor_field::{
            DEFAULT_TT_BOND_RANK, MAX_AMORTIZED_FMAS, MAX_PACKED_SLGI_BYTES,
            synthesize_urban_canyon_height_grid,
        };

        let seed = 573_114_u64;
        let heights = synthesize_urban_canyon_height_grid(seed);

        // 1. Default Rust bridge (prefer_fortran = false).
        let (tt_rust, rad_rust) =
            bake_radiosity_to_smooth_gi_tt(&heights, 40.0, seed, 5, DEFAULT_TT_BOND_RANK, false)
                .expect("bake_radiosity_to_smooth_gi_tt (Rust fallback)");
        assert!(!rad_rust.used_fortran);
        assert_eq!(rad_rust.bounce_energy.len(), 5);
        assert!(
            rad_rust.bounce_energy[0] > 0.0,
            "canyon radiosity must produce non-zero 1st bounce energy"
        );
        for b in 0..4 {
            assert!(
                rad_rust.bounce_energy[b + 1] < rad_rust.bounce_energy[b]
                    && rad_rust.bounce_energy[b + 1] > 0.0,
                "canyon 5-bounce energy must decay monotonically: {:?}",
                rad_rust.bounce_energy
            );
        }

        let (fused_rust_dense, _) = fuse_radiosity_into_smooth_gi_4d(&heights, 40.0, &rad_rust);
        let metrics_rust = tt_rust.evaluate_accuracy(&fused_rust_dense);
        assert!(
            metrics_rust.packed_bytes <= MAX_PACKED_SLGI_BYTES,
            "SLGI01 packed_bytes {} exceeded {MAX_PACKED_SLGI_BYTES}",
            metrics_rust.packed_bytes
        );
        assert!(
            metrics_rust.compression_ratio >= 16.0,
            "SLGI01 compression_ratio {:.2}x < 16.0x",
            metrics_rust.compression_ratio
        );
        assert!(
            metrics_rust.rmse_pct < 0.50,
            "SLGI01 fused radiosity RMSE {:.4}% >= 0.50%",
            metrics_rust.rmse_pct
        );
        assert!(
            metrics_rust.psnr_db > 46.0,
            "SLGI01 fused radiosity PSNR {:.2} dB <= 46.0 dB",
            metrics_rust.psnr_db
        );
        assert!(metrics_rust.amortized_fmas <= MAX_AMORTIZED_FMAS);

        let slgi_rust_blob = tt_rust.to_slgi01_bytes();
        let decoded = SmoothGiTensorTrain::from_slgi01_bytes(&slgi_rust_blob)
            .expect("SLGI01 round-trip decode for radiosity-fused TT");
        assert_eq!(decoded, tt_rust);

        println!(
            "[art_baker radiosity->SLGI01 Rust] seed={seed} packed={} B ratio={:.2}x rmse={:.4}% psnr={:.2} dB blake3={}",
            metrics_rust.packed_bytes,
            metrics_rust.compression_ratio,
            metrics_rust.rmse_pct,
            metrics_rust.psnr_db,
            &metrics_rust.blake3_hex[..16],
        );

        // 2. End-to-end live Fortran 2018 DLL vs pure-Rust parity (< 1e-13) when gfortran exists.
        let gfortran = Path::new(r"D:\Strawberry\c\bin\gfortran.exe");
        if !gfortran.exists() {
            return;
        }

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir =
            std::env::temp_dir().join(format!("sl_f90_tt_{}_{}", std::process::id(), nanos));
        let out_dll = temp_dir.join(default_lib_filename());
        let compiled = compile_optional_fortran_dll(gfortran, &out_dll)
            .expect("compile_optional_fortran_dll for radiosity->SLGI01 test");

        {
            let api = load_fortran_gi_from_path(&compiled)
                .expect("load_fortran_gi_from_path for radiosity->SLGI01 test");
            assert_eq!(api.version, EXPECTED_FORTRAN_GI_VERSION);

            let (tt_f90, rad_f90) = bake_radiosity_to_smooth_gi_tt_with_api(
                Some(&api),
                &heights,
                40.0,
                seed,
                5,
                DEFAULT_TT_BOND_RANK,
            )
            .expect("bake_radiosity_to_smooth_gi_tt_with_api (Fortran DLL)");
            assert!(rad_f90.used_fortran);

            let max_bounce_diff = rad_rust
                .bounce_rgb
                .iter()
                .zip(rad_f90.bounce_rgb.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            let max_grad_diff = rad_rust
                .grad_xyz
                .iter()
                .zip(rad_f90.grad_xyz.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            let max_energy_diff = rad_rust
                .bounce_energy
                .iter()
                .zip(rad_f90.bounce_energy.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);

            assert!(
                max_bounce_diff < 1e-13,
                "radiosity->TT bounce parity exceeded 1e-13: {max_bounce_diff:.3e}"
            );
            assert!(
                max_grad_diff < 1e-13,
                "radiosity->TT gradient parity exceeded 1e-13: {max_grad_diff:.3e}"
            );
            assert!(
                max_energy_diff < 1e-13,
                "radiosity->TT energy parity exceeded 1e-13: {max_energy_diff:.3e}"
            );

            let dense_rust = tt_rust.reconstruct_dense_4d();
            let dense_f90 = tt_f90.reconstruct_dense_4d();
            let max_tt_diff = dense_rust
                .iter()
                .zip(dense_f90.iter())
                .map(|(&a, &b)| (f64::from(a) - f64::from(b)).abs())
                .fold(0.0_f64, f64::max);

            println!(
                "[art_baker radiosity->SLGI01 LIVE F90] bounce_diff={:.3e} grad_diff={:.3e} energy_diff={:.3e} tt_dense_diff={:.3e} blake3_match={}",
                max_bounce_diff,
                max_grad_diff,
                max_energy_diff,
                max_tt_diff,
                tt_rust.blake3_digest() == tt_f90.blake3_digest(),
            );

            assert!(
                max_tt_diff < 1e-13,
                "end-to-end Fortran vs Rust SLGI01 reconstructed tensor diverged: {max_tt_diff:.3e}"
            );
            assert_eq!(tt_rust.to_slgi01_bytes(), tt_f90.to_slgi01_bytes());
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
