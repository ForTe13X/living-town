"""Publish a complete character kit after its meshes, textures and manifest agree."""

from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
import shutil
import tempfile


class _RestoreFailed(RuntimeError):
    """Keep the original files on disk if even the rollback was blocked."""


def _snapshot(folder):
    return {p.relative_to(folder): sha256(p.read_bytes()).digest()
            for p in folder.rglob("*") if p.is_file()}


def _publish(source, destination, before, backup):
    after = _snapshot(source)
    if before.keys() - after.keys():
        raise RuntimeError("Character bake removed files from the source kit")
    changed = [p for p, digest in after.items() if before.get(p) != digest]
    # Write the catalog last. Avoid touching byte-identical files watched by Bevy.
    changed.sort(key=lambda p: (p.name == "character_manifest.json", p))
    if _snapshot(destination) != before:
        raise RuntimeError("Character assets changed during the bake")
    published = []
    try:
        for path in changed:
            target = destination / path
            if path in before:
                (backup / path).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(target, backup / path)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
            (source / path).replace(target)
            published.append(path)
    except BaseException:
        # Per-file replacements are atomic. Also restore earlier files if,
        # for example, another application has the manifest open on Windows.
        failed = []
        for path in reversed(published):
            try:
                if path in before:
                    (backup / path).replace(destination / path)
                else:
                    (destination / path).replace(source / path)
            except OSError:
                failed.append(str(path))
        if failed:
            raise _RestoreFailed(f"Restore {failed} manually. Backup at {backup}")
        raise


@contextmanager
def character_stage(assets: Path):
    """Keep partial work off the live asset path, including failed Blender runs."""
    live = assets / "kits" / "characters"
    tote = assets / "kits" / "models" / "prop_woven_market_tote.glb"
    # Same volume as the destination, outside kits/ and its global rig scan.
    stage = Path(tempfile.mkdtemp(dir=assets, prefix=".character-bake-"))
    cleanup = True
    try:
        candidate = stage / "kits" / "characters"
        shutil.copytree(live, candidate)
        before = _snapshot(candidate)
        prop = stage / tote.relative_to(assets)
        if tote.is_file():
            prop.parent.mkdir(parents=True)
            shutil.copy2(tote, prop)
        yield stage
        if prop.is_file() != tote.is_file() or (prop.is_file() and prop.read_bytes() != tote.read_bytes()):
            raise RuntimeError("Character accessory changed during the bake")
        _publish(candidate, live, before, stage / "backup")
    except _RestoreFailed:
        cleanup = False
        raise
    finally:
        if cleanup:
            shutil.rmtree(stage)
