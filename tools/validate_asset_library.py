"""CI validator for all GLBs under assets/kits/** and referenced KTX2 PBR maps (stdlib only).

Hard gates enforced (non-zero exit when violated):
  1. Valid glTF 2.0 binary header & JSON chunk, zero files >= 10 MiB.
  2. Zero missing external image URIs.
  3. Zero sRGB KTX2 color-space tags (`vkFormat in {43, 146}` or DFD transfer `== 2`) on standalone
     `metallicRoughnessTexture`, `occlusionTexture`, or `normalTexture` bindings (prevents
     regression of the roughness-squaring bug fixed in v7f).
  4. Zero normal-mapped primitives missing `TANGENT`.
  5. Zero PBR (`baseColor` + `metallicRoughness`) GLBs missing `normalTexture`.
  6. Zero completely untextured GLBs and flat untextured `baseColorFactor`-only materials within
     `--max-flat-materials` (default `0`).
  7. Zero mesh primitives missing `TEXCOORD_0`.
  8. Zero byte-identical duplicate GLBs under `assets/kits/**`.
  9. Zero missing Rust string-literal `kits/.../*.glb` asset paths under `crates/` when
     cross-checked against `assets/` on disk.

Informational budgets reported:
  - Scene-0 triangle totals/median/outliers (`> 10,000` tris).
  - Unreferenced embedded `_lod*` mesh counts & triangle overhead.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import pathlib
import re
import statistics
import struct
import sys

MAX_FILE_BYTES = 10 * 1024 * 1024
OUTLIER_TRIS = 10_000
RUST_GLB_LITERAL_RE = re.compile(r'"(?:assets/)?(kits/[A-Za-z0-9_./-]+\.glb)(?:#[^"]*)?"')
# Synthetic test-only placeholder paths in Rust unit tests (not loaded at runtime)
ALLOWED_TEST_MOCK_REFS: dict[str, set[str]] = {
    "kits/models/replacement.glb": {"crates/bevy_client/src/scene_kit.rs"},
}


def parse_glb_json(path: pathlib.Path) -> dict:
    raw = path.read_bytes()
    if len(raw) < 20 or raw[:4] != b"glTF":
        raise ValueError("invalid glTF magic")
    version, total_len = struct.unpack_from("<II", raw, 4)
    if version != 2 or total_len > len(raw):
        raise ValueError(f"unsupported version={version} len={total_len}/{len(raw)}")
    jlen, jtype = struct.unpack_from("<II", raw, 12)
    if jtype != 0x4E4F534A:
        raise ValueError("first GLB chunk is not JSON")
    return json.loads(raw[20 : 20 + jlen].decode("utf-8"))


def mesh_tris(gltf: dict, mesh_idx: int) -> int:
    accs = gltf.get("accessors", [])
    total = 0
    for prim in gltf.get("meshes", [])[mesh_idx].get("primitives", []):
        mode = prim.get("mode", 4)
        if mode != 4:
            continue
        if "indices" in prim:
            total += accs[prim["indices"]]["count"] // 3
        elif "POSITION" in prim.get("attributes", {}):
            total += accs[prim["attributes"]["POSITION"]]["count"] // 3
    return total


def tex_uri(gltf: dict, info: dict | None) -> str | None:
    if not info:
        return None
    tex = gltf.get("textures", [])[info["index"]]
    src = tex.get("extensions", {}).get("KHR_texture_basisu", {}).get("source", tex.get("source"))
    if src is None:
        return None
    return gltf.get("images", [])[src].get("uri")


def cross_check_rust_glb_refs(repo: pathlib.Path) -> tuple[int, list[str]]:
    """Scan crates/**/*.rs for string-literal kits/.../*.glb paths and verify each exists under assets/."""
    crates_dir = repo / "crates"
    assets_dir = repo / "assets"
    if not crates_dir.is_dir():
        return 0, []

    refs: dict[str, list[str]] = collections.defaultdict(list)
    for rs_path in sorted(crates_dir.rglob("*.rs")):
        rel_rs = rs_path.relative_to(repo).as_posix()
        text = rs_path.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in RUST_GLB_LITERAL_RE.finditer(line):
                asset_rel = match.group(1)
                refs[asset_rel].append(f"{rel_rs}:{lineno}")

    missing: list[str] = []
    for asset_rel, locs in sorted(refs.items()):
        allowed_files = ALLOWED_TEST_MOCK_REFS.get(asset_rel)
        if allowed_files is not None and all(loc.split(":", 1)[0] in allowed_files for loc in locs):
            continue
        if not (assets_dir / asset_rel).is_file():
            missing.append(f"{asset_rel} ({', '.join(locs[:3])})")
    return len(refs), missing


def main() -> int:
    ap = argparse.ArgumentParser(description="Validate recursive GLB & KTX2 asset library against CI gates.")
    ap.add_argument("--repo", type=pathlib.Path, default=pathlib.Path("."))
    ap.add_argument("--out", type=pathlib.Path, default=None, help="Optional JSON report path")
    ap.add_argument("--strict-missing-normal", action="store_true", default=True)
    ap.add_argument(
        "--max-flat-materials",
        type=int,
        default=0,
        help="Maximum allowed flat untextured materials across assets/kits/** (default: 0)",
    )
    ap.add_argument(
        "--skip-rust-check",
        action="store_true",
        default=False,
        help="Skip cross-checking crates/**/*.rs string-literal kits/.../*.glb paths",
    )
    args = ap.parse_args()

    repo = args.repo.resolve()
    assets_dir = repo / "assets"
    kits_dir = assets_dir / "kits"
    glbs = sorted(kits_dir.rglob("*.glb")) if kits_dir.is_dir() else []
    if not glbs:
        print(f"ERROR: no GLBs found under {kits_dir}", file=sys.stderr)
        return 2

    errors: list[str] = []
    base_uris: set[pathlib.Path] = set()
    lin_uris: dict[pathlib.Path, set[str]] = {}
    missing_uris: list[str] = []
    missing_tangents: list[str] = []
    missing_normals: list[str] = []
    missing_uv0: list[str] = []
    oversize: list[str] = []
    outliers: list[tuple[str, int]] = []
    scene0_tris_list: list[int] = []
    orphan_lod_meshes = 0
    orphan_lod_tris = 0
    flat_materials: list[str] = []
    untextured_glbs: list[str] = []
    total_materials = 0
    full_pbr_glbs = 0
    by_sha256: dict[str, list[str]] = collections.defaultdict(list)

    for glb in glbs:
        rel_glb = glb.relative_to(assets_dir).as_posix()
        raw_bytes = glb.read_bytes()
        sz = len(raw_bytes)
        by_sha256[hashlib.sha256(raw_bytes).hexdigest()].append(rel_glb)
        if sz >= MAX_FILE_BYTES:
            oversize.append(f"{rel_glb} ({sz} B)")
        try:
            g = parse_glb_json(glb)
        except Exception as exc:
            errors.append(f"{rel_glb}: {exc}")
            continue

        mats = g.get("materials", [])
        total_materials += len(mats)
        normal_mat_indices: set[int] = set()
        has_bc = has_mr = has_nrm = False
        glb_has_any_tex = False
        for mi, m in enumerate(mats):
            pbr = m.get("pbrMetallicRoughness", {})
            bc = tex_uri(g, pbr.get("baseColorTexture"))
            mr = tex_uri(g, pbr.get("metallicRoughnessTexture"))
            ao = tex_uri(g, m.get("occlusionTexture"))
            nm = tex_uri(g, m.get("normalTexture"))
            em = tex_uri(g, m.get("emissiveTexture"))
            if not (bc or mr or ao or nm or em):
                mat_name = m.get("name", f"mat[{mi}]")
                flat_materials.append(f"{rel_glb}:{mat_name}")
            else:
                glb_has_any_tex = True
            if bc:
                has_bc = True
                p = (glb.parent / bc).resolve()
                base_uris.add(p)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:baseColor:{bc}")
            if em:
                p = (glb.parent / em).resolve()
                base_uris.add(p)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:emissive:{em}")
            for slot, uri in (("mr", mr), ("ao", ao), ("nrm", nm)):
                if not uri:
                    continue
                if slot == "mr":
                    has_mr = True
                if slot == "nrm":
                    has_nrm = True
                    normal_mat_indices.add(mi)
                p = (glb.parent / uri).resolve()
                lin_uris.setdefault(p, set()).add(slot)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:{slot}:{uri}")

        if mats and not glb_has_any_tex:
            untextured_glbs.append(rel_glb)
        if has_bc and has_mr and has_nrm:
            full_pbr_glbs += 1
        elif has_bc and has_mr and not has_nrm:
            missing_normals.append(rel_glb)

        nodes = g.get("nodes", [])
        scenes = g.get("scenes", [])
        used_meshes = {n["mesh"] for n in nodes if "mesh" in n}
        s0_nodes: list[int] = list(scenes[0].get("nodes", [])) if scenes else []
        s0_visited: set[int] = set()
        while s0_nodes:
            ni = s0_nodes.pop()
            if ni in s0_visited:
                continue
            s0_visited.add(ni)
            s0_nodes.extend(nodes[ni].get("children", []))
        s0_tris = 0
        for ni in s0_visited:
            if "mesh" in nodes[ni]:
                s0_tris += mesh_tris(g, nodes[ni]["mesh"])
        scene0_tris_list.append(s0_tris)
        if s0_tris > OUTLIER_TRIS:
            outliers.append((rel_glb, s0_tris))

        for mi, m in enumerate(g.get("meshes", [])):
            for pi, prim in enumerate(m.get("primitives", [])):
                attrs = prim.get("attributes", {})
                if "TEXCOORD_0" not in attrs:
                    missing_uv0.append(f"{rel_glb}:mesh[{mi}].prim[{pi}]")
                if prim.get("material") in normal_mat_indices and "TANGENT" not in attrs:
                    missing_tangents.append(f"{rel_glb}:mesh[{mi}].prim[{pi}]")
            if mi not in used_meshes and "_lod" in m.get("name", "").lower():
                orphan_lod_meshes += 1
                orphan_lod_tris += mesh_tris(g, mi)

    srgb_linear_errors: list[str] = []
    for p, slots in sorted(lin_uris.items()):
        if p in base_uris or not p.exists() or p.suffix.lower() != ".ktx2":
            continue
        hdr = p.read_bytes()
        if len(hdr) < 64:
            continue
        vk = struct.unpack_from("<I", hdr, 12)[0]
        doff, dlen = struct.unpack_from("<II", hdr, 48)
        tf = hdr[doff + 14] if dlen >= 16 and doff + 15 <= len(hdr) else 0
        if vk in (43, 146) or tf == 2:
            srgb_linear_errors.append(f"{p.name} slots={sorted(slots)} vk={vk} dfd_tf={tf}")

    duplicate_glb_groups = sorted(
        (sorted(paths) for paths in by_sha256.values() if len(paths) > 1),
        key=lambda grp: grp[0],
    )

    rust_glb_refs_count = 0
    missing_rust_glb_refs: list[str] = []
    if not args.skip_rust_check:
        rust_glb_refs_count, missing_rust_glb_refs = cross_check_rust_glb_refs(repo)

    if oversize:
        errors.append(f"oversize >=10MiB: {len(oversize)} ({oversize[:3]})")
    if missing_uris:
        errors.append(f"missing external URIs: {len(missing_uris)} ({missing_uris[:3]})")
    if srgb_linear_errors:
        errors.append(f"sRGB KTX2 on linear PBR slot: {len(srgb_linear_errors)} ({srgb_linear_errors[:5]})")
    if missing_tangents:
        errors.append(f"normal-mapped primitives missing TANGENT: {len(missing_tangents)} ({missing_tangents[:3]})")
    if args.strict_missing_normal and missing_normals:
        errors.append(f"baseColor+MR GLBs missing normalTexture: {len(missing_normals)} ({missing_normals[:5]})")
    if untextured_glbs:
        errors.append(f"completely untextured GLBs: {len(untextured_glbs)} ({untextured_glbs[:5]})")
    if len(flat_materials) > args.max_flat_materials:
        errors.append(
            f"flat untextured materials {len(flat_materials)} > budget {args.max_flat_materials} "
            f"({flat_materials[:5]})"
        )
    if missing_uv0:
        errors.append(f"primitives missing TEXCOORD_0: {len(missing_uv0)} ({missing_uv0[:5]})")
    if duplicate_glb_groups:
        errors.append(f"byte-identical duplicate GLB groups: {len(duplicate_glb_groups)} ({duplicate_glb_groups[:3]})")
    if missing_rust_glb_refs:
        errors.append(
            f"missing Rust string-literal kits/.../*.glb refs: {len(missing_rust_glb_refs)} "
            f"({missing_rust_glb_refs[:5]})"
        )

    outliers.sort(key=lambda kv: -kv[1])
    report = {
        "ok": len(errors) == 0,
        "glb_count": len(glbs),
        "full_pbr_glbs": full_pbr_glbs,
        "untextured_glbs": untextured_glbs,
        "total_materials": total_materials,
        "flat_materials": len(flat_materials),
        "flat_material_samples": flat_materials[:25],
        "missing_uv0": len(missing_uv0),
        "missing_uv0_samples": missing_uv0[:25],
        "duplicate_glb_groups": duplicate_glb_groups,
        "rust_glb_refs_checked": rust_glb_refs_count,
        "missing_rust_glb_refs": missing_rust_glb_refs,
        "scene0_tris_total": sum(scene0_tris_list),
        "scene0_tris_median": statistics.median(scene0_tris_list),
        "orphan_lod_meshes": orphan_lod_meshes,
        "orphan_lod_tris": orphan_lod_tris,
        "outlier_glbs_gt_10k": [{"glb": k, "tris": v} for k, v in outliers],
        "srgb_linear_violations": len(srgb_linear_errors),
        "missing_uris": len(missing_uris),
        "missing_tangents": len(missing_tangents),
        "missing_normals": missing_normals,
        "oversize_files": oversize,
        "errors": errors,
    }
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(
        f"ASSET_AUDIT ok={report['ok']} glbs={report['glb_count']} full_pbr={full_pbr_glbs} "
        f"untextured_glbs={len(untextured_glbs)} flat_mats={len(flat_materials)}/{total_materials} "
        f"missing_uv0={len(missing_uv0)} dup_glbs={len(duplicate_glb_groups)} "
        f"rust_refs={rust_glb_refs_count} missing_rust_refs={len(missing_rust_glb_refs)} "
        f"srgb_lin_err={len(srgb_linear_errors)} missing_uri={len(missing_uris)} "
        f"missing_tan={len(missing_tangents)} missing_nrm={len(missing_normals)} "
        f"scene0_tris={report['scene0_tris_total']} orphan_lods={orphan_lod_meshes} ({orphan_lod_tris} tris) "
        f"outliers_gt10k={len(outliers)}"
    )
    for err in errors:
        print(f"  FAIL: {err}")
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
