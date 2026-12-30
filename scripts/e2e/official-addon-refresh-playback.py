#!/usr/bin/env python3
"""Qualify official catalog promotion while one Linux channel is continuously decoded.

Supply the matched server/site, the published v0.13.0 ZIP and the three existing
TSDuck calibration clips. The isolated host imports that archive and installs its
actual package. Only the previous-profile ownership and saved publication are
seeded. Sources then requests the real, anonymous public release check.
"""
import argparse
import contextlib
import hashlib
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import tomllib
from urllib.parse import urlencode
from urllib.request import urlopen
import zipfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SOURCE = "org.ersatzrs.repository.official"
ADDON = "org.ersatzrs.addon.yt-dlp"
OLD_VERSION = "v0.13.0"
OLD_SHA = "c19f3e38db590b2f268481779167f0f94843f382272a1071ca199b8b3902f7bd"
OLD_SIZE = 1020877


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def json_digest(value):
    return hashlib.sha256(
        json.dumps(value, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()


def package_tree(path):
    files = sorted(
        (p.relative_to(path).as_posix(), digest(p)) for p in path.rglob("*") if p.is_file()
    )
    require(files, "installed package directory is empty")
    return json_digest(files)


class OwnerForm(HTMLParser):
    def __init__(self):
        super().__init__()
        self.in_form = False
        self.owner = None

    def handle_starttag(self, tag, attributes):
        attrs = dict(attributes)
        if tag == "form":
            self.in_form = attrs.get("action") == "/admin-api/addons/official-source"
        if tag == "input" and self.in_form and attrs.get("name") == "expected_owner":
            self.owner = attrs.get("value")

    def handle_endtag(self, tag):
        if tag == "form":
            self.in_form = False


class Host:
    def __init__(self, args, folder):
        self.root = folder
        self.db = folder / "test.db"
        self.server = args.server.resolve()
        self.site = args.site_root.resolve()
        self.env = os.environ.copy()
        if args.ffmpeg_dir:
            bindir = args.ffmpeg_dir.resolve() / "bin"
            self.env.update(
                ErsatzRS_FFMPEG__PATH=str(bindir / "ffmpeg"),
                ErsatzRS_FFPROBE__PATH=str(bindir / "ffprobe"),
            )
        runner = HERE.parent / "test-ffmpeg.sh"
        # Keep the selected filenames and library search path, including split overrides.
        keys = ("FFMPEG_PATH", "FFPROBE_PATH", "PATH", "LD_LIBRARY_PATH")
        selected = subprocess.check_output(
            [runner, "printenv", *keys], env={"LD_LIBRARY_PATH": "", **self.env}, text=True
        )
        self.env.update(zip(keys, selected.splitlines(), strict=True))
        if not self.env["LD_LIBRARY_PATH"]:
            del self.env["LD_LIBRARY_PATH"]
        for cmd in ("curl", "sqlite3", "tsanalyze", "tsp", "jq"):
            require(shutil.which(cmd, path=self.env["PATH"]), f"missing required tool {cmd}")
        self.ffmpeg_version = subprocess.check_output(
            [self.env["FFMPEG_PATH"], "-version"], env=self.env, text=True
        ).splitlines()[0]
        require(re.search(r"version (?:n)?9[.\s]", self.ffmpeg_version), "FFmpeg 9 is required")
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        self.base = f"http://127.0.0.1:{port}"
        self.env.update(
            DATABASE_URL=f"sqlite:{self.db}",
            ERSATZRS_DATABASE__URL=f"sqlite:{self.db}",
            ErsatzRS_DATABASE__URL=f"sqlite:{self.db}",
            LEPTOS_SITE_ADDR=f"127.0.0.1:{port}",
            LEPTOS_SITE_ROOT=str(self.site),
            LEPTOS_OUTPUT_NAME="ersatzrs-web",
            ERSATZRS_APP_STATE_DIR=str(folder / "state"),
            ERSATZRS_APP_DATA_DIR=str(folder / "data"),
            ErsatzRS_FFMPEG__PATH=self.env["FFMPEG_PATH"],
            ErsatzRS_FFPROBE__PATH=self.env["FFPROBE_PATH"],
        )
        self.process = None
        self.log = (folder / "server.log").open("wb")

    @contextlib.contextmanager
    def connection(self):
        with contextlib.closing(sqlite3.connect(self.db, timeout=15)) as db:
            db.row_factory = sqlite3.Row
            db.execute("PRAGMA foreign_keys = ON")
            with db:
                yield db

    def start(self):
        self.process = subprocess.Popen(
            [self.server],
            cwd=self.server.parent,
            env=self.env,
            stdout=self.log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        end = time.monotonic() + 120
        while time.monotonic() < end:
            require(self.process.poll() is None, "host exited during startup")
            try:
                with urlopen(self.base + "/healthz", timeout=2) as response:
                    if response.status == 200:
                        return
            except OSError:
                time.sleep(0.25)
        raise RuntimeError("host startup timed out")

    def stop(self):
        if self.process is not None:
            if self.process.poll() is None:
                os.killpg(self.process.pid, signal.SIGTERM)
                try:
                    self.process.wait(timeout=12)
                except subprocess.TimeoutExpired:
                    os.killpg(self.process.pid, signal.SIGKILL)
                    self.process.wait(timeout=5)
            self.process = None

    def curl(self, route, *args):
        return subprocess.check_output(
            [
                "curl",
                "--silent",
                "--show-error",
                "--fail",
                "--max-time",
                "75",
                *args,
                self.base + route,
            ],
            env=self.env,
            text=True,
        )

    def form(self, route, fields):
        return self.curl(
            route, "--data", urlencode(fields), "-o", "/dev/null", "-w", "%{redirect_url}"
        )

    def check_now(self):
        form = OwnerForm()
        form.feed(self.curl("/settings/addons?view=sources"))
        require(
            form.owner and re.fullmatch(r"[a-f0-9]{64}", form.owner),
            "Sources did not render a reviewable owner",
        )
        target = self.form(
            "/admin-api/addons/official-source",
            {"action": "check_now", "expected_owner": form.owner},
        )
        require("official=requested" in target, "Sources declined the manual catalog check")

    def source(self):
        with self.connection() as db:
            row = db.execute(
                """SELECT Version,ArchiveSha256,Generation,AutomaticUpdates,Downloaded,LastSuccess,RefreshError,
                                      Enabled,ManualPending FROM OfficialAddonSource WHERE Id=1"""
            ).fetchone()
            return dict(row)

    def install_offered_package(self):
        # The matched executable and WASM share the module's generated server-function suffix.
        suffixes = set()
        for wasm in (self.site / "pkg").glob("*.wasm"):
            suffixes.update(
                re.findall(rb"/admin-api/install_addon_package([0-9]+)", wasm.read_bytes())
            )
        require(
            len(suffixes) == 1, "matched site does not identify a unique add-on installer endpoint"
        )
        suffix = suffixes.pop().decode()

        def serverfn(name, fields):
            return json.loads(
                self.curl(
                    "/admin-api/" + name + suffix,
                    "--header",
                    "Accept: application/json",
                    "--data",
                    urlencode(fields),
                )
            )

        overview = serverfn("load_addon_overview", {})
        offer = next(
            row
            for row in overview["available"]
            if row["repository_id"] == SOURCE and row["addon"]["id"] == ADDON
        )
        require(
            offer["addon"]["version"] == "0.11.14" and offer["review_token"],
            "wrong prior offered add-on",
        )
        serverfn(
            "install_addon_package",
            {
                "repository_id": SOURCE,
                "addon_id": ADDON,
                "adopt_legacy": "false",
                "review_token": offer["review_token"],
            },
        )


def gate(host, body, *args):
    command = 'source "$1"; shift; ' + body
    subprocess.run(
        ["bash", "-c", command, "qualification", HERE / "tsduck-playback-gate.sh", *args],
        env=host.env,
        cwd=host.root,
        check=True,
    )


def previous_profile(host, archive):
    # First let the normal repository importer derive paths, manifest JSON and
    # all offer digests from the actual published ZIP. Only this disposable
    # upgrade fixture assigns the previously promoted official ownership.
    require(
        archive.stat().st_size == OLD_SIZE and digest(archive) == OLD_SHA, "wrong v0.13.0 archive"
    )
    with host.connection() as db:
        db.execute("CREATE TABLE QualificationExistingProfile(Id INTEGER PRIMARY KEY)")
    host.start()
    host.form("/admin-api/addons/unknown-sources", {"enabled": "true"})
    receipt = json.loads(
        host.curl("/admin-api/addons/repository-bundle", "--form", f"file=@{archive}")
    )
    require(receipt["ok"] and receipt["repository"]["id"] == SOURCE, "previous ZIP import failed")
    host.form("/admin-api/addons/unknown-sources", {"enabled": "false"})
    host.stop()
    with host.connection() as db:
        previous = db.execute(
            "SELECT Kind,RootPath FROM AddonSource WHERE Id=?", (SOURCE,)
        ).fetchone()
        require(previous["Kind"] == "bundle", "old snapshot did not pass the normal importer")
        saved = host.root / "state/addons/official/downloaded" / OLD_SHA
        saved.mkdir(parents=True)
        shutil.copyfile(archive, saved / "repository.zip")
        os.rename(previous["RootPath"], saved / "source")
        with zipfile.ZipFile(archive) as release:
            for entry in release.infolist():
                if not entry.is_dir():
                    require(
                        (saved / "source" / entry.filename).read_bytes() == release.read(entry),
                        "imported tree does not match the previous release",
                    )
        db.execute(
            "UPDATE AddonSource SET Kind='official',RootPath=? WHERE Id=?",
            (str(saved / "source"), SOURCE),
        )
        db.execute(
            """UPDATE OfficialAddonSource SET State='active',Enabled=1,AutomaticUpdates=0,Downloaded=1,
                      Version=?,ArchiveSha256=?,Generation=1 WHERE Id=1""",
            (OLD_VERSION, OLD_SHA),
        )
    host.start()
    host.install_offered_package()
    host.stop()


def seed_saved_projection(host, clips):
    gate(host, 'CALIB_DIR="$1"; CAL_PLAYOUT_COVER=420; seed_db "$2" 1', clips, host.db)
    # A previous saved list already published as a system playlist, linked to
    # actual playable library media. Revision without SnapshotVersion is the
    # supported legacy publication shape from the revision-storage migration.
    # Record the last match alongside its generated playlist. A NULL LastMatch
    # asks the hourly worker to immediately re-match and rebuild that playlist.
    with host.connection() as db:
        db.execute(
            "INSERT INTO AddonSetting(AddonId,Key,Value) VALUES (?, 'MEDIA_STORAGE_PATH', ?)",
            (ADDON, str(host.root / "operator-media")),
        )
        group = db.execute(
            "INSERT INTO PlaylistGroup(Name,IsSystem) VALUES('Qualification',1)"
        ).lastrowid
        playlist = db.execute(
            "INSERT INTO Playlist(Name,IsSystem,PlaylistGroupId) VALUES('Saved calibration',1,?)",
            (group,),
        ).lastrowid
        db.execute(
            'INSERT INTO PlaylistItem("Index",PlaylistId,CollectionType,MediaItemId) VALUES(0,?,10,1)',
            (playlist,),
        )
        saved = db.execute(
            """INSERT INTO AddonMediaList(AddonId,ProviderId,SourceUrl,Name,ItemCount,GeneratePlaylist,
                    PlaylistId,ReviewState,PublishedRevision,DraftRevision,LastMatch)
                    VALUES(?,'qualification-list','https://example.test/qualification','Saved calibration',1,1,?,2,1,1,CURRENT_TIMESTAMP)""",
            (ADDON, playlist),
        ).lastrowid
        db.execute(
            """INSERT INTO AddonMediaListItem(AddonMediaListId,ProviderId,DisplayTitle,Kind,MediaItemId,Rank,Title,Published,ContentKind)
                   VALUES(?,'calibration-1','Calibration 1',0,1,0,'Calibration 1',1,2)""",
            (saved,),
        )
        db.execute(
            "INSERT INTO AddonMediaListRevision(AddonMediaListId,Revision,CompletedAt) VALUES(?,1,datetime('now'))",
            (saved,),
        )
        require(
            not db.execute("PRAGMA foreign_key_check").fetchall(),
            "invalid seeded list or publication",
        )


def field_hashes(table, rows, identity):
    # Keep paths, settings and row keys out of logs even when a check fails.
    return {
        f"{table}[{json_digest(row[identity])[:12]}]": {
            column: json_digest(value) for column, value in row.items()
        }
        for row in rows
    }


def changed_fields(before, after):
    changes = []
    for row in sorted(before.keys() | after.keys()):
        if row not in before or row not in after:
            state = "added" if row in after else "removed"
            values = after[row] if row in after else before[row]
            changes.append(f"{row} {state} {json_digest(values)[:12]}")
            continue
        for field in sorted(before[row]):
            old, new = before[row][field], after[row][field]
            if old != new:
                changes.append(f"{row}.{field} {old[:12]} -> {new[:12]}")
    return changes


def observed_state(host):
    with host.connection() as db:
        db.execute("BEGIN")  # One consistent SQLite snapshot across all compared tables.
        installed = dict(
            db.execute("SELECT * FROM AddonInstallation WHERE AddonId=?", (ADDON,)).fetchone()
        )
        require(
            installed["Version"] == "0.11.14" and installed["SourceId"] == SOURCE,
            "prior official installation missing",
        )
        require(installed["Enabled"] == 0, "unexpected change to installed enablement")
        settings = [
            dict(r)
            for r in db.execute("SELECT * FROM AddonSetting WHERE AddonId=? ORDER BY Key", (ADDON,))
        ]
        require(
            any(row["Key"] == "MEDIA_STORAGE_PATH" and row["Value"] for row in settings),
            "saved setting missing",
        )
        contents = {}
        for table in (
            "AddonMediaList",
            "AddonMediaListItem",
            "AddonMediaListRevision",
            "Playlist",
            "PlaylistItem",
        ):
            rows = [dict(r) for r in db.execute(f'SELECT * FROM "{table}" ORDER BY Id')]
            require(rows, f"empty preservation fixture for {table}")
            contents[table] = rows
        require(
            db.execute(
                """SELECT COUNT(*) FROM AddonMediaList l JOIN AddonMediaListItem i ON i.AddonMediaListId=l.Id
            JOIN PlaylistItem p ON p.PlaylistId=l.PlaylistId AND p.MediaItemId=i.MediaItemId JOIN Movie m ON m.Id=p.MediaItemId
            JOIN AddonMediaListRevision r ON r.AddonMediaListId=l.Id AND r.Revision=l.PublishedRevision
            WHERE l.AddonId=? AND i.Published=1""",
                (ADDON,),
            ).fetchone()[0]
            == 1,
            "published playlist projection unavailable",
        )
        details = field_hashes("AddonInstallation", [installed], "AddonId")
        details.update(field_hashes("AddonSetting", settings, "Key"))
        for table, rows in contents.items():
            details.update(field_hashes(table, rows, "Id"))
        return {
            "version": installed["Version"],
            "enabled": bool(installed["Enabled"]),
            "installation_row_sha256": json_digest(installed),
            "package_sha256": installed["PackageSha256"],
            "installed_tree_sha256": package_tree(Path(installed["InstallPath"])),
            "manifest_sha256": json_digest(json.loads(installed["ManifestJson"])),
            "permissions_sha256": json_digest(json.loads(installed["ManifestJson"])["permissions"]),
            "settings_sha256": json_digest(settings),
            "saved_list_and_publication_sha256": json_digest(contents),
        }, details


class Capture:
    """One HTTP request, one TS recording and one continuously running A/V decoder."""

    def __init__(self, host):
        self.host = host
        self.path = host.root / "watch.ts"
        self.stop = threading.Event()
        self.sample = (0, 0, None)
        self.started = time.monotonic()
        self.max_gap = 0
        self.error = None
        self.log = (host.root / "decoder.log").open("wb")
        self.decoder = subprocess.Popen(
            [
                host.env["FFMPEG_PATH"],
                "-hide_banner",
                "-nostdin",
                "-loglevel",
                "error",
                "-stats_period",
                "0.25",
                "-progress",
                "pipe:1",
                "-threads",
                "2",
                "-readrate",
                "1",
                "-i",
                "pipe:0",
                "-map",
                "0:v:0",
                "-map",
                "0:a:0",
                "-fps_mode",
                "passthrough",
                "-f",
                "null",
                "-",
            ],
            env=host.env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self.log,
        )
        self.feed = threading.Thread(target=self.receive, daemon=True)
        self.progress = threading.Thread(target=self.observe, daemon=True)
        self.progress.start()
        self.feed.start()

    def receive(self):
        try:
            with urlopen(
                self.host.base + "/iptv/channel/1.ts?mode=ts-legacy", timeout=15
            ) as stream, self.path.open("wb") as file:
                remainder = b""
                while not self.stop.is_set():
                    data = stream.read1(65536)
                    require(data, "the only playback connection reached early EOF")
                    data = remainder + data
                    end = len(data) - len(data) % 188
                    remainder = data[end:]
                    if end:
                        file.write(data[:end])
                        self.decoder.stdin.write(data[:end])
        except Exception as error:
            self.error = str(error)
        finally:
            with contextlib.suppress(BrokenPipeError):
                self.decoder.stdin.close()

    def observe(self):
        # A -progress record is only complete at its progress= terminator.
        # Publish one immutable sample so frame and media time always match.
        frame = media_us = 0
        for line in self.decoder.stdout:
            key, _, value = line.strip().partition(b"=")
            if key == b"out_time_us" and value.isdigit():
                media_us = int(value)
            elif key == b"frame" and value.strip().isdigit():
                frame = int(value)
            elif key == b"progress" and frame > self.sample[0]:
                now = time.monotonic()
                previous = self.sample[2]
                if previous is not None and not self.stop.is_set():
                    self.max_gap = max(self.max_gap, now - previous)
                self.sample = (frame, media_us, now)

    def verify_progress(self):
        require(not self.error, f"playback failed: {self.error}")
        require(
            os.fstat(self.log.fileno()).st_size == 0,
            "FFmpeg reported a decode error during live playback",
        )
        require(
            self.decoder.poll() is None, "decoder exited before the after-promotion observation"
        )
        require(self.feed.is_alive(), "capture thread stopped")
        previous = self.sample[2]
        if previous is not None:
            require(
                time.monotonic() - previous < 2 and self.max_gap < 2,
                f"realtime decoding stalled (current {time.monotonic()-previous:.2f}s, worst {self.max_gap:.2f}s)",
            )

    def mark(self):
        frame, media_us, sampled_at = self.sample
        return {
            "frame": frame,
            "media_us": media_us,
            "sample_seconds": sampled_at - self.started,
            "observed_seconds": time.monotonic() - self.started,
        }

    def wait(self, predicate, timeout, message):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.verify_progress()
            if predicate():
                return self.mark()
            time.sleep(0.10)
        raise RuntimeError(message)

    def close(self):
        self.stop.set()
        try:
            self.feed.join(timeout=17)
            require(not self.feed.is_alive(), "read of live TS could not be stopped")
            self.decoder.wait(timeout=12)
        finally:
            if self.decoder.poll() is None:
                self.decoder.kill()
                self.decoder.wait()
            self.log.close()
        self.progress.join(timeout=2)


def qualify(host, args):
    previous_profile(host, args.old_archive)
    seed_saved_projection(host, args.calibration_dir)
    host.start()
    original = host.source()
    require(
        original["Version"] == OLD_VERSION
        and original["ArchiveSha256"] == OLD_SHA
        and not original["AutomaticUpdates"]
        and original["Enabled"],
        "previous catalog failed restart",
    )
    before, before_fields = observed_state(host)
    capture = Capture(host)
    try:
        start = capture.wait(
            lambda: capture.sample[0] >= 30 and capture.sample[1] >= 1_000_000,
            45,
            "channel did not decode",
        )
        require(host.source() == original, "catalog changed before manual request")
        host.check_now()

        def promoted():
            state = host.source()
            require(
                not state["RefreshError"],
                "remote catalog check failed: " + str(state["RefreshError"]),
            )
            return (
                state["Generation"] > original["Generation"]
                and state["LastSuccess"]
                and state["Downloaded"]
            )

        change = capture.wait(promoted, 160, "no verified publication was observed")
        end = capture.wait(
            lambda: capture.sample[1] >= change["media_us"] + 4_000_000
            and time.monotonic() - capture.started >= change["observed_seconds"] + 3,
            15,
            "no decoded media after catalog promotion",
        )
        require(
            start["frame"] < change["frame"] < end["frame"],
            "frames did not span the actual promotion",
        )
    finally:
        capture.close()
    require(
        not capture.error and capture.decoder.returncode == 0,
        "live decoder or feed failed at close",
    )
    media_seconds = (end["media_us"] - start["media_us"]) / 1_000_000
    wall_seconds = end["sample_seconds"] - start["sample_seconds"]
    delivery_ratio = media_seconds / wall_seconds
    require(
        delivery_ratio >= 0.95,
        f"realtime media/wall delivery ratio {delivery_ratio:.3f} is below 95%",
    )
    state = host.source()
    require(
        state["Generation"] == original["Generation"] + 1
        and not state["AutomaticUpdates"]
        and not state["ManualPending"],
        "unexpected generation or policy after manual check",
    )
    pin = json.loads((REPO / "assets/official-addons/pin.json").read_text())

    def stable_version(tag):
        require(re.fullmatch(r"v\d+\.\d+\.\d+", tag), "invalid stable version")
        return tuple(map(int, tag[1:].split(".")))

    require(
        stable_version(state["Version"]) >= stable_version(pin["version"]),
        "published release predates application pin",
    )
    saved = (
        host.root / "state/addons/official/downloaded" / state["ArchiveSha256"] / "repository.zip"
    )
    require(
        digest(saved) == state["ArchiveSha256"],
        "promoted archive digest differs from its stored identity",
    )
    if state["Version"] == pin["version"]:
        require(
            digest(saved) == pin["sha256"],
            "published catalog differs from the verified application release",
        )
    # Future compatible releases may withdraw this add-on. Compare the
    # actual published directory to discovery even when the offer disappeared.
    manifest_path = f"addons/{ADDON}/addon.toml"
    with zipfile.ZipFile(saved) as released:
        expected_offer = (
            tomllib.loads(released.read(manifest_path).decode())["version"]
            if manifest_path in released.namelist()
            else None
        )
    with host.connection() as db:
        row = db.execute(
            "SELECT Version FROM AddonSourceOffer WHERE AddonId=? AND SourceId=?", (ADDON, SOURCE)
        ).fetchone()
        offer = row["Version"] if row else None
    require(offer == expected_offer, "available offer differs from the promoted release")
    if state["Version"] == "v0.13.2":
        require(offer == "0.11.16", "expected the pinned release's newer yt-dlp offer")
    after, after_fields = observed_state(host)
    if before != after:
        changes = changed_fields(before_fields, after_fields)
        changed_checks = [
            f"{key} {str(before[key])[:12]} -> {str(after[key])[:12]}"
            for key in before
            if before[key] != after[key]
        ]
        raise RuntimeError(
            f"catalog refresh changed {', '.join(changed_checks)}; "
            f"{len(changes)} changed database field hashes: {', '.join(changes[:24])}"
        )
    gate(
        host,
        'WORKDIR="$1"; validate_ts "$2" official-refresh; checks_summary',
        host.root,
        capture.path,
    )
    return {
        "previous_catalog": original,
        "promoted_catalog": state,
        "offered_version": offer,
        "installed_before": before,
        "installed_after": after,
        "decode_before_request": start,
        "decode_at_promotion": change,
        "decode_after_promotion": end,
        "max_decoded_frame_gap_seconds": round(capture.max_gap, 3),
        "decoded_media_wall_ratio": round(delivery_ratio, 3),
        "live_decoder_errors": 0,
        "transport_bytes": capture.path.stat().st_size,
        "server_sha256": digest(host.server),
        "ffmpeg": host.ffmpeg_version,
        "tsduck": "passed",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("server", "site-root", "old-archive", "calibration-dir", "report"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--ffmpeg-dir", type=Path)
    args = parser.parse_args()
    for key in ("server", "site_root", "old_archive", "calibration_dir", "report"):
        setattr(args, key, getattr(args, key).resolve())
    require(
        all((args.calibration_dir / f"cal_{i}.mkv").is_file() for i in range(1, 4)),
        "missing calibration inputs",
    )
    with tempfile.TemporaryDirectory(prefix="ersatzrs-refresh-playback-") as work:
        host = Host(args, Path(work))
        try:
            result = qualify(host, args)
        except Exception:
            for log in ("server.log", "decoder.log"):
                path = Path(work) / log
                if path.exists():
                    print(f"{log} (last lines)", flush=True)
                    print(
                        "\n".join(path.read_text(errors="replace").splitlines()[-12:]), flush=True
                    )
            raise
        finally:
            host.stop()
            host.log.close()
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(result, indent=2) + "\n")
    print(
        f'{result["previous_catalog"]["Version"]} to {result["promoted_catalog"]["Version"]}, '
        f'{result["decode_after_promotion"]["frame"]} decoded frames, unchanged installation and published playlist.'
    )


if __name__ == "__main__":
    main()
