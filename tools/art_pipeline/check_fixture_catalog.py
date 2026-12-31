"""Verify fixture-catalog bounds, complexity and work surfaces from GLB scene 0.

Bounds contain transformed vertices referenced by the scene's triangles.
Support receipts sample the highest triangle at each point of an inclusive grid.
"""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import struct
import sys
from urllib.parse import unquote

ART_PIPELINE_DIR = Path(__file__).resolve().parent
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

import numpy as np

from check_normal_polarity import check_mipmaps, check_normal_polarity
from ktx2_io import decode_ktx2_mip0_map, read_ktx2
from hair_base import SCALP_SHAPES


CHAR_VRAM_BUDGET_MIB = 58.0
ALLOWED_CHARACTER_JOINT_COUNTS = {19, 38, 72}
OGC_CLOTH_SLOTS = (13, 16, 22, 24, 25, 30, 32, 34)
LOWER_LEG_BONES = frozenset({
    'L_Shin', 'L_Foot', 'L_Heel', 'L_ToeBase', 'L_ToeTip',
    'R_Shin', 'R_Foot', 'R_Heel', 'R_ToeBase', 'R_ToeTip',
})
RETIRED_DEAD_CHARACTER_GLBS = frozenset({
    'kits/characters/cc0_human_v2_lod0.glb',
    'kits/characters/cc0_human_v2_lod1.glb',
    'kits/characters/modular_wardrobe_v2.glb',
    'kits/characters/humanoid_lod1.glb',
    'kits/models/char_claire_parisian.glb',
    'kits/models/char_elena_alpine.glb',
    'kits/models/char_julien_parisian.glb',
    'kits/models/char_marcus_engineer.glb',
    'kits/models/hero_vivid_27j_10facs.glb',
    'kits/models/explorer-skinned.glb',
    'kits/models/explorer-skinned-v141.glb',
})
GLTF_COMPONENT_SIZES = {5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4}
GLTF_TYPE_COMPONENTS = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT2': 4, 'MAT3': 9, 'MAT4': 16}

MANIFEST_AABB_TOLERANCE_M = 0.005
FLOOR_ORIGIN_TOLERANCE_M = 0.005
# Intentional elevated panels, screen overlays mounted at parent origin, and hinged/lift door leaves
INTENTIONAL_ELEVATED_FLOOR_GAP_MODELS = frozenset({
    'kits/models/bank-divider-panel.glb',
    'kits/models/focal-phosphor.glb',
    'kits/models/home-activity-screen.glb',
    'kits/models/works121-mesh-panel.glb',
    'kits/models/hospital131-lift-left-leaf.glb',
    'kits/models/hospital131-lift-right-leaf.glb',
    'kits/models/partition133-leaf.glb',
})


TOLERANCE_M = 0.001
SUPPORT_GRID = 21
IDENTITY = tuple(tuple(float(row == col) for col in range(4)) for row in range(4))
FORMATS = {5121: 'B', 5123: 'H', 5125: 'I', 5126: 'f'}


def vector(value, size, label):
    if not isinstance(value, list) or len(value) != size or not all(
        type(number) in (int, float) and math.isfinite(number) for number in value
    ):
        raise ValueError(f'{label} must contain {size} finite numbers')
    return value


def item(values, index, label):
    if type(index) is not int or not 0 <= index < len(values):
        raise ValueError(f'invalid {label} index {index!r}')
    return values[index]


def mapping(value, label):
    if not isinstance(value, dict):
        raise ValueError(f'{label} must be an object')
    return value


def node_matrix(node):
    if 'matrix' in node:
        if any(key in node for key in ('translation', 'rotation', 'scale')):
            raise ValueError('node supplies both a matrix and TRS')
        a = vector(node['matrix'], 16, 'node matrix')
        if a[3::4] != [0, 0, 0, 1]:
            raise ValueError('node matrix is not affine')
        return tuple(tuple(a[col * 4 + row] for col in range(4)) for row in range(4))

    offset = vector(node.get('translation', [0, 0, 0]), 3, 'node translation')
    scale = vector(node.get('scale', [1, 1, 1]), 3, 'node scale')
    quat = vector(node.get('rotation', [0, 0, 0, 1]), 4, 'node rotation')
    length = math.hypot(*quat)
    if abs(length - 1) > 0.001:
        raise ValueError('node rotation is not a unit quaternion')
    x, y, z, w = (n / length for n in quat)
    direction = (
        (1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)),
        (2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)),
        (2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)),
    )
    return tuple((*[n * s for n, s in zip(row, scale)], t) for row, t in zip(direction, offset)) + (
        IDENTITY[3],
    )


def glb_payload(data):
    magic, version, length = struct.unpack_from('<4sII', data)
    if (magic, version, length) != (b'glTF', 2, len(data)):
        raise ValueError('expected a complete glTF 2 binary file')
    size, kind = struct.unpack_from('<I4s', data, 12)
    start = 20 + size
    if kind != b'JSON' or size % 4 or start + 8 > len(data):
        raise ValueError('expected the first GLB chunk to be aligned JSON')
    document = mapping(json.loads(data[20:start]), 'GLB JSON')
    if document['asset']['version'] != '2.0':
        raise ValueError('expected glTF asset version 2.0')
    binary_size, kind = struct.unpack_from('<I4s', data, start)
    if kind != b'BIN\0' or binary_size % 4 or start + 8 + binary_size != len(data):
        raise ValueError('expected one complete embedded BIN chunk after JSON')
    if len(document.get('buffers', [])) != 1 or 'uri' in document['buffers'][0]:
        raise ValueError('expected a single embedded geometry buffer')
    declared = document['buffers'][0]['byteLength']
    if type(declared) is not int or not 0 < declared <= binary_size <= declared + 3:
        raise ValueError('embedded buffer length differs from its declaration')
    if document.get('extensionsRequired'):
        raise ValueError('required glTF extensions are unsupported')
    if document.get('animations'):
        raise ValueError('animated geometry is unsupported')
    return document, memoryview(data)[start + 8:start + 8 + declared]


def accessor(document, buffer, index, kind, components, components_allowed):
    access = item(document['accessors'], index, 'accessor')
    component = access['componentType']
    if access['type'] != kind or component not in components_allowed:
        raise ValueError(f'unexpected accessor format for {kind}')
    if access.get('normalized') or 'sparse' in access or access.get('extensions'):
        raise ValueError('normalized, sparse or extended geometry accessors are unsupported')
    view = item(document['bufferViews'], access['bufferView'], 'bufferView')
    if view['buffer'] != 0 or view.get('extensions'):
        raise ValueError('geometry must use the uncompressed embedded buffer')
    record = struct.Struct('<' + FORMATS[component] * components)
    stride = view.get('byteStride', record.size)
    view_start = view.get('byteOffset', 0)
    view_size = view['byteLength']
    offset = access.get('byteOffset', 0)
    count = access['count']
    if any(type(n) is not int for n in (view_start, view_size, stride, offset, count)) or (
        min(view_start, view_size, offset) < 0 or count < 1 or stride < record.size
        or stride % (record.size // components)
        or view_start + view_size > len(buffer)
        or offset + (count - 1) * stride + record.size > view_size
    ):
        raise ValueError('geometry accessor exceeds its buffer view or has an invalid stride')
    return [record.unpack_from(buffer, view_start + offset + row * stride) for row in range(count)]


def scene_triangles(data):
    document, buffer = glb_payload(data)
    scene = mapping(item(document['scenes'], 0, 'scene'), 'scene 0')
    pending = [(index, IDENTITY) for index in scene.get('nodes', [])]
    seen = set()
    triangles = []
    while pending:
        index, parent = pending.pop()
        node = mapping(item(document['nodes'], index, 'node'), f'node {index}')
        if index in seen:
            raise ValueError('scene 0 node is reached twice or forms a cycle')
        if node.get('extensions') or 'skin' in node or 'weights' in node:
            raise ValueError('extended, skinned or morphed scene nodes are unsupported')
        seen.add(index)
        local = node_matrix(node)
        matrix = tuple(tuple(sum(a * b for a, b in zip(row, col)) for col in zip(*local)) for row in parent)
        pending.extend((child, matrix) for child in node.get('children', []))
        if 'mesh' not in node:
            continue
        mesh = item(document['meshes'], node['mesh'], 'mesh')
        for primitive in mesh['primitives']:
            if primitive.get('mode', 4) != 4 or primitive.get('extensions') or primitive.get('targets'):
                raise ValueError('expected ordinary triangle primitives without extensions or morph targets')
            vertices = accessor(document, buffer, primitive['attributes']['POSITION'], 'VEC3', 3, {5126})
            vertices = [tuple(sum(a * b for a, b in zip(row, (*v, 1))) for row in matrix[:3]) for v in vertices]
            if not all(math.isfinite(n) for v in vertices for n in v):
                raise ValueError('transformed vertex position is not finite')
            indices = ([row[0] for row in accessor(document, buffer, primitive['indices'], 'SCALAR', 1,
                                                   {5121, 5123, 5125})]
                       if 'indices' in primitive else range(len(vertices)))
            if len(indices) % 3 or any(i >= len(vertices) for i in indices):
                raise ValueError('triangle index references invalid geometry')
            triangles.extend(tuple(vertices[i] for i in indices[k:k + 3])
                             for k in range(0, len(indices), 3))
    if not triangles:
        raise ValueError('scene 0 contains no triangles')
    return triangles


def projections(triangles):
    for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in triangles:
        dx, dz, ex, ez = bx - ax, bz - az, cx - ax, cz - az
        determinant = dx * ez - dz * ex
        if abs(determinant) >= 1e-12:
            yield ax, ay, az, dx, dz, ex, ez, by - ay, cy - ay, determinant


def highest_at(projected, x, z):
    highest = None
    for ax, ay, az, dx, dz, ex, ez, dy, ey, determinant in projected:
        qx, qz = x - ax, z - az
        u = (qx * ez - qz * ex) / determinant
        v = (dx * qz - dz * qx) / determinant
        if u >= -1e-6 and v >= -1e-6 and u + v <= 1 + 1e-6:
            hit = ay + u * dy + v * ey
            highest = hit if highest is None else max(highest, hit)
    return highest


def check_support(projected, support):
    (x, y, z), (width, depth) = support
    heights = [highest_at(projected, x + width * (u / (SUPPORT_GRID - 1) - 0.5),
                          z + depth * (v / (SUPPORT_GRID - 1) - 0.5))
               for u in range(SUPPORT_GRID) for v in range(SUPPORT_GRID)]
    hit = [h for h in heights if h is not None]
    return {
        'center': [x, y, z],
        'size': [width, depth],
        'samples': len(heights),
        'missed': len(heights) - len(hit),
        'outside_tolerance': sum(abs(h - y) > TOLERANCE_M for h in hit),
        'height_range': [min(hit), max(hit)] if hit else None,
    }


def prepare_family(family):
    mapping(family, 'family')
    lower = vector(family['bounds']['min'], 3, 'bounds min')
    upper = vector(family['bounds']['max'], 3, 'bounds max')
    if abs(lower[1]) > TOLERANCE_M or any(lo >= hi for lo, hi in zip(lower, upper)):
        raise ValueError('bounds must have positive dimensions and a floor origin at Y=0')
    supports = {}
    for name, support in mapping(family['supports'], 'supports').items():
        center = vector(support['center'], 3, f'{name} support center')
        size = vector(support['size'], 2, f'{name} support size')
        if min(size) <= 0:
            raise ValueError(f'{name} support must have positive width and depth')
        supports[name] = center, size
    if not mapping(family['tiers'], 'tiers'):
        raise ValueError('family has no tiers')
    return lower, upper, supports


def check_tier(assets, tier, expected):
    lower, upper, supports = expected
    model = Path(tier['model'])
    path = (assets / model).resolve()
    budget = tier['max_triangles']
    if model.is_absolute() or not path.is_relative_to(assets) or path.suffix.lower() != '.glb':
        raise ValueError('model must be an asset-relative GLB path inside the assets directory')
    if type(budget) is not int or budget < 1:
        raise ValueError('max_triangles must be a positive integer')
    data = path.read_bytes()
    triangles = scene_triangles(data)
    axes = zip(*(vertex for triangle in triangles for vertex in triangle))
    measured = [(min(axis), max(axis)) for axis in axes]
    limits = [(lo, hi) for lo, hi in zip(lower, upper)]
    errors = []
    if abs(measured[1][0]) > TOLERANCE_M:
        errors.append(f'lowest scene Y={measured[1][0]:.6f} m differs from floor origin')
    for name, (lo, hi), (minimum, maximum) in zip('XYZ', measured, limits):
        if lo < minimum - TOLERANCE_M or hi > maximum + TOLERANCE_M:
            errors.append(f'{name} bounds {(lo, hi)!r} exceed envelope {(minimum, maximum)!r}')
    if len(triangles) > budget:
        errors.append(f'{len(triangles)} triangles exceed budget {budget}')
    projected = list(projections(triangles))
    support_receipts = {name: check_support(projected, patch) for name, patch in supports.items()}
    for name, row in support_receipts.items():
        if row['missed'] or row['outside_tolerance']:
            errors.append(f"{name} support has {row['missed']} misses and "
                          f"{row['outside_tolerance']} heights outside tolerance")
    return {'model': model.as_posix(), 'sha256': sha256(data).hexdigest(),
            'triangles': len(triangles), 'max_triangles': budget,
            'bounds': {'min': [axis[0] for axis in measured], 'max': [axis[1] for axis in measured]},
            'supports': support_receipts, 'errors': errors}


CHECK_ERRORS = (KeyError, IndexError, TypeError, ValueError, OSError, OverflowError, struct.error)


def _check_tangent_accessor(document: dict, buffer, acc_idx: int) -> int:
    """Count non-finite or non-unit-length VEC4 tangent entries."""
    tans = accessor(document, buffer, acc_idx, 'VEC4', 4, {5126})
    bad = 0
    for tx, ty, tz, tw in tans:
        if not (math.isfinite(tx) and math.isfinite(ty) and math.isfinite(tz) and math.isfinite(tw)):
            bad += 1
            continue
        length = math.sqrt(tx * tx + ty * ty + tz * tz)
        if abs(length - 1.0) > 0.05 or round(tw, 2) not in (-1.0, 1.0):
            bad += 1
    return bad


def _tex_source_uri(document: dict, tex_info: dict | None) -> str | None:
    if not isinstance(tex_info, dict) or 'index' not in tex_info:
        return None
    textures = document.get('textures', [])
    images = document.get('images', [])
    ti = tex_info['index']
    if not (0 <= ti < len(textures)):
        return None
    tex = textures[ti]
    src = tex.get('extensions', {}).get('KHR_texture_basisu', {}).get('source', tex.get('source'))
    if src is None or not (0 <= src < len(images)):
        return None
    return images[src].get('uri')


def _audit_single_glb(path: Path, assets: Path) -> dict:
    data = path.read_bytes()
    if len(data) < 20:
        raise ValueError('GLB smaller than 20 bytes')
    magic, version, length = struct.unpack_from('<4sII', data)
    if (magic, version, length) != (b'glTF', 2, len(data)):
        raise ValueError('expected a complete glTF 2 binary file')
    size, kind = struct.unpack_from('<I4s', data, 12)
    start = 20 + size
    if kind != b'JSON' or size % 4 or start > len(data):
        raise ValueError('expected aligned JSON chunk')
    document = mapping(json.loads(data[20:start]), 'GLB JSON')
    if document['asset']['version'] != '2.0':
        raise ValueError('expected glTF asset version 2.0')
    buffer = b''
    if start < len(data):
        if start + 8 > len(data):
            raise ValueError('truncated BIN chunk header')
        binary_size, bin_kind = struct.unpack_from('<I4s', data, start)
        if bin_kind != b'BIN\0' or binary_size % 4 or start + 8 + binary_size != len(data):
            raise ValueError('expected complete BIN chunk after JSON')
        buffer = memoryview(data)[start + 8:start + 8 + binary_size]

    scenes = document.get('scenes', [])
    nodes = document.get('nodes', [])
    meshes = document.get('meshes', [])
    skins = document.get('skins', [])
    cameras = document.get('cameras', [])
    materials = document.get('materials', [])
    textures = document.get('textures', [])
    images = document.get('images', [])
    samplers = document.get('samplers', [])
    accessors = document.get('accessors', [])
    buffer_views = document.get('bufferViews', [])
    buffers = document.get('buffers', [])

    if 'scene' in document:
        item(scenes, document['scene'], 'scene')
    for si, sc in enumerate(scenes):
        for ni in sc.get('nodes', []):
            item(nodes, ni, f'scenes[{si}].nodes')

    for ni, node in enumerate(nodes):
        if 'mesh' in node:
            item(meshes, node['mesh'], f'nodes[{ni}].mesh')
        if 'skin' in node:
            item(skins, node['skin'], f'nodes[{ni}].skin')
        if 'camera' in node:
            item(cameras, node['camera'], f'nodes[{ni}].camera')
        for ci in node.get('children', []):
            item(nodes, ci, f'nodes[{ni}].children')
        extras = node.get('extras')
        if isinstance(extras, dict) and isinstance(extras.get('lods'), list):
            for li, lod in enumerate(extras['lods']):
                if isinstance(lod, dict) and 'mesh' in lod:
                    item(meshes, lod['mesh'], f'nodes[{ni}].extras.lods[{li}].mesh')

    for si, sk in enumerate(skins):
        joints = sk.get('joints', [])
        for ji in joints:
            item(nodes, ji, f'skins[{si}].joints')
        if 'skeleton' in sk:
            item(nodes, sk['skeleton'], f'skins[{si}].skeleton')
        if 'inverseBindMatrices' in sk:
            ibm_acc = item(accessors, sk['inverseBindMatrices'], f'skins[{si}].inverseBindMatrices')
            if ibm_acc.get('type') != 'MAT4' or ibm_acc.get('componentType') != 5126:
                raise ValueError(f'skins[{si}].inverseBindMatrices must be f32 MAT4')
            if type(ibm_acc.get('count')) is not int or ibm_acc['count'] < len(joints):
                raise ValueError(f'skins[{si}].inverseBindMatrices count < joints count')

    for bi, bv in enumerate(buffer_views):
        if 'buffer' in bv:
            item(buffers, bv['buffer'], f'bufferViews[{bi}].buffer')

    for ai, acc in enumerate(accessors):
        if 'bufferView' in acc:
            item(buffer_views, acc['bufferView'], f'accessors[{ai}].bufferView')

    for ti, tex in enumerate(textures):
        if 'source' in tex:
            item(images, tex['source'], f'textures[{ti}].source')
        if 'sampler' in tex:
            item(samplers, tex['sampler'], f'textures[{ti}].sampler')

    total_verts = 0
    total_tris = 0
    missing_tangents = 0
    bad_tangents = 0
    unsupported_color_attrs = 0
    for mesh in meshes:
        for primitive in mesh.get('primitives', []):
            attrs = primitive.get('attributes', {})
            pos_idx = attrs.get('POSITION')
            if pos_idx is None:
                raise ValueError('primitive missing POSITION attribute')
            for attr_name, acc_idx in attrs.items():
                item(accessors, acc_idx, f'attribute {attr_name} accessor')
                if attr_name.startswith('COLOR_') and attr_name != 'COLOR_0':
                    unsupported_color_attrs += 1
            pos_acc = item(accessors, pos_idx, 'accessor')
            v_count = pos_acc['count']
            if type(v_count) is not int or v_count < 1:
                raise ValueError('invalid POSITION count')
            total_verts += v_count
            if 'indices' in primitive:
                idx_acc = item(accessors, primitive['indices'], 'accessor')
                i_count = idx_acc['count']
                if type(i_count) is not int or i_count % 3 != 0:
                    raise ValueError('invalid triangle index count')
                total_tris += i_count // 3
            else:
                total_tris += v_count // 3
            if 'TANGENT' in attrs:
                bad_tangents += _check_tangent_accessor(document, buffer, attrs['TANGENT'])
            mat_idx = primitive.get('material')
            if mat_idx is not None:
                mat = item(materials, mat_idx, 'material')
                if 'normalTexture' in mat and 'TANGENT' not in attrs:
                    missing_tangents += 1

    if total_tris < 1:
        raise ValueError('GLB contains no triangles')

    untextured = 0
    double_roughness = 0
    incomplete_pbr_mats = 0
    ao_ne_arm_mats = 0
    for mi, mat in enumerate(materials):
        pbr = mat.get('pbrMetallicRoughness', {})
        for tex_info in (
            pbr.get('baseColorTexture'),
            pbr.get('metallicRoughnessTexture'),
            mat.get('normalTexture'),
            mat.get('occlusionTexture'),
            mat.get('emissiveTexture'),
        ):
            if isinstance(tex_info, dict) and 'index' in tex_info:
                item(textures, tex_info['index'], f'materials[{mi}].texture')
        if 'baseColorTexture' not in pbr:
            untextured += 1
        if 'metallicRoughnessTexture' in pbr and pbr.get('roughnessFactor', 1.0) != 1.0:
            double_roughness += 1
        if not (
            'baseColorTexture' in pbr
            and 'metallicRoughnessTexture' in pbr
            and 'normalTexture' in mat
            and 'occlusionTexture' in mat
        ):
            incomplete_pbr_mats += 1
        else:
            mr_uri = _tex_source_uri(document, pbr.get('metallicRoughnessTexture'))
            ao_uri = _tex_source_uri(document, mat.get('occlusionTexture'))
            if mr_uri and ao_uri and mr_uri != ao_uri:
                ao_ne_arm_mats += 1

    embedded_images = 0
    external_uri_images = 0
    for ii, im in enumerate(images):
        if 'bufferView' in im:
            item(buffer_views, im['bufferView'], f'images[{ii}].bufferView')
            embedded_images += 1
        if 'uri' in im:
            uri = im['uri']
            if not isinstance(uri, str) or not uri:
                raise ValueError(f'images[{ii}].uri must be a nonempty string')
            external_uri_images += 1
            if not uri.startswith('data:'):
                target = (path.parent / unquote(uri)).resolve()
                if not target.is_file():
                    raise ValueError(f'images[{ii}].uri missing on disk: {uri}')

    return {
        'model': path.relative_to(assets).as_posix(),
        'vertices': total_verts,
        'triangles': total_tris,
        'verts_per_tri': round(total_verts / total_tris, 3),
        'materials': len(materials),
        'untextured_materials': untextured,
        'missing_tangents': missing_tangents,
        'bad_tangents': bad_tangents,
        'unsupported_color_attrs': unsupported_color_attrs,
        'incomplete_pbr_materials': incomplete_pbr_mats,
        'ao_ne_arm_materials': ao_ne_arm_mats,
        'double_roughness_materials': double_roughness,
        'embedded_images': embedded_images,
        'external_uri_images': external_uri_images,
        'has_buffer': len(buffer) > 0,
    }


def _parse_glb_document(path: Path) -> tuple[dict, memoryview | bytes]:
    data = path.read_bytes()
    if len(data) < 20:
        raise ValueError('GLB smaller than 20 bytes')
    magic, version, length = struct.unpack_from('<4sII', data)
    if (magic, version, length) != (b'glTF', 2, len(data)):
        raise ValueError('expected a complete glTF 2 binary file')
    size, kind = struct.unpack_from('<I4s', data, 12)
    start = 20 + size
    if kind != b'JSON' or size % 4 or start > len(data):
        raise ValueError('expected aligned JSON chunk')
    document = mapping(json.loads(data[20:start]), 'GLB JSON')
    if document['asset']['version'] != '2.0':
        raise ValueError('expected glTF asset version 2.0')
    buffer: memoryview | bytes = b''
    if start < len(data):
        if start + 8 > len(data):
            raise ValueError('truncated BIN chunk header')
        binary_size, bin_kind = struct.unpack_from('<I4s', data, start)
        if bin_kind != b'BIN\0' or binary_size % 4 or start + 8 + binary_size != len(data):
            raise ValueError('expected complete BIN chunk after JSON')
        buffer = memoryview(data)[start + 8:start + 8 + binary_size]
    return document, buffer


def _accessor_byte_span(document: dict, acc_idx: int) -> int:
    acc = item(document.get('accessors', []), acc_idx, 'accessor')
    comp_bytes = GLTF_COMPONENT_SIZES.get(acc.get('componentType'), 0)
    n_comp = GLTF_TYPE_COMPONENTS.get(acc.get('type'), 0)
    count = int(acc.get('count', 0))
    if comp_bytes <= 0 or n_comp <= 0 or count < 0:
        raise ValueError(f'invalid accessor[{acc_idx}] layout')
    return count * comp_bytes * n_comp


# One contract for a proposed bake, the checked-in kit and the library
# scorecard. The limit on the whole file and the shape layout of each
# primitive are separate checks. A single good primitive cannot mask a bad one.
WARDROBE_NEAR = 'modular_wardrobe_v3_sculpt.glb'
WARDROBE_FAR = 'modular_wardrobe_v3_lod1.glb'
VAT_MESH = 'cc0_human_v3_vat.glb'
V3_LIMITS = {  # joints, body morphs, triangles
    'cc0_human_v3_sculpt_lod0.glb': (72, 42, 30000),
    'cc0_human_v3_sculpt_lod1.glb': (38, 6, 12000),
    'cc0_human_v3_sculpt_lod2.glb': (38, 0, 4000),
    WARDROBE_NEAR: (72, 0, 95000),
    WARDROBE_FAR: (38, 0, 36000),
    VAT_MESH: (19, 0, 900),
}


def check_character_shapes(fname: str, mesh: dict) -> None:
    if fname not in V3_LIMITS:
        return
    name = mesh.get('name', '')
    scalp = fname == WARDROBE_NEAR and name.startswith('hair_')
    count = len(SCALP_SHAPES) if scalp else V3_LIMITS[fname][1]
    names = mesh.get('extras', {}).get('targetNames', [])
    if scalp and names != list(SCALP_SHAPES):
        raise ValueError(f'{fname}: {name} must follow scalp targets {SCALP_SHAPES} in order')
    if not mesh.get('primitives'):
        raise ValueError(f'{fname}: {name} has no primitives')
    for primitive in mesh['primitives']:
        targets = primitive.get('targets', [])
        if len(targets) != count or len(names) != count:
            raise ValueError(f'{fname}: {name} expected {count} morph targets, got {len(targets)} with {len(names)} names')
        if any('POSITION' not in t for t in targets):
            raise ValueError(f'{fname}: {name} missing morph target POSITION')


def audit_character_glb(path: Path, assets: Path) -> dict:
    """Validate skinned/morphed/animated character & modular wardrobe GLBs."""
    document, buffer = _parse_glb_document(path)
    scenes = document.get('scenes', [])
    nodes = document.get('nodes', [])
    meshes = document.get('meshes', [])
    skins = document.get('skins', [])
    animations = document.get('animations', [])
    materials = document.get('materials', [])
    textures = document.get('textures', [])
    images = document.get('images', [])
    samplers = document.get('samplers', [])
    accessors = document.get('accessors', [])
    buffer_views = document.get('bufferViews', [])
    buffers = document.get('buffers', [])

    if 'scene' in document:
        item(scenes, document['scene'], 'scene')
    for si, sc in enumerate(scenes):
        for ni in sc.get('nodes', []):
            item(nodes, ni, f'scenes[{si}].nodes')

    for ni, node in enumerate(nodes):
        if 'mesh' in node:
            item(meshes, node['mesh'], f'nodes[{ni}].mesh')
        if 'skin' in node:
            item(skins, node['skin'], f'nodes[{ni}].skin')
        if 'weights' in node:
            weights = node['weights']
            if not isinstance(weights, list) or not all(
                type(w) in (int, float) and math.isfinite(w) for w in weights
            ):
                raise ValueError(f'nodes[{ni}].weights must contain finite numbers')
        for ci in node.get('children', []):
            item(nodes, ci, f'nodes[{ni}].children')

    for bi, bv in enumerate(buffer_views):
        if 'buffer' in bv:
            item(buffers, bv['buffer'], f'bufferViews[{bi}].buffer')
        bv_off = bv.get('byteOffset', 0)
        bv_len = bv.get('byteLength', 0)
        if bv_off < 0 or bv_len < 0 or bv_off + bv_len > len(buffer):
            raise ValueError(f'bufferViews[{bi}] exceeds BIN chunk')

    for ai, acc in enumerate(accessors):
        if 'bufferView' in acc:
            item(buffer_views, acc['bufferView'], f'accessors[{ai}].bufferView')

    for ti, tex in enumerate(textures):
        if 'source' in tex:
            item(images, tex['source'], f'textures[{ti}].source')
        if 'sampler' in tex:
            item(samplers, tex['sampler'], f'textures[{ti}].sampler')

    if not skins:
        raise ValueError('character GLB missing skin hierarchy')

    joint_counts: list[int] = []
    for si, sk in enumerate(skins):
        joints = sk.get('joints', [])
        if len(joints) not in ALLOWED_CHARACTER_JOINT_COUNTS:
            raise ValueError(
                f'skins[{si}].joints count {len(joints)} not in {sorted(ALLOWED_CHARACTER_JOINT_COUNTS)}'
            )
        joint_counts.append(len(joints))
        for ji in joints:
            item(nodes, ji, f'skins[{si}].joints')
        if 'skeleton' in sk:
            item(nodes, sk['skeleton'], f'skins[{si}].skeleton')
        if 'inverseBindMatrices' in sk:
            ibm_acc = item(accessors, sk['inverseBindMatrices'], f'skins[{si}].inverseBindMatrices')
            if ibm_acc.get('type') != 'MAT4' or ibm_acc.get('componentType') != 5126:
                raise ValueError(f'skins[{si}].inverseBindMatrices must be f32 MAT4')
            if type(ibm_acc.get('count')) is not int or ibm_acc['count'] < len(joints):
                raise ValueError(f'skins[{si}].inverseBindMatrices count < joints count')

    for ai, anim in enumerate(animations):
        samplers_anim = anim.get('samplers', [])
        for si_a, smp in enumerate(samplers_anim):
            item(accessors, smp['input'], f'animations[{ai}].samplers[{si_a}].input')
            item(accessors, smp['output'], f'animations[{ai}].samplers[{si_a}].output')
        for ci_a, ch in enumerate(anim.get('channels', [])):
            item(samplers_anim, ch['sampler'], f'animations[{ai}].channels[{ci_a}].sampler')
            tgt = ch.get('target', {})
            if 'node' in tgt:
                item(nodes, tgt['node'], f'animations[{ai}].channels[{ci_a}].target.node')

    total_verts = 0
    total_tris = 0
    missing_tangents = 0
    bad_tangents = 0
    unsupported_color_attrs = 0
    max_morph_targets = 0
    primitives_missing_color0 = 0
    fname = path.name
    for mesh in meshes:
        check_character_shapes(fname, mesh)
        for primitive in mesh.get('primitives', []):
            attrs = primitive.get('attributes', {})
            pos_idx = attrs.get('POSITION')
            if pos_idx is None:
                raise ValueError('primitive missing POSITION attribute')
            for attr_name, acc_idx in attrs.items():
                item(accessors, acc_idx, f'attribute {attr_name} accessor')
                if attr_name.startswith('COLOR_') and attr_name != 'COLOR_0':
                    unsupported_color_attrs += 1
            if 'JOINTS_0' not in attrs or 'WEIGHTS_0' not in attrs:
                raise ValueError('character primitive missing JOINTS_0 or WEIGHTS_0')
            if 'COLOR_0' not in attrs:
                primitives_missing_color0 += 1
            pos_acc = item(accessors, pos_idx, 'accessor')
            v_count = pos_acc['count']
            if type(v_count) is not int or v_count < 1:
                raise ValueError('invalid POSITION count')
            total_verts += v_count
            if 'indices' in primitive:
                idx_acc = item(accessors, primitive['indices'], 'accessor')
                i_count = idx_acc['count']
                if type(i_count) is not int or i_count % 3 != 0:
                    raise ValueError('invalid triangle index count')
                total_tris += i_count // 3
            else:
                total_tris += v_count // 3
            if 'TANGENT' in attrs:
                bad_tangents += _check_tangent_accessor(document, buffer, attrs['TANGENT'])

            targets = primitive.get('targets', [])
            max_morph_targets = max(max_morph_targets, len(targets))
            for ti, tgt in enumerate(targets):
                for t_attr, t_acc_idx in tgt.items():
                    t_acc = item(accessors, t_acc_idx, f'morph target[{ti}].{t_attr}')
                    if t_attr == 'POSITION' and (t_acc.get('type'), t_acc.get('componentType')) != ('VEC3', 5126):
                        raise ValueError(f'{fname}: morph target[{ti}] POSITION must be a float VEC3')
                    if t_acc.get('count') != v_count:
                        raise ValueError(
                            f'morph target[{ti}].{t_attr} count {t_acc.get("count")} != {v_count}'
                        )

            mat_idx = primitive.get('material')
            if mat_idx is not None:
                mat = item(materials, mat_idx, 'material')
                if 'normalTexture' in mat and 'TANGENT' not in attrs:
                    missing_tangents += 1

    if total_tris < 1:
        raise ValueError('character GLB contains no triangles')

    if fname in V3_LIMITS:
        joints, _, budget = V3_LIMITS[fname]
        if joint_counts[0] != joints:
            raise ValueError(f'{fname}: expected {joints} joints, got {joint_counts[0]}')
        if total_tris > budget:
            raise ValueError(f'{fname}: {total_tris} tris exceeds {budget} triangle budget')
    if fname in (WARDROBE_NEAR, WARDROBE_FAR):
        mesh_names = [m.get('name', '') for m in meshes]
        n_garments = sum(1 for n in mesh_names if n.startswith('garment_'))
        n_hair = sum(1 for n in mesh_names if n.startswith('hair_'))
        n_shoes = sum(1 for n in mesh_names if n.startswith('shoe_'))
        if n_garments < 36 or n_hair < 48 or n_shoes < 16:
            raise ValueError(
                f'{fname}: expected >=36 garments, 48 hair, 16 shoes; got {n_garments}/{n_hair}/{n_shoes}'
            )
        if primitives_missing_color0 > 0:
            raise ValueError(
                f'{fname}: {primitives_missing_color0} modular primitives missing OGC COLOR_0 attribute'
            )

    untextured = 0
    double_roughness = 0
    incomplete_pbr_mats = 0
    ao_ne_arm_mats = 0
    for mi, mat in enumerate(materials):
        pbr = mat.get('pbrMetallicRoughness', {})
        for tex_info in (
            pbr.get('baseColorTexture'),
            pbr.get('metallicRoughnessTexture'),
            mat.get('normalTexture'),
            mat.get('occlusionTexture'),
            mat.get('emissiveTexture'),
        ):
            if isinstance(tex_info, dict) and 'index' in tex_info:
                item(textures, tex_info['index'], f'materials[{mi}].texture')
        if 'baseColorTexture' not in pbr and fname != 'cc0_human_v3_vat.glb':
            untextured += 1
        if 'metallicRoughnessTexture' in pbr and pbr.get('roughnessFactor', 1.0) != 1.0:
            double_roughness += 1
        if not (
            'baseColorTexture' in pbr
            and 'metallicRoughnessTexture' in pbr
            and 'normalTexture' in mat
            and 'occlusionTexture' in mat
        ):
            incomplete_pbr_mats += 1
        else:
            mr_uri = _tex_source_uri(document, pbr.get('metallicRoughnessTexture'))
            ao_uri = _tex_source_uri(document, mat.get('occlusionTexture'))
            if mr_uri and ao_uri and mr_uri != ao_uri:
                ao_ne_arm_mats += 1

    embedded_images = 0
    external_uri_images = 0
    for ii, im in enumerate(images):
        if 'bufferView' in im:
            item(buffer_views, im['bufferView'], f'images[{ii}].bufferView')
            embedded_images += 1
        if 'uri' in im:
            uri = im['uri']
            if not isinstance(uri, str) or not uri:
                raise ValueError(f'images[{ii}].uri must be a nonempty string')
            external_uri_images += 1
            if not uri.startswith('data:'):
                target = (path.parent / unquote(uri)).resolve()
                if not target.is_file():
                    raise ValueError(f'images[{ii}].uri missing on disk: {uri}')
                if target.suffix.lower() == '.ktx2':
                    read_ktx2(target)

    return {
        'model': path.relative_to(assets).as_posix(),
        'character_glb': True,
        'joints': joint_counts[0],
        'morph_targets': max_morph_targets,
        'animations': len(animations),
        'vertices': total_verts,
        'triangles': total_tris,
        'verts_per_tri': round(total_verts / total_tris, 3),
        'materials': len(materials),
        'untextured_materials': untextured,
        'missing_tangents': missing_tangents,
        'bad_tangents': bad_tangents,
        'unsupported_color_attrs': unsupported_color_attrs,
        'incomplete_pbr_materials': incomplete_pbr_mats,
        'ao_ne_arm_materials': ao_ne_arm_mats,
        'double_roughness_materials': double_roughness,
        'embedded_images': embedded_images,
        'external_uri_images': external_uri_images,
        'has_buffer': len(buffer) > 0,
    }


def _read_glb_accessor_np(doc: dict, buf: memoryview, acc_idx: int) -> np.ndarray:
    acc = doc['accessors'][acc_idx]
    bv = doc['bufferViews'][acc['bufferView']]
    dt = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[acc['componentType']]
    nc = GLTF_TYPE_COMPONENTS[acc['type']]
    cnt = int(acc['count'])
    off = int(bv.get('byteOffset', 0)) + int(acc.get('byteOffset', 0))
    item_sz = np.dtype(dt).itemsize * nc
    stride = int(bv.get('byteStride', item_sz))
    if stride == item_sz:
        arr = np.frombuffer(buf, dtype=dt, count=cnt * nc, offset=off)
        return arr.reshape((cnt, nc)).copy() if nc > 1 else arr.reshape((cnt,)).copy()
    out = np.empty((cnt, nc), dtype=dt)
    for i in range(cnt):
        out[i] = np.frombuffer(buf, dtype=dt, count=nc, offset=off + i * stride)
    return out if nc > 1 else out.reshape((cnt,))


def check_character_manifest(assets: Path, *, live_assets: Path | None = None) -> dict:
    """Gate C2: Enforce character_manifest.json SHA-256 / mesh / slot / tri parity & retired GLB ban."""
    char_dir = assets / 'kits' / 'characters'
    roots = {assets, live_assets or assets}
    errors: list[str] = []

    # Ban all retired dead legacy character GLBs across assets/kits/**
    for rel_dead in sorted(RETIRED_DEAD_CHARACTER_GLBS):
        if any((root / rel_dead).is_file() for root in roots):
            errors.append(f'retired dead character GLB present on disk: {rel_dead}')

    manifest_path = char_dir / 'character_manifest.json'
    if not manifest_path.is_file():
        errors.append(f'missing canonical character manifest: {manifest_path.relative_to(assets).as_posix()}')
        return {'checked_files': 0, 'passed': False, 'errors': errors}

    manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
    if manifest.get('schema_version') != 1:
        errors.append(f'character_manifest.json schema_version={manifest.get("schema_version")} != 1')
    if float(manifest.get('vram_budget_mib', 0.0)) > CHAR_VRAM_BUDGET_MIB:
        errors.append(f'character_manifest.json vram_budget_mib={manifest.get("vram_budget_mib")} > {CHAR_VRAM_BUDGET_MIB}')

    checked_files = 0

    def verify_sha(rel_asset: str, expected_sha: str) -> Path | None:
        nonlocal checked_files
        p = (assets / rel_asset).resolve()
        if not p.is_file():
            errors.append(f'character_manifest missing file: {rel_asset}')
            return None
        checked_files += 1
        actual_sha = sha256(p.read_bytes()).hexdigest()
        if actual_sha != expected_sha:
            errors.append(f'character_manifest SHA-256 mismatch for {rel_asset}: {actual_sha[:12]} != {expected_sha[:12]}')
        return p

    # Verify body LODs
    for tier in ('lod0', 'lod1', 'lod2'):
        entry = manifest.get('bodies', {}).get(tier)
        if not isinstance(entry, dict):
            errors.append(f'character_manifest missing bodies.{tier}')
            continue
        if entry.get('asset_path') != f'kits/characters/cc0_human_v3_sculpt_{tier}.glb':
            errors.append(f'{tier}: expected canonical body path')
            continue
        p = verify_sha(entry['asset_path'], entry['sha256'])
        if p is not None:
            row = audit_character_glb(p, assets)
            if row['joints'] != entry['joint_count']:
                errors.append(f'{tier}: joints={row["joints"]} != manifest {entry["joint_count"]}')
            if row['morph_targets'] != entry['morph_count']:
                errors.append(f'{tier}: morphs={row["morph_targets"]} != manifest {entry["morph_count"]}')
            if row['triangles'] != entry['triangle_count'] or row['triangles'] > entry['max_triangles']:
                errors.append(f'{tier}: tris={row["triangles"]} vs manifest {entry["triangle_count"]} (max {entry["max_triangles"]})')
            doc, _ = _parse_glb_document(p)
            if len(doc.get('meshes', [])) != entry['mesh_count']:
                errors.append(f'{tier}: mesh_count={len(doc.get("meshes", []))} != {entry["mesh_count"]}')

    # Verify wardrobe LOD0 & LOD1 + exact 100-slot order
    wardrobe = manifest.get('wardrobe', {})
    slots = wardrobe.get('slots', [])
    expected_slot_names = [s['name'] for s in slots]
    if len(expected_slot_names) != 100 or wardrobe.get('slot_count') != 100:
        errors.append(f'character_manifest wardrobe slots={len(expected_slot_names)}, expected 100')
    if wardrobe.get('color0_convention') != 'pin_weight_r1_pinned':
        errors.append(f'character_manifest color0_convention={wardrobe.get("color0_convention")} != pin_weight_r1_pinned')

    for tier in ('lod0', 'lod1'):
        entry = wardrobe.get(tier)
        if not isinstance(entry, dict):
            errors.append(f'character_manifest missing wardrobe.{tier}')
            continue
        expected = WARDROBE_NEAR if tier == 'lod0' else WARDROBE_FAR
        if entry.get('asset_path') != f'kits/characters/{expected}':
            errors.append(f'wardrobe.{tier}: expected {expected}')
            continue
        p = verify_sha(entry['asset_path'], entry['sha256'])
        if p is not None:
            row = audit_character_glb(p, assets)
            if row['joints'] != entry['joint_count']:
                errors.append(f'wardrobe.{tier}: joints={row["joints"]} != manifest {entry["joint_count"]}')
            if row['triangles'] != entry['triangle_count'] or row['triangles'] > entry['max_triangles']:
                errors.append(f'wardrobe.{tier}: tris={row["triangles"]} vs manifest {entry["triangle_count"]} (max {entry["max_triangles"]})')
            doc, _ = _parse_glb_document(p)
            actual_names = [m.get('name', '') for m in doc.get('meshes', [])]
            if actual_names != expected_slot_names:
                errors.append(f'wardrobe.{tier}: mesh slot order/names differ from character_manifest.json')

    # Verify 5 canonical PBR texture triplets
    textures = manifest.get('textures', {})
    for stem in ('char_skin', 'char_eye', 'hair_strands', 'wardrobe_fabrics', 'footwear_leather'):
        t_entry = textures.get(stem)
        if not isinstance(t_entry, dict):
            errors.append(f'character_manifest missing textures.{stem}')
            continue
        for ch in ('diffuse', 'arm', 'normal'):
            c_entry = t_entry.get(ch)
            if isinstance(c_entry, dict):
                verify_sha(c_entry['asset_path'], c_entry['sha256'])
            else:
                errors.append(f'character_manifest missing textures.{stem}.{ch}')

    # Verify VAT files
    vat = manifest.get('vat', {})
    for path_k, sha_k in (
        ('manifest_asset_path', 'manifest_sha256'),
        ('mesh_asset_path', 'mesh_sha256'),
        ('pos_asset_path', 'pos_sha256'),
        ('nrm_asset_path', 'nrm_sha256'),
        ('billboard_asset_path', 'billboard_sha256'),
    ):
        if path_k in vat and sha_k in vat:
            verify_sha(vat[path_k], vat[sha_k])
        else:
            errors.append(f'character_manifest missing vat.{path_k}/{sha_k}')

    # Verify held props
    for prop_id, prop_entry in manifest.get('props', {}).items():
        if isinstance(prop_entry, dict) and 'asset_path' in prop_entry and 'sha256' in prop_entry:
            verify_sha(prop_entry['asset_path'], prop_entry['sha256'])

    # Verify manifest's retired_dead_glbs list covers all RETIRED_DEAD_CHARACTER_GLBS
    listed_retired = set(manifest.get('retired_dead_glbs', []))
    missing_from_list = sorted(RETIRED_DEAD_CHARACTER_GLBS - listed_retired)
    if missing_from_list:
        errors.append(f'character_manifest retired_dead_glbs missing entries: {missing_from_list[:3]}')

    return {'checked_files': checked_files, 'passed': not errors, 'errors': errors}


def check_character_rig_parity(assets: Path) -> dict:
    """Gate C3: Enforce IBM parity (< 1e-4), normalized weights, zero lower-leg skirt weights, COLOR_0 pins & hair alpha."""
    char_dir = assets / 'kits' / 'characters'
    errors: list[str] = []

    lod0_p = char_dir / 'cc0_human_v3_sculpt_lod0.glb'
    lod1_p = char_dir / 'cc0_human_v3_sculpt_lod1.glb'
    lod2_p = char_dir / 'cc0_human_v3_sculpt_lod2.glb'
    w0_p = char_dir / 'modular_wardrobe_v3_sculpt.glb'
    w1_p = char_dir / 'modular_wardrobe_v3_lod1.glb'

    for p in (lod0_p, lod1_p, lod2_p, w0_p, w1_p):
        if not p.is_file():
            errors.append(f'Gate C3 missing required GLB: {p.relative_to(assets).as_posix()}')
    if errors:
        return {'max_ibm_diff': None, 'hair_alpha_transparent_frac': None, 'passed': False, 'errors': errors}

    def load_ibm_map(path: Path) -> tuple[dict, memoryview, list[str], dict[str, np.ndarray]]:
        doc, buf = _parse_glb_document(path)
        sk = doc['skins'][0]
        jnames = [doc['nodes'][ni]['name'] for ni in sk['joints']]
        ibms = _read_glb_accessor_np(doc, buf, sk['inverseBindMatrices']).astype(np.float64)
        return doc, buf, jnames, {nm: ibms[i] for i, nm in enumerate(jnames)}

    d0, b0, j0_names, ibm0 = load_ibm_map(lod0_p)
    d1, b1, j1_names, ibm1 = load_ibm_map(lod1_p)
    d2, b2, j2_names, ibm2 = load_ibm_map(lod2_p)
    dw0, bw0, jw0_names, ibmw0 = load_ibm_map(w0_p)
    dw1, bw1, jw1_names, ibmw1 = load_ibm_map(w1_p)

    max_ibm_diff = 0.0

    # 1. lod0 <-> wardrobe_lod0 (72j)
    if j0_names != jw0_names:
        errors.append('Gate C3: lod0 and modular_wardrobe_v3_sculpt joint orders differ')
    else:
        for nm in j0_names:
            diff = float(np.max(np.abs(ibm0[nm] - ibmw0[nm])))
            max_ibm_diff = max(max_ibm_diff, diff)
            if diff >= 1e-4:
                errors.append(f'Gate C3: lod0<->wardrobe_lod0 IBM diff on {nm} = {diff:.6f} >= 1e-4')

    # 2. lod0[38] <-> lod1 <-> lod2 <-> wardrobe_lod1 (38j)
    for tag, jnames, ibms in (
        ('lod1', j1_names, ibm1),
        ('lod2', j2_names, ibm2),
        ('wardrobe_lod1', jw1_names, ibmw1),
    ):
        if jnames != j1_names:
            errors.append(f'Gate C3: {tag} joint list differs from lod1 CC0Human38')
            continue
        for nm in jnames:
            if nm not in ibm0:
                errors.append(f'Gate C3: {tag} joint {nm} not present in lod0')
                continue
            diff = float(np.max(np.abs(ibm0[nm] - ibms[nm])))
            max_ibm_diff = max(max_ibm_diff, diff)
            if diff >= 1e-4:
                errors.append(f'Gate C3: lod0<->{tag} IBM diff on {nm} = {diff:.6f} >= 1e-4')

    # 3. Normalized weights across all body & wardrobe GLBs + lower-leg & COLOR_0 pin checks on wardrobes
    for tag, doc, buf, is_wardrobe, jnames in (
        ('lod0', d0, b0, False, j0_names),
        ('lod1', d1, b1, False, j1_names),
        ('lod2', d2, b2, False, j2_names),
        ('wardrobe_lod0', dw0, bw0, True, jw0_names),
        ('wardrobe_lod1', dw1, bw1, True, jw1_names),
    ):
        lower_leg_ids = {i for i, nm in enumerate(jnames) if nm in LOWER_LEG_BONES}
        for mi, m in enumerate(doc.get('meshes', [])):
            mname = m.get('name', f'mesh[{mi}]')
            for pr in m.get('primitives', []):
                attrs = pr.get('attributes', {})
                w_arr = _read_glb_accessor_np(doc, buf, attrs['WEIGHTS_0']).astype(np.float64)
                j_arr = _read_glb_accessor_np(doc, buf, attrs['JOINTS_0']).astype(np.int64)
                w_err = float(np.max(np.abs(np.sum(w_arr, axis=1) - 1.0)))
                if not np.all(np.isfinite(w_arr)) or w_err >= 1e-4:
                    errors.append(f'Gate C3: {tag}:{mname} non-normalized weights (max_err={w_err:.5f})')
                if is_wardrobe:
                    if mi in OGC_CLOTH_SLOTS:
                        bad_leg = np.any(np.isin(j_arr, list(lower_leg_ids)) & (w_arr > 1e-6))
                        if bad_leg:
                            errors.append(f'Gate C3: {tag}:{mname} (slot {mi}) retains lower-leg weights')
                    if 'COLOR_0' not in attrs:
                        errors.append(f'Gate C3: {tag}:{mname} missing COLOR_0')
                    else:
                        c_acc = doc['accessors'][attrs['COLOR_0']]
                        c_arr = _read_glb_accessor_np(doc, buf, attrs['COLOR_0']).astype(np.float64)
                        if c_acc.get('normalized'):
                            if c_acc['componentType'] == 5123:
                                c_arr /= 65535.0
                            elif c_acc['componentType'] == 5121:
                                c_arr /= 255.0
                        r_ch = c_arr[:, 0]
                        if float(r_ch.max()) < 0.999:
                            errors.append(f'Gate C3: {tag}:{mname} missing COLOR_0.r >= 0.999 pin (max={r_ch.max():.3f})')
                        if mi in OGC_CLOTH_SLOTS and float(r_ch.min()) >= 0.95:
                            errors.append(f'Gate C3: {tag}:{mname} flowing OGC slot has no free hem (min_r={r_ch.min():.3f})')
                        if mi not in OGC_CLOTH_SLOTS and not mname.startswith('hair_') and float(r_ch.min()) < 0.999:
                            errors.append(f'Gate C3: {tag}:{mname} rigid garment/shoe must be pinned r>=0.999 (min={r_ch.min():.3f})')

    # 4. hair_strands-Diffuse.ktx2 alpha cutout coverage strictly 10%-40% transparent
    hair_diff = char_dir / 'textures' / 'hair_strands-Diffuse.ktx2'
    hair_cov = None
    if not hair_diff.is_file():
        errors.append('Gate C3: missing assets/kits/characters/textures/hair_strands-Diffuse.ktx2')
    else:
        arr = decode_ktx2_mip0_map([hair_diff])[hair_diff]
        hair_cov = float(np.mean(arr[..., 3] < 128))
        if not (0.10 <= hair_cov <= 0.40):
            errors.append(
                f'Gate C3: hair_strands-Diffuse.ktx2 alpha<128 coverage {hair_cov * 100:.1f}% outside [10%, 40%]'
            )

    return {
        'max_ibm_diff': round(max_ibm_diff, 8),
        'hair_alpha_transparent_frac': round(hair_cov, 4) if hair_cov is not None else None,
        'passed': not errors,
        'errors': errors,
    }


def check_char_vram(assets: Path, *, max_mib: float = CHAR_VRAM_BUDGET_MIB, candidate: Path | None = None) -> dict:
    """Audit one proposed character kit against every other live skinned model."""
    root = candidate or assets
    live = assets / 'kits' / 'characters'
    char_dir = root / 'kits' / 'characters'
    errors: list[str] = []
    if not char_dir.is_dir():
        return {
            'glb_geometry_bytes': 0,
            'glb_morph_bytes': 0,
            'vat_ktx2_bytes': 0,
            'wardrobe_ktx2_bytes': 0,
            'skinned_glb_count': 0,
            'ktx2_count': 0,
            'total_bytes': 0,
            'total_mib': 0.0,
            'budget_mib': max_mib,
            'passed': False,
            'errors': [f'missing character assets directory: {char_dir}'],
        }

    # Gate C1: discover ALL skinned GLBs across ALL assets/kits/** (not just kits/characters/)
    glb_geom_bytes = 0
    glb_morph_bytes = 0
    skinned_glbs: list[Path] = []
    referenced_ktx2: set[Path] = set()

    # Keep logical paths stable. A temporary bake replaces only characters/,
    # never the global budget or the ban on retired assets in other kits.
    models = {p.relative_to(assets): p for p in (assets / 'kits').rglob('*.glb')
              if candidate is None or not p.is_relative_to(live)}
    if candidate is not None:
        models.update({p.relative_to(root): p for p in char_dir.rglob('*.glb')})
    for logical, glb_path in sorted(models.items()):
        doc, _ = _parse_glb_document(glb_path)
        is_char_glb = bool(doc.get('skins')) or glb_path.is_relative_to(char_dir)
        if not is_char_glb:
            continue
        skinned_glbs.append(logical)
        geom_accs: set[int] = set()
        morph_accs: set[int] = set()
        for mesh in doc.get('meshes', []):
            for prim in mesh.get('primitives', []):
                for acc_idx in prim.get('attributes', {}).values():
                    geom_accs.add(int(acc_idx))
                if 'indices' in prim:
                    geom_accs.add(int(prim['indices']))
                for tgt in prim.get('targets', []):
                    for acc_idx in tgt.values():
                        morph_accs.add(int(acc_idx))
        for sk in doc.get('skins', []):
            if 'inverseBindMatrices' in sk:
                geom_accs.add(int(sk['inverseBindMatrices']))
        glb_geom_bytes += sum(_accessor_byte_span(doc, idx) for idx in geom_accs)
        glb_morph_bytes += sum(_accessor_byte_span(doc, idx) for idx in morph_accs)

        for im in doc.get('images', []):
            uri = im.get('uri', '')
            if uri and not uri.startswith('data:'):
                tgt = (glb_path.parent / unquote(uri)).resolve()
                if candidate and tgt.is_relative_to(live.resolve()):
                    tgt = char_dir.resolve() / tgt.relative_to(live.resolve())
                if tgt.is_file() and tgt.suffix.lower() == '.ktx2':
                    referenced_ktx2.add(tgt)

    # Also include all KTX2 under assets/kits/characters/** + manifest-listed character KTX2s
    for ktx_path in sorted(char_dir.rglob('*.ktx2')):
        referenced_ktx2.add(ktx_path.resolve())
    manifest_path = char_dir / 'character_manifest.json'
    if manifest_path.is_file():
        m_doc = json.loads(manifest_path.read_text(encoding='utf-8'))
        for t_entry in m_doc.get('textures', {}).values():
            if isinstance(t_entry, dict):
                for ch in ('diffuse', 'arm', 'normal'):
                    ap = t_entry.get(ch, {}).get('asset_path')
                    if ap and (root / ap).is_file():
                        referenced_ktx2.add((root / ap).resolve())
        vat_m = m_doc.get('vat', {})
        for k in ('pos_asset_path', 'nrm_asset_path', 'billboard_asset_path'):
            ap = vat_m.get(k)
            if ap and (root / ap).is_file():
                referenced_ktx2.add((root / ap).resolve())

    vat_ktx2_bytes = 0
    wardrobe_ktx2_bytes = 0
    ktx2_files = sorted(referenced_ktx2)
    for ktx_path in ktx2_files:
        img = read_ktx2(ktx_path)
        gpu_b = img.uncompressed_gpu_bytes()
        if ktx_path.parent == char_dir.resolve() and ktx_path.name in (
            'vat_pos.ktx2',
            'vat_nrm.ktx2',
            'billboard_impostor.ktx2',
        ):
            vat_ktx2_bytes += gpu_b
        else:
            wardrobe_ktx2_bytes += gpu_b

    total_bytes = glb_geom_bytes + glb_morph_bytes + vat_ktx2_bytes + wardrobe_ktx2_bytes
    total_mib = total_bytes / (1024.0 * 1024.0)
    if total_bytes == 0:
        errors.append('no character geometry or KTX2 textures found globally under assets/kits/')
    if total_mib > max_mib:
        errors.append(f'global character GPU VRAM {total_mib:.2f} MiB exceeds {max_mib:.1f} MiB budget')

    # Verify VAT manifest <-> cc0_human_v3_vat.glb (19j incl. R_Foot) <-> vat_{pos,nrm}.ktx2 (levels == 1)
    vat_manifest_path = char_dir / 'vat_manifest.json'
    if vat_manifest_path.is_file():
        vm = json.loads(vat_manifest_path.read_text(encoding='utf-8'))
        if len(vm.get('joint_names', [])) != 19 or 'R_Foot' not in vm.get('joint_names', []):
            errors.append(f'vat_manifest.json expected 19 joints including R_Foot, got {len(vm.get("joint_names", []))}')
        for key, fmt_key in (('vat_pos_file', 'vat_pos_vk_format'), ('vat_nrm_file', 'vat_nrm_vk_format')):
            vp = char_dir / vm[key]
            if not vp.is_file():
                errors.append(f'missing VAT texture: {vp.name}')
                continue
            vimg = read_ktx2(vp)
            if vimg.width != vm['vertex_count'] or vimg.height != vm['total_frames']:
                errors.append(f'{vp.name}: dims {vimg.width}x{vimg.height} != {vm["vertex_count"]}x{vm["total_frames"]}')
            if vimg.vk_format != vm[fmt_key]:
                errors.append(f'{vp.name}: vkFormat {vimg.vk_format} != {vm[fmt_key]}')
            if vimg.level_count != 1:
                errors.append(f'{vp.name}: level_count={vimg.level_count}, expected 1 (mip-0 VAT lookup table)')
        if vm.get('mesh_file') != VAT_MESH:
            errors.append(f'vat_manifest.json expected {VAT_MESH}')
        vat_glb_path = char_dir / VAT_MESH
        if not vat_glb_path.is_file():
            errors.append(f'missing VAT mesh: {vat_glb_path.name}')
        else:
            hum_row = audit_character_glb(vat_glb_path, root)
            if hum_row['vertices'] != vm['vertex_count'] or hum_row['triangles'] != vm['triangle_count']:
                errors.append(
                    f'{vat_glb_path.name}: {hum_row["vertices"]}v/{hum_row["triangles"]}t != vat_manifest {vm["vertex_count"]}v/{vm["triangle_count"]}t'
                )
    else:
        errors.append('missing vat_manifest.json')

    manifest_report = check_character_manifest(root, live_assets=assets)
    errors.extend(manifest_report['errors'])
    rig_report = check_character_rig_parity(root)
    errors.extend(rig_report['errors'])

    return {
        'glb_geometry_bytes': glb_geom_bytes,
        'glb_morph_bytes': glb_morph_bytes,
        'vat_ktx2_bytes': vat_ktx2_bytes,
        'wardrobe_ktx2_bytes': wardrobe_ktx2_bytes,
        'skinned_glb_count': len(skinned_glbs),
        'skinned_glbs': [p.as_posix() for p in skinned_glbs],
        'ktx2_count': len(ktx2_files),
        'total_bytes': total_bytes,
        'total_mib': round(total_mib, 3),
        'budget_mib': max_mib,
        'manifest_parity': manifest_report,
        'rig_parity': rig_report,
        'passed': not errors,
        'errors': errors,
    }


def audit_all_glbs(assets: Path, *, strict_p2: bool = False) -> dict:
    kits = assets / 'kits'
    glbs = sorted(kits.rglob('*.glb')) if kits.is_dir() else []
    errors = []
    rows = []
    total_materials = 0
    total_untextured = 0
    total_vertices = 0
    total_triangles = 0
    total_embedded_images = 0
    total_external_images = 0
    high_ratio = 0
    missing_tangent_glbs = 0
    bad_tangent_glbs = 0
    unsupported_color_glbs = 0
    incomplete_pbr_mats = 0
    ao_ne_arm_mats = 0
    double_roughness_mats = 0
    floating_floor_glbs = 0
    character_glbs_audited = 0

    cat_models: set[str] = set()
    cat_path = kits / 'fixture_catalog.json'
    if cat_path.is_file():
        try:
            cat_doc = json.loads(cat_path.read_text(encoding='utf-8'))
            for fam in cat_doc.get('families', {}).values():
                for tier in fam.get('tiers', {}).values():
                    cat_models.add(tier['model'])
            for sock in cat_doc.get('surface_sockets', []):
                cat_models.add(sock['model'])
            for prop in cat_doc.get('prop_bases', []):
                cat_models.add(prop['model'])
        except Exception:
            pass

    for path in glbs:
        rel_posix = path.relative_to(assets).as_posix()
        try:
            doc_peek, _ = _parse_glb_document(path)
            is_char = rel_posix.startswith('kits/characters/') or bool(doc_peek.get('skins'))
        except CHECK_ERRORS as exc:
            errors.append(f'{rel_posix}: {exc}')
            continue
        try:
            row = audit_character_glb(path, assets) if is_char else _audit_single_glb(path, assets)
        except CHECK_ERRORS as exc:
            errors.append(f'{rel_posix}: {exc}')
            continue
        if is_char:
            character_glbs_audited += 1
        rows.append(row)
        total_materials += row['materials']
        total_untextured += row['untextured_materials']
        total_vertices += row['vertices']
        total_triangles += row['triangles']
        total_embedded_images += row['embedded_images']
        total_external_images += row['external_uri_images']
        if row['verts_per_tri'] > 1.8:
            high_ratio += 1
            if strict_p2:
                errors.append(f"{row['model']}: verts/tris={row['verts_per_tri']} > 1.8")
        if row['missing_tangents'] > 0:
            missing_tangent_glbs += 1
            if strict_p2:
                errors.append(f"{row['model']}: missing TANGENT on {row['missing_tangents']} normal-mapped primitives")
        if row['bad_tangents'] > 0:
            bad_tangent_glbs += 1
            errors.append(f"{row['model']}: {row['bad_tangents']} invalid/non-unit TANGENT vertices")
        if row['unsupported_color_attrs'] > 0:
            unsupported_color_glbs += 1
            errors.append(f"{row['model']}: {row['unsupported_color_attrs']} unsupported COLOR_1/2 primitive attributes")
        if row['incomplete_pbr_materials'] > 0:
            incomplete_pbr_mats += row['incomplete_pbr_materials']
            if strict_p2:
                errors.append(f"{row['model']}: {row['incomplete_pbr_materials']} materials missing full bc+nrm+arm+ao PBR")
        if row['ao_ne_arm_materials'] > 0:
            ao_ne_arm_mats += row['ao_ne_arm_materials']
            if strict_p2:
                errors.append(f"{row['model']}: {row['ao_ne_arm_materials']} materials have occlusionTexture != metallicRoughnessTexture")
        if row['double_roughness_materials'] > 0:
            double_roughness_mats += row['double_roughness_materials']
            if strict_p2:
                errors.append(f"{row['model']}: double-multiplied roughnessFactor != 1.0")
        if strict_p2 and not is_char and rel_posix not in cat_models and rel_posix not in INTENTIONAL_ELEVATED_FLOOR_GAP_MODELS:
            try:
                tris = scene_triangles(path.read_bytes())
                min_y = min(v[1] for t in tris for v in t)
                if FLOOR_ORIGIN_TOLERANCE_M < min_y < 0.30:
                    floating_floor_glbs += 1
                    errors.append(f"{rel_posix}: uncompensated floating floor asset min_y={min_y:+.4f} m > {FLOOR_ORIGIN_TOLERANCE_M} m")
            except CHECK_ERRORS:
                pass
    untextured_ratio = (total_untextured / total_materials) if total_materials else 0.0
    if strict_p2 and untextured_ratio >= 0.20:
        errors.append(f'untextured material ratio {untextured_ratio:.3f} >= 0.20')
    if not glbs:
        errors.append(f'no GLBs found under {kits}')
    return {
        'glbs_checked': len(glbs),
        'valid_glbs': len(rows),
        'character_glbs_audited': character_glbs_audited,
        'total_vertices': total_vertices,
        'total_triangles': total_triangles,
        'total_materials': total_materials,
        'untextured_materials': total_untextured,
        'untextured_ratio': round(untextured_ratio, 4),
        'embedded_images': total_embedded_images,
        'external_uri_images': total_external_images,
        'high_vertex_ratio_glbs': high_ratio,
        'missing_tangent_glbs': missing_tangent_glbs,
        'bad_tangent_glbs': bad_tangent_glbs,
        'unsupported_color_glbs': unsupported_color_glbs,
        'incomplete_pbr_materials': incomplete_pbr_mats,
        'ao_ne_arm_materials': ao_ne_arm_mats,
        'double_roughness_materials': double_roughness_mats,
        'floating_floor_glbs': floating_floor_glbs,
        'strict_p2': strict_p2,
        'passed': not errors,
        'errors': errors,
    }


def check_style_manifests(assets: Path) -> dict:
    """Verify every model-backed style in coastal.json & survey.json matches actual GLB scene-0 AABB <= 5 mm."""
    kits = assets / 'kits'
    checked = 0
    errors: list[str] = []
    for name in ('coastal.json', 'survey.json'):
        mpath = kits / name
        if not mpath.is_file():
            continue
        data = json.loads(mpath.read_text(encoding='utf-8'))
        for style_id, style in data.get('styles', {}).items():
            model_rel = style.get('model')
            if not model_rel:
                continue
            gpath = (assets / model_rel).resolve()
            if not gpath.is_file():
                errors.append(f'{name}:{style_id}: missing model {model_rel}')
                continue
            tris = scene_triangles(gpath.read_bytes())
            xs = [v[0] for t in tris for v in t]
            ys = [v[1] for t in tris for v in t]
            zs = [v[2] for t in tris for v in t]
            actual = [max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs)]
            expected = style['size']
            checked += 1
            for ax, e, a in zip('XYZ', expected, actual):
                if abs(e - a) > MANIFEST_AABB_TOLERANCE_M:
                    errors.append(
                        f'{name}:{style_id} ({model_rel}): {ax} size {e:.4f} m differs from actual {a:.4f} m (> {MANIFEST_AABB_TOLERANCE_M} m)'
                    )
    return {'checked': checked, 'passed': not errors, 'errors': errors}


def check_catalog(assets, catalog):
    mapping(catalog, 'catalog')
    if type(catalog.get('schema_version')) is not int or catalog['schema_version'] != 1:
        raise ValueError('expected fixture catalog schema version 1')
    if not isinstance(catalog.get('families'), dict) or not catalog['families']:
        raise ValueError('catalog needs a nonempty families object')
    variants = {}
    problems = []
    for name, family in catalog['families'].items():
        try:
            expected = prepare_family(family)
        except CHECK_ERRORS as error:
            problems.append(f'{name}: {error}')
            continue
        variants[name] = tiers = {}
        for tier_name, tier in family['tiers'].items():
            try:
                row = check_tier(assets, tier, expected)
            except CHECK_ERRORS as error:
                row = {'errors': [str(error)]}
            tiers[tier_name] = row
            problems.extend(f'{name}.{tier_name}: {e}' for e in row['errors'])

    # Validate surface_sockets & prop_bases against actual GLB scene-0 AABBs
    surface_sockets_checked = 0
    for sock in catalog.get('surface_sockets', []):
        surface_sockets_checked += 1
        sid = sock['id']
        gpath = (assets / sock['model']).resolve()
        if not gpath.is_file():
            problems.append(f'surface_sockets.{sid}: missing {sock["model"]}')
            continue
        try:
            tris = scene_triangles(gpath.read_bytes())
        except CHECK_ERRORS as error:
            problems.append(f'surface_sockets.{sid}: {error}')
            continue
        xs = [v[0] for t in tris for v in t]
        ys = [v[1] for t in tris for v in t]
        zs = [v[2] for t in tris for v in t]
        actual_min = [min(xs), min(ys), min(zs)]
        actual_max = [max(xs), max(ys), max(zs)]
        if abs(actual_min[1] - float(sock['base_min_y_m'])) > MANIFEST_AABB_TOLERANCE_M:
            problems.append(f'surface_sockets.{sid}: base_min_y_m {sock["base_min_y_m"]} != actual {actual_min[1]:.4f}')
        if abs(actual_max[1] - float(sock['socket_y_m'])) > MANIFEST_AABB_TOLERANCE_M:
            problems.append(f'surface_sockets.{sid}: socket_y_m {sock["socket_y_m"]} != actual {actual_max[1]:.4f}')
        for ax, lo, hi, elo, ehi in zip('XYZ', actual_min, actual_max, sock['bounds_min_m'], sock['bounds_max_m']):
            if abs(lo - float(elo)) > MANIFEST_AABB_TOLERANCE_M or abs(hi - float(ehi)) > MANIFEST_AABB_TOLERANCE_M:
                problems.append(f'surface_sockets.{sid}: {ax} bounds [{elo},{ehi}] != actual [{lo:.4f},{hi:.4f}]')

    prop_bases_checked = 0
    for prop in catalog.get('prop_bases', []):
        prop_bases_checked += 1
        pid = prop['id']
        gpath = (assets / prop['model']).resolve()
        if not gpath.is_file():
            problems.append(f'prop_bases.{pid}: missing {prop["model"]}')
            continue
        try:
            tris = scene_triangles(gpath.read_bytes())
        except CHECK_ERRORS as error:
            problems.append(f'prop_bases.{pid}: {error}')
            continue
        verts = [v for t in tris for v in t]
        xs = [v[0] for v in verts]
        ys = [v[1] for v in verts]
        zs = [v[2] for v in verts]
        min_y = min(ys)
        max_y = max(ys)
        height = max_y - min_y
        rad_xz = math.hypot(0.5 * (max(xs) - min(xs)), 0.5 * (max(zs) - min(zs)))
        if abs(min_y - float(prop['base_min_y_m'])) > MANIFEST_AABB_TOLERANCE_M:
            problems.append(f'prop_bases.{pid}: base_min_y_m {prop["base_min_y_m"]} != actual {min_y:.4f}')
        if abs(height - float(prop['height_m'])) > MANIFEST_AABB_TOLERANCE_M:
            problems.append(f'prop_bases.{pid}: height_m {prop["height_m"]} != actual {height:.4f}')
        if abs(rad_xz - float(prop['radius_xz_m'])) > MANIFEST_AABB_TOLERANCE_M:
            problems.append(f'prop_bases.{pid}: radius_xz_m {prop["radius_xz_m"]} != actual {rad_xz:.4f}')

    return {'scene': 0, 'tolerance_m': TOLERANCE_M, 'support_grid': SUPPORT_GRID,
            'surface_sockets_checked': surface_sockets_checked,
            'prop_bases_checked': prop_bases_checked,
            'passed': not problems, 'families': variants, 'errors': problems}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--assets', type=Path, default=Path(__file__).resolve().parents[2] / 'assets')
    parser.add_argument('--catalog', type=Path, help='Defaults to kits/fixture_catalog.json under --assets')
    parser.add_argument('--receipt', type=Path, help='Write JSON here instead of stdout')
    parser.add_argument('--all', action='store_true', help='Audit all GLB files under --assets/kits')
    parser.add_argument('--check-normals', action='store_true', help='Verify OpenGL (+G = up) normal-map polarity')
    parser.add_argument('--check-mipmaps', action='store_true', help='Verify KTX2 mipmap chains under --assets/kits')
    parser.add_argument('--strict-p2', action='store_true', help='Enforce Wave 2 GLB/PNG optimization thresholds')
    parser.add_argument('--check-char-vram', action='store_true', help='Verify character/wardrobe GPU VRAM <= 58.0 MiB')
    args = parser.parse_args()
    assets = args.assets.resolve()
    path = args.catalog or assets / 'kits/fixture_catalog.json'
    try:
        raw = path.read_bytes()
        receipt = check_catalog(assets, json.loads(raw))
        receipt['catalog_sha256'] = sha256(raw).hexdigest()
        all_errors = list(receipt['errors'])
        if args.all:
            glb_audit = audit_all_glbs(assets, strict_p2=args.strict_p2)
            receipt['all_glbs'] = glb_audit
            all_errors.extend(glb_audit['errors'])
            style_audit = check_style_manifests(assets)
            receipt['style_manifests'] = style_audit
            all_errors.extend(style_audit['errors'])
        if args.check_normals:
            normal_audit = check_normal_polarity(assets)
            receipt['normal_polarity'] = {
                k: v for k, v in normal_audit.items() if k != 'maps'
            }
            all_errors.extend(normal_audit['errors'])
        if args.check_mipmaps:
            mipmap_audit = check_mipmaps(assets, strict_p2=args.strict_p2)
            receipt['mipmaps'] = mipmap_audit
            all_errors.extend(mipmap_audit['errors'])
        if args.check_char_vram:
            char_vram_audit = check_char_vram(assets)
            receipt['char_vram'] = char_vram_audit
            all_errors.extend(char_vram_audit['errors'])
        receipt['errors'] = all_errors
        receipt['passed'] = not all_errors
        result = json.dumps(receipt, indent=2, allow_nan=False) + '\n'
        if args.receipt:
            args.receipt.write_text(result, encoding='utf-8')
        else:
            print(result, end='')
    except CHECK_ERRORS as error:
        print(f'{path}: {error}', file=sys.stderr)
        return 1
    for error in receipt['errors']:
        print(error, file=sys.stderr)
    return int(not receipt['passed'])


if __name__ == '__main__':
    sys.exit(main())
