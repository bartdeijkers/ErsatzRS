#!/usr/bin/env python3
"""Check an unpacked host package's official add-on snapshot against the source pin."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import stat
import subprocess
import tempfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[2]
ASSET_DIR = Path("assets/official-addons")
PIN = ROOT / ASSET_DIR / "pin.json"
RIDS = ("linux-x64", "linux-arm64", "linux-arm", "win-x64")


def verify_files(root):
    folder = root / ASSET_DIR
    pin = json.loads(PIN.read_bytes())
    if (folder / "pin.json").read_bytes() != PIN.read_bytes():
        raise ValueError("packaged official add-on pin differs from source")
    archive = folder / "ErsatzRS-addons.zip"
    if archive.stat().st_size != pin["size"]:
        raise ValueError("official add-on ZIP size differs from pin")
    for path, digest in [(archive, pin["sha256"]), (folder / "LICENSE", pin["license_sha256"])]:
        with path.open("rb") as source:
            if hashlib.file_digest(source, "sha256").hexdigest() != digest:
                raise ValueError(f"{path.name} SHA-256 differs from pin")
    return archive, pin


def verify_manifests(archive_path, pin, validator):
    # The validator receives only manifest bytes. Never extract or execute an entrypoint.
    with zipfile.ZipFile(archive_path) as archive, tempfile.TemporaryDirectory() as temp_dir:
        if archive.testzip() is not None:
            raise ValueError("official add-on ZIP failed CRC checking")
        names = set()
        package_dirs = set()
        for entry in archive.infolist():
            name = PurePosixPath(entry.filename)
            key = entry.filename.rstrip("/").casefold()
            if (name.is_absolute() or ".." in name.parts or "\\" in entry.filename
                    or ":" in entry.filename or key in names or stat.S_ISLNK(entry.external_attr >> 16)):
                raise ValueError(f"unsafe or duplicate ZIP entry {entry.filename!r}")
            names.add(key)
            if name.parts[:1] == ("addons",) and len(name.parts) > 1:
                package_dirs.add(name.parts[1])
        if not package_dirs:
            raise ValueError("official repository contains no add-ons")
        temp = Path(temp_dir)
        repository = temp / "repository.toml"
        repository.write_bytes(archive.read("repository.toml"))
        with repository.open("rb") as source:
            if tomllib.load(source)["id"] != pin["repository_id"]:
                raise ValueError("repository identity differs from pin")
        documents = [repository]
        for index, package in enumerate(sorted(package_dirs)):
            folder = PurePosixPath("addons", package)
            manifest = archive.read(str(folder / "addon.toml"))
            addon = tomllib.loads(manifest.decode("utf-8"))
            if addon["id"] != package:
                raise ValueError(f"mismatched add-on ID in {folder}")
            for rid in RIDS:
                entrypoint = folder / addon["entrypoints"][rid]["path"]
                if archive.getinfo(str(entrypoint)).file_size == 0:
                    raise ValueError(f"empty {rid} entrypoint in {folder}")
            # Isolate identical manifest filenames without using archive-supplied paths.
            document = temp / str(index) / "addon.toml"
            document.parent.mkdir()
            document.write_bytes(manifest)
            documents.append(document)
        subprocess.run([*validator, *documents], cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package-root", type=Path, default=ROOT,
                        help="Directory containing the executable and assets/ (default: source tree)")
    parser.add_argument("--manifests", action="store_true", help="Also validate contracts and required RID entrypoints")
    parser.add_argument("--validator", type=Path, help="Prebuilt ersatzrs-addon-validator for --manifests")
    args = parser.parse_args()
    archive, pin = verify_files(args.package_root)
    if args.manifests:
        validator = [args.validator.resolve()] if args.validator else ["cargo", "xtask", "validate-addon-manifest"]
        verify_manifests(archive, pin, validator)
    print(f"Verified {pin['repository']} {pin['version']} sha256:{pin['sha256']}")


if __name__ == "__main__":
    main()
