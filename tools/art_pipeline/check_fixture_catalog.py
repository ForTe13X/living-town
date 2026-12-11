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

from check_normal_polarity import check_mipmaps, check_normal_polarity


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
    for mesh in meshes:
        for primitive in mesh.get('primitives', []):
            attrs = primitive.get('attributes', {})
            pos_idx = attrs.get('POSITION')
            if pos_idx is None:
                raise ValueError('primitive missing POSITION attribute')
            for attr_name, acc_idx in attrs.items():
                item(accessors, acc_idx, f'attribute {attr_name} accessor')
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
            mat_idx = primitive.get('material')
            if mat_idx is not None:
                mat = item(materials, mat_idx, 'material')
                if 'normalTexture' in mat and 'TANGENT' not in attrs:
                    missing_tangents += 1

    if total_tris < 1:
        raise ValueError('GLB contains no triangles')

    untextured = 0
    double_roughness = 0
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
        'double_roughness_materials': double_roughness,
        'embedded_images': embedded_images,
        'external_uri_images': external_uri_images,
        'has_buffer': len(buffer) > 0,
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
    double_roughness_mats = 0
    for path in glbs:
        try:
            row = _audit_single_glb(path, assets)
        except CHECK_ERRORS as exc:
            errors.append(f'{path.relative_to(assets).as_posix()}: {exc}')
            continue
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
        if row['double_roughness_materials'] > 0:
            double_roughness_mats += row['double_roughness_materials']
            if strict_p2:
                errors.append(f"{row['model']}: double-multiplied roughnessFactor != 1.0")
    untextured_ratio = (total_untextured / total_materials) if total_materials else 0.0
    if strict_p2 and untextured_ratio >= 0.20:
        errors.append(f'untextured material ratio {untextured_ratio:.3f} >= 0.20')
    if not glbs:
        errors.append(f'no GLBs found under {kits}')
    return {
        'glbs_checked': len(glbs),
        'valid_glbs': len(rows),
        'total_vertices': total_vertices,
        'total_triangles': total_triangles,
        'total_materials': total_materials,
        'untextured_materials': total_untextured,
        'untextured_ratio': round(untextured_ratio, 4),
        'embedded_images': total_embedded_images,
        'external_uri_images': total_external_images,
        'high_vertex_ratio_glbs': high_ratio,
        'missing_tangent_glbs': missing_tangent_glbs,
        'double_roughness_materials': double_roughness_mats,
        'strict_p2': strict_p2,
        'passed': not errors,
        'errors': errors,
    }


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
    return {'scene': 0, 'tolerance_m': TOLERANCE_M, 'support_grid': SUPPORT_GRID,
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
