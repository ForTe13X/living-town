! ============================================================================
! Survival Lab — Optional Offline Fortran 2018 Multi-Bounce Diffuse Radiosity
! & 3D 6-Lobe Ambient Cube Probe Baker (`ISO_C_BINDING`)
!
! Compiles with zero warnings under GCC gfortran:
!   gfortran -O3 -march=native -funroll-loops -fno-math-errno -fno-trapping-math
!     -Wall -Wextra -Werror -shared -static -J <mod_dir>
!     afterlight_radiosity.f90 -o <out_dll>
! ============================================================================
module sl_afterlight_radiosity
  use, intrinsic :: iso_c_binding, only: c_int, c_double
  implicit none
  private

  public :: sl_f90_version
  public :: sl_f90_radiosity_5b
  public :: sl_f90_ambient_cubes

contains

  integer(c_int) function sl_f90_version() bind(C, name="sl_f90_version")
    sl_f90_version = 20261225_c_int
  end function sl_f90_version

  ! ==========================================================================
  ! 1. MULTI-BOUNCE PROGRESSIVE DIFFUSE RADIOSITY SOLVER
  !    Computes hemisphere patch-to-patch form factors F(j, i) with strict
  !    energy conservation (sum_j F(j, i) <= 1.0), iterates `n_bounces`
  !    diffuse bounces, records per-bounce total flux, and computes signed
  !    incoming irradiance gradients per patch.
  !
  !    Column-major SoA layout:
  !      pos(n, 3), nrm(n, 3), area(n), albedo(n, 3), direct(n, 3)
  !    Outputs:
  !      out_bounce(n, 3)        - accumulated indirect GI (bounces 1..n_bounces)
  !      out_grad(n, 3)          - normalized incoming irradiance gradient
  !      out_bounce_energy(nb)   - total area-weighted flux per bounce
  ! ==========================================================================
  subroutine sl_f90_radiosity_5b( &
      n, n_bounces, pos, nrm, area, albedo, direct, &
      out_bounce, out_grad, out_bounce_energy) &
      bind(C, name="sl_f90_radiosity_5b")
    integer(c_int), value :: n, n_bounces
    real(c_double), intent(in) :: pos(n, 3), nrm(n, 3), area(n)
    real(c_double), intent(in) :: albedo(n, 3), direct(n, 3)
    real(c_double), intent(out) :: out_bounce(n, 3), out_grad(n, 3)
    real(c_double), intent(out) :: out_bounce_energy(n_bounces)

    real(c_double), parameter :: PI_D = 3.14159265358979323846_c_double
    real(c_double), allocatable :: ff(:, :), rad(:, :), nxt(:, :)
    real(c_double), allocatable :: gx(:), gy(:), gz(:)
    integer :: i, j, b
    real(c_double) :: px, py, pz, nx, ny, nz
    real(c_double) :: dx, dy, dz, r2, inv_r, ci, cj, fval, rsum, inv_s
    real(c_double) :: inc_r, inc_g, inc_b, lum_j, w_j, e_b, gnorm

    if (n <= 0_c_int) return

    allocate(ff(n, n), rad(n, 3), nxt(n, 3), gx(n), gy(n), gz(n))

    ! Build hemisphere form-factor matrix F(j, i) so inner loop over j is unit-stride.
    do i = 1, n
      px = pos(i, 1); py = pos(i, 2); pz = pos(i, 3)
      nx = nrm(i, 1); ny = nrm(i, 2); nz = nrm(i, 3)
      rsum = 0.0_c_double
      do j = 1, n
        if (i == j) then
          ff(j, i) = 0.0_c_double
          cycle
        end if
        dx = pos(j, 1) - px
        dy = pos(j, 2) - py
        dz = pos(j, 3) - pz
        r2 = dx * dx + dy * dy + dz * dz + 0.15_c_double
        inv_r = 1.0_c_double / sqrt(r2)
        ci = (dx * nx + dy * ny + dz * nz) * inv_r
        if (ci <= 0.0_c_double) then
          ff(j, i) = 0.0_c_double
          cycle
        end if
        cj = -(dx * nrm(j, 1) + dy * nrm(j, 2) + dz * nrm(j, 3)) * inv_r
        if (cj <= 0.0_c_double) then
          ff(j, i) = 0.0_c_double
          cycle
        end if
        fval = (ci * cj * area(j)) / (PI_D * r2 + area(j))
        ff(j, i) = fval
        rsum = rsum + fval
      end do
      if (rsum > 1.0_c_double) then
        inv_s = 1.0_c_double / rsum
        do j = 1, n
          ff(j, i) = ff(j, i) * inv_s
        end do
      end if
    end do

    ! Initialize radiosity state from direct lighting.
    do i = 1, n
      rad(i, 1) = direct(i, 1)
      rad(i, 2) = direct(i, 2)
      rad(i, 3) = direct(i, 3)
      out_bounce(i, 1) = 0.0_c_double
      out_bounce(i, 2) = 0.0_c_double
      out_bounce(i, 3) = 0.0_c_double
      gx(i) = 0.0_c_double
      gy(i) = 0.0_c_double
      gz(i) = 0.0_c_double
    end do

    ! Progressive multi-bounce gather (unit-stride column dot products).
    do b = 1, n_bounces
      e_b = 0.0_c_double
      do i = 1, n
        inc_r = 0.0_c_double
        inc_g = 0.0_c_double
        inc_b = 0.0_c_double
        do j = 1, n
          fval = ff(j, i)
          inc_r = inc_r + fval * rad(j, 1)
          inc_g = inc_g + fval * rad(j, 2)
          inc_b = inc_b + fval * rad(j, 3)
        end do
        nxt(i, 1) = inc_r * albedo(i, 1)
        nxt(i, 2) = inc_g * albedo(i, 2)
        nxt(i, 3) = inc_b * albedo(i, 3)
        out_bounce(i, 1) = out_bounce(i, 1) + nxt(i, 1)
        out_bounce(i, 2) = out_bounce(i, 2) + nxt(i, 2)
        out_bounce(i, 3) = out_bounce(i, 3) + nxt(i, 3)
        e_b = e_b + (nxt(i, 1) + nxt(i, 2) + nxt(i, 3)) * area(i) / 3.0_c_double
      end do
      out_bounce_energy(b) = e_b
      do i = 1, n
        rad(i, 1) = nxt(i, 1)
        rad(i, 2) = nxt(i, 2)
        rad(i, 3) = nxt(i, 3)
      end do
    end do

    ! Signed directional irradiance gradient per patch.
    do i = 1, n
      px = pos(i, 1); py = pos(i, 2); pz = pos(i, 3)
      do j = 1, n
        fval = ff(j, i)
        if (fval > 1.0e-7_c_double) then
          lum_j = 0.2126_c_double * (direct(j, 1) + out_bounce(j, 1)) &
                + 0.7152_c_double * (direct(j, 2) + out_bounce(j, 2)) &
                + 0.0722_c_double * (direct(j, 3) + out_bounce(j, 3))
          dx = pos(j, 1) - px
          dy = pos(j, 2) - py
          dz = pos(j, 3) - pz
          inv_r = 1.0_c_double / sqrt(dx * dx + dy * dy + dz * dz + 1.0e-4_c_double)
          w_j = fval * lum_j * inv_r
          gx(i) = gx(i) + dx * w_j
          gy(i) = gy(i) + dy * w_j
          gz(i) = gz(i) + dz * w_j
        end if
      end do
      gnorm = sqrt(gx(i) * gx(i) + gy(i) * gy(i) + gz(i) * gz(i)) + 1.0e-6_c_double
      out_grad(i, 1) = gx(i) / gnorm
      out_grad(i, 2) = gy(i) / gnorm
      out_grad(i, 3) = gz(i) / gnorm
    end do

    deallocate(ff, rad, nxt, gx, gy, gz)
  end subroutine sl_f90_radiosity_5b

  ! ==========================================================================
  ! 2. 3D 6-LOBE AMBIENT CUBE PROBE VOLUME BAKER
  !    Integrates direct + multi-bounce patch radiance onto 6 cosine-weighted
  !    cardinal lobes (+X, -X, +Y, -Y, +Z, -Z) at every 3D probe coordinate.
  !    Layout: out_cubes(3, 6, n_probes) -> C-order [probe][lobe][rgb].
  ! ==========================================================================
  subroutine sl_f90_ambient_cubes( &
      n_probes, n_patches, probe_pos, patch_pos, patch_nrm, patch_area, &
      patch_total_rad, out_cubes) &
      bind(C, name="sl_f90_ambient_cubes")
    integer(c_int), value :: n_probes, n_patches
    real(c_double), intent(in) :: probe_pos(n_probes, 3)
    real(c_double), intent(in) :: patch_pos(n_patches, 3), patch_nrm(n_patches, 3)
    real(c_double), intent(in) :: patch_area(n_patches), patch_total_rad(n_patches, 3)
    real(c_double), intent(out) :: out_cubes(3, 6, n_probes)

    real(c_double), parameter :: PI_D = 3.14159265358979323846_c_double
    integer :: p, j
    real(c_double) :: px, py, pz, dx, dy, dz, r2, inv_r, ux, uy, uz, cj, w
    real(c_double) :: rr, rg, rb, pxw, nxw, pyw, nyw, pzw, nzw
    real(c_double) :: c1r, c1g, c1b, c2r, c2g, c2b, c3r, c3g, c3b
    real(c_double) :: c4r, c4g, c4b, c5r, c5g, c5b, c6r, c6g, c6b

    if (n_probes <= 0_c_int) return

    do p = 1, n_probes
      px = probe_pos(p, 1); py = probe_pos(p, 2); pz = probe_pos(p, 3)
      c1r = 0.0_c_double; c1g = 0.0_c_double; c1b = 0.0_c_double
      c2r = 0.0_c_double; c2g = 0.0_c_double; c2b = 0.0_c_double
      c3r = 0.0_c_double; c3g = 0.0_c_double; c3b = 0.0_c_double
      c4r = 0.0_c_double; c4g = 0.0_c_double; c4b = 0.0_c_double
      c5r = 0.0_c_double; c5g = 0.0_c_double; c5b = 0.0_c_double
      c6r = 0.0_c_double; c6g = 0.0_c_double; c6b = 0.0_c_double

      do j = 1, n_patches
        dx = patch_pos(j, 1) - px
        dy = patch_pos(j, 2) - py
        dz = patch_pos(j, 3) - pz
        r2 = dx * dx + dy * dy + dz * dz + 0.25_c_double
        inv_r = 1.0_c_double / sqrt(r2)
        ux = dx * inv_r; uy = dy * inv_r; uz = dz * inv_r
        cj = max(0.0_c_double, &
                 -(ux * patch_nrm(j, 1) + uy * patch_nrm(j, 2) + uz * patch_nrm(j, 3)))
        w = (cj * patch_area(j)) / (PI_D * r2 + patch_area(j))
        rr = patch_total_rad(j, 1) * w
        rg = patch_total_rad(j, 2) * w
        rb = patch_total_rad(j, 3) * w

        pxw = max(0.0_c_double,  ux); nxw = max(0.0_c_double, -ux)
        pyw = max(0.0_c_double,  uy); nyw = max(0.0_c_double, -uy)
        pzw = max(0.0_c_double,  uz); nzw = max(0.0_c_double, -uz)

        c1r = c1r + rr * pxw; c1g = c1g + rg * pxw; c1b = c1b + rb * pxw
        c2r = c2r + rr * nxw; c2g = c2g + rg * nxw; c2b = c2b + rb * nxw
        c3r = c3r + rr * pyw; c3g = c3g + rg * pyw; c3b = c3b + rb * pyw
        c4r = c4r + rr * nyw; c4g = c4g + rg * nyw; c4b = c4b + rb * nyw
        c5r = c5r + rr * pzw; c5g = c5g + rg * pzw; c5b = c5b + rb * pzw
        c6r = c6r + rr * nzw; c6g = c6g + rg * nzw; c6b = c6b + rb * nzw
      end do

      out_cubes(1, 1, p) = c1r; out_cubes(2, 1, p) = c1g; out_cubes(3, 1, p) = c1b
      out_cubes(1, 2, p) = c2r; out_cubes(2, 2, p) = c2g; out_cubes(3, 2, p) = c2b
      out_cubes(1, 3, p) = c3r; out_cubes(2, 3, p) = c3g; out_cubes(3, 3, p) = c3b
      out_cubes(1, 4, p) = c4r; out_cubes(2, 4, p) = c4g; out_cubes(3, 4, p) = c4b
      out_cubes(1, 5, p) = c5r; out_cubes(2, 5, p) = c5g; out_cubes(3, 5, p) = c5b
      out_cubes(1, 6, p) = c6r; out_cubes(2, 6, p) = c6g; out_cubes(3, 6, p) = c6b
    end do
  end subroutine sl_f90_ambient_cubes

end module sl_afterlight_radiosity
