#!/usr/bin/env python3
"""Verify a versioned GHCR index and promote only its verified digest."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess


IMAGETOOLS = ["docker", "buildx", "imagetools"]
REQUIRED = {"linux/amd64", "linux/arm64", "linux/arm/v7"}


def inspect_index(reference, report):
    raw = subprocess.check_output(
        [*IMAGETOOLS, "inspect", reference, "--format", "{{json .Manifest}}"], text=True
    )
    Path(report).write_text(raw, encoding="utf-8")
    index = json.loads(raw)
    digest = index["digest"]
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise SystemExit(f"Invalid digest for {reference}")
    platforms = set()
    for entry in index["manifests"]:
        platform = entry.get("platform") or {}
        name = f"{platform.get('os')}/{platform.get('architecture')}"
        variant = platform.get("variant")
        if variant and (name, variant) not in {("linux/arm64", "v8"), ("linux/amd64", "v1")}:
            name += "/" + variant
        platforms.add(name)
    missing = REQUIRED - platforms
    if missing:
        raise SystemExit(f"{reference} lacks platforms: {', '.join(sorted(missing))}")
    print(f"Verified {reference} at {digest}")
    return digest


def require_latest(repository, tag):
    release = json.loads(subprocess.check_output(
        ["gh", "api", f"repos/{repository}/releases/latest"], text=True
    ))
    if (release["tag_name"] != tag or release["draft"] or release["prerelease"]
            or not release["published_at"]):
        raise SystemExit(f"{tag} is not the latest published stable release")


def publish(repository, tag, action):
    image = "ghcr.io/" + repository.lower()
    if action == "latest" and not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise SystemExit("Only a stable version tag may become latest")
    digest = inspect_index(f"{image}:{tag}", "manifest.txt")
    if action == "latest":
        # Check after all waiting and inspection, including in recovery runs.
        require_latest(repository, tag)
        channel = "latest"
    elif "-alpha" in tag:
        channel = "alpha"
    else:
        # Tag builds and draft recoveries stop at the versioned image.
        return
    target = f"{image}:{channel}"
    subprocess.run([*IMAGETOOLS, "create", "-t", target, f"{image}@{digest}"], check=True)
    if inspect_index(target, "channel-manifest.txt") != digest:
        raise SystemExit(f"{target} does not match the verified {tag} index")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["stage", "latest"])
    args = parser.parse_args()
    publish(os.environ["GITHUB_REPOSITORY"], os.environ["VERSION"], args.action)
