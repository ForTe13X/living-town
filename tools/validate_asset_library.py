"""Report 13 Stage 1-3 CI validator for assets/kits/models/*.glb and referenced KTX2 PBR maps (stdlib only).

Hard gates enforced (non-zero exit when violated):
  1. Valid glTF 2.0 binary header & JSON chunk, zero files >= 10 MiB.
  2. Zero missing external image URIs.
  3. Zero sRGB KTX2 color-space tags (`vkFormat == 146` or DFD transfer `== 2`) on standalone
     `metallicRoughnessTexture`, `occlusionTexture`, or `normalTexture` bindings (prevents
     regression of the 162-file roughness-squaring bug fixed in v7f).
  4. Zero normal-mapped primitives missing `TANGENT`.
  5. Zero PBR (`baseColor` + `metallicRoughness`) GLBs missing `normalTexture`.

Informational budgets reported for Stage 3 cleanup:
  - Scene-0 triangle totals/median/outliers (`> 10,000` tris).
  - Unreferenced embedded `_lod*` mesh counts & triangle overhead.
  - Flat untextured `baseColorFactor`-only materials (tracked for future vehicle trim sheet).
"""
import argparse
import json
import pathlib
import statistics
import struct
import sys

MAX_FILE_BYTES = 10 * 1024 * 1024
OUTLIER_TRIS = 10_000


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


def main() -> int:
    ap = argparse.ArgumentParser(description="Validate GLB & KTX2 asset library against Report 13 gates.")
    ap.add_argument("--repo", type=pathlib.Path, default=pathlib.Path("."))
    ap.add_argument("--out", type=pathlib.Path, default=None, help="Optional JSON report path")
    ap.add_argument("--strict-missing-normal", action="store_true", default=True)
    args = ap.parse_args()

    models_dir = args.repo / "assets" / "kits" / "models"
    glbs = sorted(models_dir.glob("*.glb"))
    if not glbs:
        print(f"ERROR: no GLBs found under {models_dir}", file=sys.stderr)
        return 2

    errors: list[str] = []
    base_uris: set[pathlib.Path] = set()
    lin_uris: dict[pathlib.Path, set[str]] = {}
    missing_uris: list[str] = []
    missing_tangents: list[str] = []
    missing_normals: list[str] = []
    oversize: list[str] = []
    outliers: list[tuple[str, int]] = []
    scene0_tris_list: list[int] = []
    orphan_lod_meshes = 0
    orphan_lod_tris = 0
    flat_materials = 0
    total_materials = 0
    full_pbr_glbs = 0

    for glb in glbs:
        sz = glb.stat().st_size
        if sz >= MAX_FILE_BYTES:
            oversize.append(f"{glb.name} ({sz} B)")
        try:
            g = parse_glb_json(glb)
        except Exception as exc:
            errors.append(f"{glb.name}: {exc}")
            continue

        mats = g.get("materials", [])
        total_materials += len(mats)
        normal_mat_indices: set[int] = set()
        has_bc = has_mr = has_nrm = False
        for mi, m in enumerate(mats):
            pbr = m.get("pbrMetallicRoughness", {})
            bc = tex_uri(g, pbr.get("baseColorTexture"))
            mr = tex_uri(g, pbr.get("metallicRoughnessTexture"))
            ao = tex_uri(g, m.get("occlusionTexture"))
            nm = tex_uri(g, m.get("normalTexture"))
            if not (bc or mr or ao or nm):
                flat_materials += 1
            if bc:
                has_bc = True
                p = (glb.parent / bc).resolve()
                base_uris.add(p)
                if not p.exists():
                    missing_uris.append(f"{glb.name}:baseColor:{bc}")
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
                    missing_uris.append(f"{glb.name}:{slot}:{uri}")
        if has_bc and has_mr and has_nrm:
            full_pbr_glbs += 1
        elif has_bc and has_mr and not has_nrm:
            missing_normals.append(glb.name)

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
            outliers.append((glb.name, s0_tris))

        for mi, m in enumerate(g.get("meshes", [])):
            for prim in m.get("primitives", []):
                if prim.get("material") in normal_mat_indices and "TANGENT" not in prim.get("attributes", {}):
                    missing_tangents.append(f"{glb.name}:mesh[{mi}]")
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
        if vk == 146 or tf == 2:
            srgb_linear_errors.append(f"{p.name} slots={sorted(slots)} vk={vk} dfd_tf={tf}")

    if oversize:
        errors.append(f"oversize >=10MiB: {len(oversize)} ({oversize[:3]})")
    if missing_uris:
        errors.append(f"missing external URIs: {len(missing_uris)} ({missing_uris[:3]})")
    if srgb_linear_errors:
        errors.append(f"sRGB KTX2 on linear PBR slot: {len(srgb_linear_errors)} ({srgb_linear_errors[:5]})")
    if missing_tangents:
        errors.append(f"normal-mapped primitives missing TANGENT: {len(missing_tangents)} ({missing_tangents[:3]})")
    if args.strict_missing_normal and missing_normals:
        errors.append(f"baseColor+MR GLBs missing normalTexture: {len(missing_normals)} ({missing_normals})")

    outliers.sort(key=lambda kv: -kv[1])
    report = {
        "ok": len(errors) == 0,
        "glb_count": len(glbs),
        "full_pbr_glbs": full_pbr_glbs,
        "total_materials": total_materials,
        "flat_materials": flat_materials,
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
