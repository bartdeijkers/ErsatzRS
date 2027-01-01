# Publish a full release

Use this guide to publish a non-beta release through the release workflow. The
active matrix currently produces the GitHub release archives and Docker image:

- `ersatzrs-<tag>-linux-x64.tar.gz`
- `ersatzrs-<tag>-linux-arm64.tar.gz`
- `ersatzrs-<tag>-linux-arm.tar.gz`
- `ersatzrs-<tag>-win-x64.zip`
- `ghcr.io/bartdeijkers/ersatzrs:<tag>`
- `ghcr.io/bartdeijkers/ersatzrs:latest` after publication of a stable release, or
  `ghcr.io/bartdeijkers/ersatzrs:alpha` for alpha tags
- GitHub-generated source archives

macOS archives are intentionally omitted for now. Keep this release line focused
on Linux and Windows archives plus GHCR Docker images; restore the two `osx-*`
matrix entries only in a future macOS-targeted release.

For v1.1.0, the maintainer explicitly approved publishing the four completed
archives without Docker after the Docker job timed out. Candidate CI and the
Windows recovery recipe passed; native Linux x64 and Windows x64 package
acceptance passed. The release notes identify the omitted image, glibc 2.39
minimum and approved unverified hardware/platform debt. This exception does not
make the failed Docker job green or waive Docker gates for another release.

Beta tags (`v*.*.*-beta` or `v*.*.*-beta.*`) intentionally take a separate
Windows-only path.
They run only on `[self-hosted, ersatzrs-windows-release]`, stage the
`ersatzrs-<tag>-win-x64.zip` in an unpublished draft prerelease, and do not create
Linux archives or a Docker/GHCR image. Follow the beta acceptance and publication
steps below; a successful beta build does not publish the package.

Do not use `./run.ps1 build` for release packaging. That command is a local dev
one-shot: it builds Leptos assets and starts `ersatzrs-web`. It does not create a
`build/` directory or per-RID release archives.

## Prepare the release commit

A 1.x release must keep every installed 1.x add-on working: add-on contracts
stay backward compatible within a major version
([ADR 0147](../adr/0147-keep-addons-compatible-within-a-host-major-version.md)).
Official add-ons accept `<2.0.0`, so a minor or patch release needs no add-on
repository release first once the installed packages use this range.

For v1.7.0, bundle the published official repository v0.15.1 (TV Guide
teletext 0.1.9); every package accepts `<2.0.0`, so no add-on release is needed.
The release adopts the Next 0.2.12 worker (`next-0.2.12-c020b7ee-ersatzrs.1`),
the ErsatzRS-ffmpeg 2.1.1 runtime as the latest managed release and the
ErsatzTV v26.17.0 parity baseline.

For v1.6.0, keep the bundled official repository v0.15.0: its packages accept
`<2.0.0`, so no add-on release is needed. The release adopts the Next 0.2.11
worker (`next-0.2.11-b4bb136f-ersatzrs.1`) and the ErsatzTV v26.16.0 parity
baseline.

For v1.5.0, bundle the published official repository v0.14.4, the first
catalog in which every package accepts the new host. Operators with an
installed package capped at `<1.5.0` must refresh the catalog and update that
package before upgrading the host. Refreshing the catalog alone updates the
available offers. The notes below for v1.2.0 through v1.4.0 describe the
earlier per-minor caps.

For v1.4.0, publish the official add-on repository v0.11.15 first (TV-guide
teletext 0.1.6 and yt-dlp 0.11.14, host ranges `<1.5.0`); v0.11.13 caps both
add-ons below 1.4. Keep the adopted Next 0.2.8 worker
(`next-0.2.8-9d4635cf-ersatzrs.1`) unchanged.

For v1.3.0, publish the official add-on repository v0.11.13 first (TV-guide
teletext 0.1.3 and yt-dlp 0.11.13, host ranges `<1.4.0`); v0.11.12 caps both
add-ons below 1.3. Keep the adopted Next 0.2.7 worker
(`next-0.2.7-aa0aedb5-ersatzrs.1`) unchanged.

For v1.2.0, prepare and verify the combined official add-on repository v0.11.12
(TV-guide 0.1.2 and yt-dlp 0.11.12). Both older manifests cap host compatibility
below 1.2. Preserve their lower bounds and verify the new `<1.3.0` upper bounds.
Operators should update their add-ons before the host; publication does not
replace an existing installation automatically. Keep the qualified Next rs.7
artifacts unchanged when promoting its existing release to stable/Latest, and
reuse the already stable ErsatzRS-ffmpeg 2.0.9.

Confirm the release commit is ready:

```bash
git status --short
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
./run.sh test-closeout
```

Update `CHANGELOG.md` and any release notes in the same commit if the release
requires them.

Push that commit and satisfy the mandatory
[release-candidate CI gate](../../BUILD.md#release-candidate-ci-gate).
For consecutive Windows beta versions,
check the [metadata-only qualification rule](../../BUILD.md#windows-beta-metadata-exception)
and preserve the source run and exact-candidate checks on the release PR.
Always qualify the downloaded Windows package separately.
If the exact SHA still needs full CI, select `release_candidate=true` in the
self-hosted `ci.yml` dispatch. It automatically checks for reusable PR builds
and successful checks. Verify the resulting full gate against the exact
candidate SHA before tagging.

## Push the release tag

Create and push an annotated tag:

```bash
tag=vX.Y.Z
git tag -a "$tag" -m "$tag"
git push origin "$tag"
```

For non-beta tags, the tag push is the release command. It starts `.github/workflows/release.yml`,
which creates an unpublished GitHub draft, builds the web assets once, builds
each active platform archive, uploads the archives, and publishes the multi-arch
Docker image to GHCR under its version tag. For a stable draft, the existing
`latest` image remains available throughout acceptance. An alpha build still
updates `alpha` after checking its versioned image.

For a beta, push a new immutable annotated beta tag only after exact-SHA CI is
green. The tag is visible before manual package acceptance; the release remains
a draft. Failed candidates consume their beta version: never move or reuse a tag.

## Watch the workflow

Wait for the release workflow to finish:

```bash
gh run list --workflow release.yml --limit 1
gh run watch
```

If `gh run watch` selects the wrong run, open the run from the first command and
watch that run explicitly:

```bash
gh run watch <run-id>
```

## Accept and publish a Windows beta draft

Wait for the exact tag's Windows release job to finish successfully. Confirm
its commit matches the green CI candidate, then download the draft asset into
a fresh temporary directory:

```bash
gh release view "$tag" --json tagName,isDraft,isPrerelease,assets
candidate_dir=$(mktemp -d)
gh release download "$tag" --pattern "ersatzrs-$tag-win-x64.zip" --dir "$candidate_dir"
sha256sum "$candidate_dir/ersatzrs-$tag-win-x64.zip"
```

Require `isDraft` and `isPrerelease` to be true. Record the ZIP digest, verify
its [bundle contents](../reference/release-bundle.md), extract it, and complete
the [Windows acceptance checklist](../../plans/windows-beta-release-hardening.md#mandatory-acceptance-for-the-next-beta)
and current milestone acceptance against those exact bytes. Native Windows
process tests must also cover that source revision. CI alone is not this proof.

Do not publish while the release workflow or a rerun is active. Rerunning it may
replace a draft asset and invalidates acceptance of the previous ZIP. Immediately
before publication, download the asset again into another fresh directory and
require its SHA-256 to match the tested ZIP. Confirm the tag still resolves to
the intended commit and the release is still a draft. Only after every required
gate passes, publish the existing draft:

```bash
gh release edit "$tag" --draft=false
```

Do not rebuild or upload an archive during publication. Re-download the public
asset and require the same digest; verify the release is a prerelease and no
longer a draft. The beta workflow refuses to overwrite published release assets.

## Accept and publish a non-beta draft

After all release jobs succeed, confirm the tag resolves to the exact source
that passed candidate CI. Download all four draft archives into a fresh directory,
record their SHA-256 hashes, and verify the [bundle contents](../reference/release-bundle.md).
Run the web-bundle consistency gate and the current milestone's package/runtime
acceptance against those extracted files. Preserve explicitly approved platform
acceptance debt without describing it as verified.

Confirm no release job, recovery or rerun is active. Download the draft archives
again and require their hashes to match the tested files. Immediately before
publication, compare the versioned Docker index digest with the accepted
`manifest.txt` from `docker-manifest` (or `docker-recovery-evidence` after
recovery). Stop on any difference and repeat acceptance with the new bytes.

```bash
docker buildx imagetools inspect "ghcr.io/bartdeijkers/ersatzrs:$tag" --format '{{json .Manifest}}' |
  python3 -c 'import json,sys; sys.exit(json.load(sys.stdin)["digest"] != json.load(open("manifest.txt"))["digest"])'
```

Once both comparisons pass, publish those existing bytes.

```bash
gh release edit "$tag" --draft=false --prerelease=false --latest
```

Re-download the published archives and compare the hashes again. Do not rebuild
or replace assets during publication. Verify the release is neither a draft nor
a prerelease. Publishing a stable release starts **Promote stable Docker image**.
Wait for this workflow to finish. It verifies the three Linux platforms on the
versioned image, checks that GitHub Latest still names this release and copies
the verified index by digest to `latest`. It then checks the channel digest.

If promotion fails or the publication event did not start a run, confirm the
tag is still GitHub Latest and the versioned image matches the accepted
`docker-manifest` report (or `docker-recovery-evidence` after recovery). Retry
promotion without rebuilding the image or republishing the archives:

```bash
gh workflow run release-docker-promote.yml --ref main -f tag="$tag"
```

## Verify the published non-beta release

Confirm the release has the active binary archives:

```bash
gh release view "$tag" --json tagName,assets,url
```

Confirm the GHCR version and channel have the same digest and include
`linux/amd64`, `linux/arm64` and `linux/arm/v7`:

```bash
docker buildx imagetools inspect "ghcr.io/bartdeijkers/ersatzrs:$tag"
channel=latest # use alpha for an alpha tag
docker buildx imagetools inspect "ghcr.io/bartdeijkers/ersatzrs:$channel"
```

## When GitHub-hosted minutes are exhausted

If you need to restore macOS archives for a future release, re-add the two
`osx-*` matrix entries and use GitHub-hosted macOS runners or a macOS
self-hosted runner. The current Linux/Windows/Docker matrix avoids
GitHub-hosted minutes.

## When GitHub Actions cannot build everything

A local Windows fallback can restore only the Windows archive; it does not
produce the Linux archives.

### Verify or rotate the bundled official add-ons

Every native package and runtime image carries the same published repository ZIP
under `assets/official-addons/` beside the server executable. Run
`python3 scripts/release/verify-official-addons.py --package-root PATH` against
the extracted native directory or a copy of the image's `/usr/local/bin`.
This compares the ZIP, license and provenance with the pins in the application
source used for that release.

When rotating the snapshot, download `ErsatzRS-addons.zip` from the official
repository's published stable GitHub release. Compare its size and SHA-256 with
the release asset metadata. Copy the complete ZIP unchanged, copy the license
from the exact release commit and update `assets/official-addons/pin.json` in
the same change. A release-asset digest verifies the downloaded bytes but is
not an independent publisher signature. Run
`python3 scripts/release/verify-official-addons.py --manifests` to validate the
contained manifests and the four target entrypoints per add-on. Verify host
compatibility through an offline first run on the intended host version before
accepting the new snapshot.

### Recover a Docker build recipe failure

If the archive source has passed CI but the Docker build recipe fails, preserve
the release tag and successful archives. Correct and verify the Dockerfile on
main, push the correction, and wait for its CI. Once the original release run
has completed, dispatch `release-docker-recovery.yml` with the existing stable
`tag`, its full `source_sha`, and the original release `assets_run` ID.

The recovery workflow checks out the immutable application tag and replaces only
`Dockerfile.release` with the corrected recipe. It requires an unpublished stable
draft, successful CI for the application source, and a successful web-assets job
from the matching release run. It reuses that web bundle, records the recipe diff,
and labels the image with both source and recipe revisions. It publishes and
verifies only the three-platform versioned image for a draft. Include the
recovery run and recipe revision in release acceptance evidence. The failed
original Docker job remains a failed build.

When the maintainer has already published the verified archives without the
image, dispatch the same workflow with `published_release` enabled. It then
requires that the tag is the current latest stable release. After the rebuild
the same promotion workflow checks GitHub Latest again before updating
`latest`. All other source, CI and web-asset checks stay unchanged.

### Recover a Windows Python setup failure

If the original Windows job passed its native build and startup tests but failed
only at Python setup, install Python 3.12 or newer in the Windows runner account's
PATH. Preserve the accepted application tag, successful Linux archives and shared
web-assets artifact. Commit and push the workflow correction, wait for its green
CI, then dispatch `release-windows-recovery.yml` with the existing stable `tag`,
its full `source_sha`, and the original release `assets_run` ID.

The recovery requires an unpublished stable draft, complete successful CI for the
exact application source, successful matching web assets, and the original Windows
job's terminal Python setup failure. Other original platform jobs may continue;
do not rerun the original Windows job in parallel. Recovery checks out only the
accepted application source with the warm target preserved, repeats the native
build and startup tests, verifies the matched web bundle and pinned Next staging,
and replaces only the Windows draft asset. Its offline Next tests come from the
corrected recovery revision and run against the accepted application's unchanged
staging implementation and manifest; they check bytes/provenance on every host
and POSIX execute permissions only on POSIX hosts. It rechecks the guards before upload
and records the archive checksum, application source and recovery workflow
revision. Include the green recovery run in release acceptance evidence; the
original failed Windows job remains a failure. Perform actual packaged Windows
startup and playback acceptance before publishing the stable draft.
