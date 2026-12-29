"""Mip chains for cutout foliage drawn in sRGB, with linear PBR channels."""

import numpy as np
from PIL import Image


def _filtered_scale(alpha, coverage, cutoff):
    """Measure between texels as well as at their centres.

    Thin shoots have many more filtered edges than an opaque sheet. Scale
    only the exported mask, never the weights used by the following mip.
    Bound the correction once the footprint is smaller than one texel.
    """
    side = alpha.shape[0]
    if side < 2 or not 0.0 < coverage < 1.0:
        return 1.0
    grid = max(32, min(side * 4, 2048))
    samples = Image.fromarray(alpha).resize((grid, grid), Image.Resampling.BILINEAR)
    edge = float(np.quantile(np.asarray(samples), 1.0 - coverage))
    scale = min(1.45, max(0.64, cutoff / max(0.03, edge)))
    if side > 16:
        return scale

    # At very low resolution, a single code value can move most of a
    # fragment footprint across the cutout threshold. Check the two adjacent
    # values as well, including the option of leaving a flat mask alone.
    def error(s):
        encoded = np.clip(np.rint(alpha * s * 255), 0, 255)
        sample = Image.fromarray(encoded).resize((64, 64), Image.Resampling.BILINEAR)
        return abs(float((np.asarray(sample) >= 255 * cutoff).mean()) - coverage)

    step = 1 / (255 * max(0.03, edge))
    return min((1.0, scale, max(0.64, scale - step), min(1.45, scale + step)), key=error)


def spray_from_rgba(
    rgba_u8: np.ndarray,
    roughness: float,
    alpha_cutoff: float,
) -> dict[str, list[np.ndarray]]:
    """Create a colour cutout and synthesize surface maps from a painted spray."""
    from build_ground_soils import srgb_to_linear

    size = rgba_u8.shape[0]
    pix = rgba_u8.astype(np.float32) / 255.0
    rgb_lin = srgb_to_linear(pix[..., :3])
    alpha = pix[..., 3]
    luma = rgb_lin @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    # Derive subtle leaf-vein height for normal/AO without distorting cutout silhouette
    height = luma * 0.004 * alpha
    grad = size / 2.0
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * grad
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * grad
    n = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    ao = np.clip(0.76 + 0.24 * luma, 0.65, 1.0)
    r_cur = np.clip(roughness + (0.45 - luma) * 0.10, 0.55, 0.98)

    return spray_levels(rgb_lin, alpha, n, ao, r_cur, alpha_cutoff, (0.17, 0.22, 0.067))


def spray_levels(rgb, alpha, normals, ao, roughness, cutoff, background):
    """Filter linear surface properties over covered fragments only.

    The final two channels accumulate occlusion and squared roughness.
    Normal variation increases roughness when several needles share a texel.
    """
    size = alpha.shape[0]
    if size <= 0 or alpha.shape != (size, size) or size & (size - 1):
        raise ValueError("Expected a square power-of-two alpha mask")
    if not 0.0 < cutoff < 1.0:
        raise ValueError("Cutout threshold must fall inside the unit interval")
    coverage = float((alpha >= cutoff).mean())
    data = np.dstack((rgb, normals, ao, roughness ** 2)).astype(np.float32, copy=False)
    data *= alpha[..., None]
    default = np.array([*background, 0, 0, 1, 1, 1], dtype=np.float32)
    levels = {"Diffuse": [], "nor_gl": [], "arm": []}

    def encode(key, *channels):
        values = np.dstack(channels)
        np.clip(values, 0, 1, out=values)
        levels[key].append(np.rint(values * 255).astype(np.uint8))

    while True:
        side = alpha.shape[0]
        surface = np.broadcast_to(default, data.shape).copy()
        np.divide(data, alpha[..., None], out=surface, where=alpha[..., None] > 1e-6)
        colour = surface[..., :3].clip(0, 1)
        srgb = np.where(
            colour <= 0.0031308, colour * 12.92, 1.055 * colour ** (1 / 2.4) - 0.055
        )
        scale = 1.0 if side == size else _filtered_scale(alpha, coverage, cutoff)
        encode("Diffuse", srgb, alpha * scale)

        normal = surface[..., 3:6]
        length = np.linalg.norm(normal, axis=2).clip(1e-4, 1)
        normal = normal / length[..., None]
        normal[length <= 1e-4] = (0, 0, 1)
        variance = ((1 - length) / (2 * np.maximum(length, 0.25))).clip(0, 0.5)
        rough = np.sqrt(np.clip(surface[..., 7] + variance, 0.0016, 1))
        opaque = np.ones_like(alpha)
        encode("nor_gl", normal * 0.5 + 0.5, opaque)
        encode("arm", surface[..., 6], rough, np.zeros_like(alpha), opaque)

        if side == 1:
            return levels
        half = side // 2
        alpha = alpha.reshape(half, 2, half, 2).mean(axis=(1, 3))
        data = data.reshape(half, 2, half, 2, -1).mean(axis=(1, 3))
