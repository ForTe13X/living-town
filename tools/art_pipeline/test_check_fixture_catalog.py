"""Run with Python unittest discovery from tools/art_pipeline."""

import json
import math
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest

import numpy as np
from PIL import Image

from check_fixture_catalog import audit_all_glbs, check_catalog, main as catalog_main, scene_triangles
from check_normal_polarity import check_mipmaps, check_normal_polarity
from ktx2_io import flip_ktx2_green, write_ktx2


def encode_fixture(vertices, nodes=None, indices=None):
    binary = b''.join(struct.pack('<fffI', *v, 0) for v in vertices)
    view = {'buffer': 0, 'byteLength': len(binary), 'byteStride': 16}
    access = {'bufferView': 0, 'componentType': 5126, 'type': 'VEC3', 'count': len(vertices)}
    primitive = {'attributes': {'POSITION': 0}}
    doc = {
        'asset': {'version': '2.0'},
        'scene': 1,
        'scenes': [{'nodes': [0]}, {'nodes': [1]}],
        'nodes': nodes or [{'mesh': 0}, {'mesh': 0, 'translation': [50, 50, 50]}],
        'meshes': [{'primitives': [primitive]}],
        'bufferViews': [view],
        'accessors': [access],
    }
    if indices is not None:
        primitive['indices'] = 1
        doc['bufferViews'].append({'buffer': 0, 'byteOffset': len(binary), 'byteLength': len(indices)})
        doc['accessors'].append({'bufferView': 1, 'componentType': 5121, 'type': 'SCALAR',
                                 'count': len(indices)})
        binary += bytes(indices)
    doc['buffers'] = [{'byteLength': len(binary)}]
    binary += b'\0' * (-len(binary) % 4)
    payload = json.dumps(doc).encode('utf-8')
    payload += b' ' * (-len(payload) % 4)
    chunks = struct.pack('<I4s', len(payload), b'JSON') + payload
    chunks += struct.pack('<I4s', len(binary), b'BIN\0') + binary
    return struct.pack('<4sII', b'glTF', 2, len(chunks) + 12) + chunks


def plane(y, reach=1):
    a, b, c, d = ((-reach, y, -reach), (-reach, y, reach), (reach, y, reach), (reach, y, -reach))
    return a, b, c, a, c, d


class FixtureCatalogTest(unittest.TestCase):
    def check(self, binary, bounds, center, size, budget):
        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            (assets / 'mock.glb').write_bytes(binary)
            return check_catalog(assets, {
                'schema_version': 1,
                'families': {'exam': {
                    'bounds': {'min': bounds[0], 'max': bounds[1]},
                    'supports': {'stock': {'center': center, 'size': size}},
                    'tiers': {'base': {'model': 'mock.glb', 'max_triangles': budget}},
                }},
            })

    def test_checks_scene_zero_and_applies_parent_matrix_and_trs(self):
        half = math.sqrt(0.5)
        nodes = [
            {'children': [2], 'translation': [3, 0, -4]},
            {'mesh': 0, 'translation': [50, 50, 50]},
            {'children': [3], 'matrix': [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -1, 0, 1, 1]},
            {'mesh': 0, 'rotation': [0, half, 0, half], 'scale': [2, 1, 0.5]},
        ]
        model = encode_fixture(plane(0) + plane(0.8), nodes, range(12))
        output = self.check(model, ([1.45, 0, -5], [2.6, 0.85, -1]), [2, 0.8, -3], [1, 4], 4)
        self.assertTrue(output['passed'], output['errors'])
        support = output['families']['exam']['base']['supports']['stock']
        self.assertEqual(support['samples'], 441)
        self.assertAlmostEqual(support['height_range'][0], 0.8)

    def test_raised_obstruction_and_complexity_budget_are_reported(self):
        model = encode_fixture(plane(0) + plane(0.8) + plane(1, 0.2))
        output = self.check(model, ([-1, 0, -1], [1, 1, 1]), [0, 0.8, 0], [1.6, 1.6], 4)
        self.assertFalse(output['passed'])
        row = output['families']['exam']['base']
        self.assertEqual(row['triangles'], 6)
        self.assertEqual(row['errors'][0], '6 triangles exceed budget 4')
        self.assertGreater(row['supports']['stock']['outside_tolerance'], 0)
        self.assertEqual(row['supports']['stock']['height_range'][1], 1.0)

    def test_rejects_unmeasured_geometry_extensions(self):
        nodes = [{'mesh': 0, 'extensions': {'EXT_mesh_gpu_instancing': {'attributes': {}}}}]
        with self.assertRaisesRegex(ValueError, 'extended.*unsupported'):
            scene_triangles(encode_fixture(plane(0), nodes))

    def test_floor_origin_and_outer_envelope_are_independent(self):
        model = encode_fixture(plane(0.01) + plane(0.8))
        output = self.check(model, ([-0.9, 0, -1], [1, 1, 1]), [0, 0.8, 0], [1.5, 1.5], 4)
        self.assertEqual(len(output['errors']), 2)
        self.assertIn('differs from floor origin', output['errors'][0])
        self.assertIn('X bounds', output['errors'][1])

    def _make_bump_surface(self, size=64):
        y, x = np.mgrid[0:size, 0:size].astype(np.float32)
        cx, cy = size * 0.5, size * 0.5
        height = np.exp(-((x - cx) ** 2 + (y - cy) ** 2) / (2.0 * (size * 0.15) ** 2))
        ao = np.clip(0.65 + 0.34 * height, 0.0, 1.0)
        dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * 4.0
        dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * 4.0
        normal = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
        normal /= np.linalg.norm(normal, axis=2, keepdims=True)
        n_rgba = np.rint(np.clip(normal * 0.5 + 0.5, 0.0, 1.0) * 255.0).astype(np.uint8)
        n_rgba = np.concatenate((n_rgba, np.full((size, size, 1), 255, dtype=np.uint8)), axis=2)
        arm_rgba = np.stack(
            (
                np.rint(ao * 255.0).astype(np.uint8),
                np.full((size, size), 200, dtype=np.uint8),
                np.zeros((size, size), dtype=np.uint8),
                np.full((size, size), 255, dtype=np.uint8),
            ),
            axis=2,
        )
        return n_rgba, arm_rgba

    def _mip_chain(self, rgba):
        levels = [rgba]
        cur = rgba
        while cur.shape[0] > 1:
            h = cur.shape[0] // 2
            cur = cur.reshape(h, 2, h, 2, 4).mean(axis=(1, 3)).round().astype(np.uint8)
            levels.append(cur)
        return levels

    def test_normal_polarity_and_mipmap_checks_detect_inverted_and_truncated(self):
        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            surf = assets / 'kits/surfaces'
            surf.mkdir(parents=True)
            n_rgba, arm_rgba = self._make_bump_surface(64)
            write_ktx2(surf / 'test-bump-nor_gl.ktx2', self._mip_chain(n_rgba), False)
            write_ktx2(surf / 'test-bump-arm.ktx2', self._mip_chain(arm_rgba), False)
            Image.fromarray(n_rgba[..., :3]).save(surf / 'test-png-nor_gl.png')
            Image.fromarray(np.repeat(arm_rgba[..., :1], 3, axis=2)).save(surf / 'test-png-Diffuse.png')

            self.assertTrue(check_normal_polarity(assets)['passed'])
            self.assertTrue(check_mipmaps(assets)['passed'])

            # Flip KTX2 normal map to DirectX (+G = down) and verify rejection
            flip_ktx2_green(surf / 'test-bump-nor_gl.ktx2')
            bad = check_normal_polarity(assets)
            self.assertFalse(bad['passed'])
            self.assertIn('DirectX', bad['errors'][0])

            # Truncate KTX2 mip chain and verify mipmap rejection
            write_ktx2(surf / 'test-bump-arm.ktx2', [arm_rgba], False)
            bad_mips = check_mipmaps(assets)
            self.assertFalse(bad_mips['passed'])
            self.assertIn('mip levels', bad_mips['errors'][0])

    def test_audit_all_glbs_and_cli_flags(self):
        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            models = assets / 'kits/models'
            surf = assets / 'kits/surfaces'
            models.mkdir(parents=True)
            surf.mkdir(parents=True)
            (models / 'prop.glb').write_bytes(encode_fixture(plane(0) + plane(0.8)))
            n_rgba, arm_rgba = self._make_bump_surface(64)
            write_ktx2(surf / 'test-bump-nor_gl.ktx2', self._mip_chain(n_rgba), False)
            write_ktx2(surf / 'test-bump-arm.ktx2', self._mip_chain(arm_rgba), False)
            (assets / 'kits/fixture_catalog.json').write_text(
                json.dumps({
                    'schema_version': 1,
                    'families': {'exam': {
                        'bounds': {'min': [-1.1, 0, -1.1], 'max': [1.1, 1.0, 1.1]},
                        'supports': {'stock': {'center': [0, 0.8, 0], 'size': [1.5, 1.5]}},
                        'tiers': {'base': {'model': 'kits/models/prop.glb', 'max_triangles': 10}},
                    }},
                }),
                encoding='utf-8',
            )
            audit = audit_all_glbs(assets)
            self.assertTrue(audit['passed'])
            self.assertEqual(audit['glbs_checked'], 1)

            receipt = assets / 'receipt.json'
            old_argv = sys.argv
            try:
                sys.argv = [
                    'check_fixture_catalog.py',
                    '--assets', str(assets),
                    '--all', '--check-normals', '--check-mipmaps',
                    '--receipt', str(receipt),
                ]
                rc = catalog_main()
            finally:
                sys.argv = old_argv
            self.assertEqual(rc, 0)
            data = json.loads(receipt.read_text(encoding='utf-8'))
            self.assertTrue(data['passed'])
            self.assertTrue(data['normal_polarity']['passed'])
            self.assertTrue(data['mipmaps']['passed'])
            self.assertTrue(data['all_glbs']['passed'])

    def test_strict_p2_rejects_rgba8_and_accepts_bc7_bc5_ktx2(self):
        from ktx2_io import batch_encode_raw_mips

        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            surf = assets / 'kits/surfaces'
            surf.mkdir(parents=True)
            n_rgba, arm_rgba = self._make_bump_surface(64)
            diff_rgba = np.repeat(arm_rgba[..., :1], 3, axis=2)
            diff_rgba = np.concatenate((diff_rgba, np.full((64, 64, 1), 255, dtype=np.uint8)), axis=2)
            batch_encode_raw_mips(
                [
                    {
                        'format': 'bc7-srgb',
                        'levels': self._mip_chain(diff_rgba),
                        'output': surf / 'test-bc-Diffuse.ktx2',
                        'preserve_alpha': True,
                        'fast': True,
                    },
                    {
                        'format': 'bc5-unorm',
                        'levels': self._mip_chain(n_rgba),
                        'output': surf / 'test-bc-nor_gl.ktx2',
                        'preserve_alpha': False,
                        'fast': True,
                    },
                    {
                        'format': 'bc7-unorm',
                        'levels': self._mip_chain(arm_rgba),
                        'output': surf / 'test-bc-arm.ktx2',
                        'preserve_alpha': False,
                        'fast': True,
                    },
                ],
                zstd_level=6,
            )
            self.assertTrue(check_normal_polarity(assets)['passed'])
            strict_ok = check_mipmaps(assets, strict_p2=True)
            self.assertTrue(strict_ok['passed'], strict_ok['errors'])
            self.assertEqual(strict_ok['rgba8_ktx2'], 0)
            self.assertEqual(strict_ok['bc7_ktx2'], 2)
            self.assertEqual(strict_ok['bc5_ktx2'], 1)

    def test_audit_all_glbs_rejects_oob_node_mesh_and_missing_external_uri(self):
        import struct

        def patch_glb(raw: bytes, mutate) -> bytes:
            size = struct.unpack_from('<I', raw, 12)[0]
            doc = json.loads(raw[20:20 + size].decode('utf-8'))
            mutate(doc)
            jbytes = json.dumps(doc, separators=(',', ':')).encode('utf-8')
            jbytes += b' ' * ((-len(jbytes)) % 4)
            tail = raw[20 + size:]
            total = 12 + 8 + len(jbytes) + len(tail)
            return struct.pack('<4sII', b'glTF', 2, total) + struct.pack('<I4s', len(jbytes), b'JSON') + jbytes + tail

        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            models = assets / 'kits/models'
            models.mkdir(parents=True)
            base_glb = encode_fixture(plane(0) + plane(0.8))

            # 1. Out-of-bounds node.mesh
            def break_node_mesh(doc):
                doc['nodes'].append({'name': 'dangling', 'mesh': 99})

            (models / 'bad-node-mesh.glb').write_bytes(patch_glb(base_glb, break_node_mesh))
            audit = audit_all_glbs(assets)
            self.assertFalse(audit['passed'])
            self.assertTrue(any('nodes[2].mesh' in e for e in audit['errors']), audit['errors'])

            # 2. Missing external image URI on disk
            (models / 'bad-node-mesh.glb').unlink()

            def add_missing_uri(doc):
                doc['images'] = [{'uri': '../shared_pbr/does-not-exist.ktx2'}]

            (models / 'missing-uri.glb').write_bytes(patch_glb(base_glb, add_missing_uri))
            audit2 = audit_all_glbs(assets)
            self.assertFalse(audit2['passed'])
            self.assertTrue(any('missing on disk' in e for e in audit2['errors']), audit2['errors'])

    def test_wave3_hard_gates_reject_color1_bad_tangent_and_manifest_drift(self):
        from check_fixture_catalog import check_style_manifests

        def patch_glb_attrs(raw: bytes, mutate) -> bytes:
            size = struct.unpack_from('<I', raw, 12)[0]
            doc = json.loads(raw[20:20 + size].decode('utf-8'))
            bin_start = 20 + size + 8
            bin_len = struct.unpack_from('<I', raw, 20 + size)[0]
            bin_buf = bytearray(raw[bin_start:bin_start + bin_len])
            mutate(doc, bin_buf)
            doc['buffers'][0]['byteLength'] = len(bin_buf)
            bin_pad = bytes(bin_buf) + b'\0' * (-len(bin_buf) % 4)
            jbytes = json.dumps(doc, separators=(',', ':')).encode('utf-8')
            jbytes += b' ' * ((-len(jbytes)) % 4)
            total = 12 + 8 + len(jbytes) + 8 + len(bin_pad)
            return (
                struct.pack('<4sII', b'glTF', 2, total)
                + struct.pack('<I4s', len(jbytes), b'JSON')
                + jbytes
                + struct.pack('<I4s', len(bin_pad), b'BIN\0')
                + bin_pad
            )

        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            models = assets / 'kits/models'
            models.mkdir(parents=True)
            base_glb = encode_fixture(plane(0) + plane(0.8))

            # 1. Unsupported COLOR_1 attribute must fail
            def add_color1(doc, bin_buf):
                pos_acc = doc['accessors'][0]
                doc['meshes'][0]['primitives'][0]['attributes']['COLOR_1'] = 0
                _ = pos_acc

            (models / 'bad-col1.glb').write_bytes(patch_glb_attrs(base_glb, add_color1))
            audit = audit_all_glbs(assets)
            self.assertFalse(audit['passed'])
            self.assertTrue(any('COLOR_1/2' in e for e in audit['errors']), audit['errors'])
            (models / 'bad-col1.glb').unlink()

            # 2. Zero-length TANGENT must fail
            def add_zero_tangent(doc, bin_buf):
                n_verts = doc['accessors'][0]['count']
                pad = (-len(bin_buf)) % 4
                bin_buf.extend(b'\0' * pad)
                off = len(bin_buf)
                bin_buf.extend(struct.pack('<ffff', 0.0, 0.0, 0.0, 1.0) * n_verts)
                bv_idx = len(doc['bufferViews'])
                doc['bufferViews'].append({'buffer': 0, 'byteOffset': off, 'byteLength': 16 * n_verts})
                acc_idx = len(doc['accessors'])
                doc['accessors'].append({'bufferView': bv_idx, 'componentType': 5126, 'type': 'VEC4', 'count': n_verts})
                doc['meshes'][0]['primitives'][0]['attributes']['TANGENT'] = acc_idx

            (models / 'bad-tan.glb').write_bytes(patch_glb_attrs(base_glb, add_zero_tangent))
            audit2 = audit_all_glbs(assets)
            self.assertFalse(audit2['passed'])
            self.assertTrue(any('TANGENT' in e for e in audit2['errors']), audit2['errors'])
            (models / 'bad-tan.glb').unlink()

            # 3. Drifted coastal.json AABB must fail check_style_manifests
            (models / 'prop.glb').write_bytes(base_glb)
            (assets / 'kits/coastal.json').write_text(
                json.dumps({
                    'schema_version': 1,
                    'styles': {
                        'chair': {'size': [1.0, 0.8, 2.0], 'model': 'kits/models/prop.glb'},
                    },
                }),
                encoding='utf-8',
            )
            sm = check_style_manifests(assets)
            self.assertFalse(sm['passed'])
            self.assertTrue(any('coastal.json:chair' in e for e in sm['errors']), sm['errors'])

    def test_strict_p2_rejects_shared_pbr_dielectric_metallic_leak(self):
        from ktx2_io import batch_encode_raw_mips

        with TemporaryDirectory() as folder:
            assets = Path(folder).resolve()
            sp = assets / 'kits/shared_pbr'
            sp.mkdir(parents=True)
            # Painted-metal ARM with bogus M=38/255 (~0.15) must be rejected under strict_p2!
            bad_arm = np.zeros((64, 64, 4), dtype=np.uint8)
            bad_arm[..., 0] = 240
            bad_arm[..., 1] = 130
            bad_arm[..., 2] = 38
            bad_arm[..., 3] = 255
            batch_encode_raw_mips(
                [{
                    'format': 'bc7-unorm',
                    'levels': self._mip_chain(bad_arm),
                    'output': sp / 'painted-metal-arm.ktx2',
                    'preserve_alpha': False,
                    'fast': True,
                }],
                zstd_level=6,
            )
            res = check_mipmaps(assets, strict_p2=True)
            self.assertFalse(res['passed'])
            self.assertTrue(any('painted-metal-arm.ktx2' in e for e in res['errors']), res['errors'])


if __name__ == '__main__':
    unittest.main()
