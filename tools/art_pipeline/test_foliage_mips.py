"""Small, source-independent cutout tests. No GPU or texture cooker required."""

import unittest

import numpy as np
from PIL import Image

from foliage_mips import spray_levels


class FoliageMipTests(unittest.TestCase):
    def test_birch_has_a_continuous_stem_and_leaves_room_for_filtering_at_both_sizes(self):
        from build_tree_materials import birch_rgba

        coverage = []
        for size in (128, 256):
            alpha = birch_rgba(size)[..., 3] >= 0.36 * 255
            coverage.append(alpha.mean())
            # The mesh attaches at the bottom of the stem. No leaf should
            # end on the top or sides of the sheet.
            foot = alpha[int(size * 0.90):int(size * 0.98), int(size * 0.46):int(size * 0.54)]
            self.assertTrue(foot.any(axis=1).all())
            self.assertFalse(alpha[:size // 64].any())
            self.assertFalse(alpha[:, :size // 10].any())
            self.assertFalse(alpha[:, -size // 7:].any())
            self.assertTrue(0.32 < coverage[-1] < 0.48)
        self.assertAlmostEqual(*coverage, delta=0.025)

    def test_thin_shoots_keep_filtered_coverage_without_feeding_back_the_correction(self):
        y, x = np.mgrid[:128, :128]
        envelope = (x - 64) ** 2 + (y - 64) ** 2 < 57**2
        shoots = ((x - 2 * y) % 17 < 8) | (abs(x - 64) < 3)
        alpha = (envelope & shoots).astype(np.float32)
        flat = np.ones_like(alpha)
        normals = np.dstack((flat * 0, flat * 0, flat))
        for threshold in (0.36, 0.42, 0.45):
            levels = spray_levels(
                normals, alpha, normals, flat, flat, threshold, (0, 0, 0)
            )["Diffuse"]
            self.assertEqual(len(levels), 8)
            for rgba in levels[1:-2]:
                mask = Image.fromarray(rgba[..., 3].astype(np.float32))
                samples = np.asarray(mask.resize((256, 256), Image.Resampling.BILINEAR))
                self.assertAlmostEqual(
                    (samples >= threshold * 255).mean(), alpha.mean(), delta=0.05
                )
            self.assertAlmostEqual(levels[-1][0, 0, 3] / 255, alpha.mean(), delta=1 / 255)

    def test_invisible_texels_do_not_tint_the_spray_and_needle_slope_broadens_gloss(self):
        alpha = np.array([[1, 1], [0, 0]], dtype=np.float32)
        rgb = np.dstack((1 - alpha, alpha, 1 - alpha))
        normals = np.array([[[0.8, 0, 0.6], [-0.8, 0, 0.6]],
                            [[0.6, 0, 0.8], [0.6, 0, 0.8]]], dtype=np.float32)
        mips = spray_levels(rgb, alpha, normals, alpha * 0.8, alpha * 0.5, 0.42, (1, 0, 1))
        np.testing.assert_array_equal(mips["Diffuse"][-1][0, 0], [0, 255, 0, 128])
        np.testing.assert_array_equal(mips["nor_gl"][-1][0, 0], [128, 128, 255, 255])
        occlusion, roughness, metal, _ = mips["arm"][-1][0, 0]
        self.assertEqual((occlusion, metal), (204, 0))
        self.assertGreater(roughness, mips["arm"][0][0, 0, 1])
