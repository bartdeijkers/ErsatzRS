#!/usr/bin/env python3
"""Exercise the packaged host's official catalog in disposable online, offline and upgrade profiles."""

import argparse
import contextlib
import csv
import hashlib
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import socket
import socketserver
import sqlite3
import stat
import runpy
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile

ROOT = Path(__file__).resolve().parents[2]
PIN_DIR = ROOT / "assets/official-addons"
PIN = json.loads((PIN_DIR / "pin.json").read_bytes())
NEXT = json.loads((ROOT / "scripts/release/next-patches/manifest.json").read_bytes())
PLATFORMS = {"linux-x64": "linux/amd64", "linux-arm64": "linux/arm64",
             "linux-arm": "linux/arm/v7", "win-x64": "windows/amd64"}
FIRST_OFFICIAL_MIGRATION = 202612021500
SOURCES = "/settings/addons?view=sources"
ACTION = "/admin-api/addons/official-source"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def command(argv, **kwargs):
    return subprocess.run(argv, check=True, stdout=subprocess.PIPE, timeout=90, **kwargs).stdout


def unpack(archive, dest):
    if zipfile.is_zipfile(archive):
        with zipfile.ZipFile(archive) as source:
            for info in source.infolist():
                target = (dest / info.filename).resolve()
                require(target.is_relative_to(dest) and not stat.S_ISLNK(info.external_attr >> 16),
                        "invalid ZIP member")
            source.extractall(dest)
    else:
        with tarfile.open(archive, "r:gz") as source:
            source.extractall(dest, filter="data")
    binary = "ersatzrs-web.exe" if os.name == "nt" else "ersatzrs-web"
    roots = [path.parent for path in dest.rglob(binary)]
    require(len(roots) == 1, "archive must contain one packaged server")
    return roots[0]


def verify_package(root, rid):
    win = rid == "win-x64"
    executable = root / ("ersatzrs-web.exe" if win else "ersatzrs-web")
    result = {"executable_sha256": sha(executable)}
    with executable.open("rb") as binary:
        header = binary.read(64)
        if win:
            require(header[:2] == b"MZ", "expected Windows executable")
            binary.seek(int.from_bytes(header[60:64], "little"))
            require(binary.read(6) == b"PE\0\0\x64\x86", "expected Windows x64")
        else:
            machine = {"linux-x64": 62, "linux-arm64": 183, "linux-arm": 40}[rid]
            require(header[:4] == b"\x7fELF" and int.from_bytes(header[18:20], "little") == machine,
                    "archive ELF does not match claimed RID")
    runpy.run_path(str(ROOT / "scripts/release/verify-official-addons.py"))["verify_files"](root)
    declared = NEXT["runtime_packages"][rid]["payload_sha256"]
    origin = json.loads((root / "next/origin.json").read_bytes())
    require(origin["rid"] == rid and origin["payload_sha256"] == declared, "incorrect Next origin")
    for filename, digest in declared.items():
        path = root / ("next" if filename == "LICENSE" else "") / filename
        require(sha(path) == digest, f"incorrect Next {filename}")
    result.update(next_origin_sha256=sha(root / "next/origin.json"),
                  css_sha256=sha(root / "site/bundle.css"), bundle_sha256=PIN["sha256"])
    return result


@contextlib.contextmanager
def read_only(root):
    """Make only the temporary extraction immutable, including creation of new siblings."""
    if os.name == "nt":
        sid = next(csv.reader([command(["whoami", "/user", "/fo", "csv", "/nh"]).decode(errors="replace").strip()]))[-1]
        require(re.fullmatch(r"S-\d+(?:-\d+)+", sid), "cannot identify package test principal")
        # Deny the specific DELETE right (DE). The basic D mask also
        # denies SYNCHRONIZE, preventing CreateProcess on the extracted EXEs.
        command(["icacls", str(root), "/deny", f"*{sid}:(OI)(CI)(WD,AD,WEA,WA,DC,DE)"])
    else:
        for path in [*root.rglob("*"), root]:
            if not path.is_symlink():
                path.chmod(path.stat().st_mode & ~0o222)
    try:
        try:
            with (root / ".oad-write-probe").open("xb"):
                pass
        except PermissionError:
            pass
        else:
            raise RuntimeError("installation is writable; run native qualification as a non-root user")
        yield
    finally:
        if os.name == "nt":
            command(["icacls", str(root), "/remove:d", f"*{sid}"])
        else:
            for path in [root, *root.rglob("*")]:
                if not path.is_symlink():
                    path.chmod(path.stat().st_mode | stat.S_IWUSR)


def historical_profile(db):
    """Apply the historical SQLite migrations with the same ledger/checksums SQLx validates."""
    # The connection context commits the fixture but does not close its
    # handle. Release it before the package opens or removes the database.
    with contextlib.closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("""CREATE TABLE _sqlx_migrations (
            version BIGINT PRIMARY KEY, description TEXT NOT NULL,
            installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)""")
        for path in sorted((ROOT / "migrations").glob("*.sql")):
            version, description = path.stem.split("_", 1)
            if int(version) >= FIRST_OFFICIAL_MIGRATION:
                continue
            data = path.read_bytes()
            conn.executescript(data.decode("utf-8"))
            conn.execute("INSERT INTO _sqlx_migrations(version,description,success,checksum,execution_time) VALUES(?,?,1,?,0)",
                         (int(version), description.replace("_", " "), hashlib.sha384(data).digest()))
        require(not conn.execute("SELECT 1 FROM sqlite_schema WHERE name='OfficialAddonSource'").fetchone(),
                "upgrade fixture already contains official repository state")
        conn.execute("INSERT INTO ConfigElement(Key,Value) VALUES('addons.allow_unverified_sources','true')")
        conn.execute("INSERT INTO ConfigElement(Key,Value) VALUES('oad.qualification.marker','preserve')")
        return conn.execute("SELECT MAX(version),COUNT(*) FROM _sqlx_migrations").fetchone()


def database(profile, query, parameters=()):
    uri = (profile / "candidate.db").as_uri() + "?mode=ro"
    with contextlib.closing(sqlite3.connect(uri, uri=True, timeout=3)) as conn:
        conn.row_factory = sqlite3.Row
        return [dict(row) for row in conn.execute(query, parameters)]


def policy(profile):
    return database(profile, """SELECT State,Enabled,AutomaticUpdates,Version,ArchiveSha256,
      Downloaded,LastAttempt,LastSuccess,RefreshError,Generation FROM OfficialAddonSource WHERE Id=1""")[0]


def offers(profile):
    return database(profile, "SELECT AddonId,Version FROM AddonSourceOffer WHERE SourceId=? ORDER BY AddonId",
                    (PIN["repository_id"],))


def bundled_offers():
    with zipfile.ZipFile(PIN_DIR / "ErsatzRS-addons.zip") as archive:
        manifests = [tomllib.loads(archive.read(entry).decode()) for entry in archive.namelist()
                     if re.fullmatch(r"addons/[^/]+/addon\.toml", entry)]
    require(manifests, "bundle contains no offers")
    return sorted(({"AddonId": m["id"], "Version": m["version"]} for m in manifests),
                  key=lambda row: row["AddonId"])


class SourceToken(HTMLParser):
    def __init__(self):
        super().__init__()
        self.in_form = False
        self.tokens = set()

    def handle_starttag(self, tag, attributes):
        fields = dict(attributes)
        if tag == "form":
            self.in_form = fields.get("action") == ACTION
        if tag == "input" and self.in_form and fields.get("name") == "expected_owner":
            self.tokens.add(fields.get("value"))

    def handle_endtag(self, tag):
        if tag == "form":
            self.in_form = False


class DenyProxy(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def __init__(self):
        self.denied = 0

        class Reject(socketserver.StreamRequestHandler):
            def handle(self):
                self.connection.settimeout(3)
                if self.rfile.readline(4096).startswith(b"CONNECT api.github.com:443 "):
                    self.server.denied += 1
                self.wfile.write(b"HTTP/1.1 503 Offline\r\nConnection: close\r\n\r\n")

        super().__init__(("127.0.0.1", 0), Reject)


def wait(check, timeout, label):
    end = time.monotonic() + timeout
    while True:
        try:
            value = check()
        except (ConnectionError, urllib.error.URLError, TimeoutError, sqlite3.OperationalError):
            value = None
        if value:
            return value
        if time.monotonic() >= end:
            raise RuntimeError(f"timed out waiting for {label}")
        time.sleep(1)


def managed_identity(root, rid):
    tag = (root / "current-tag").read_text().strip()
    require(tag == ffmpeg_tag(), "offline prerequisite has the wrong managed FFmpeg tag")
    hashes = {}
    for tool in ("ffmpeg", "ffprobe"):
        name = tool + (".exe" if rid == "win-x64" else "")
        files = list((root / "current").rglob(name))
        require(len(files) == 1, f"expected one managed {name}")
        hashes[name] = sha(files[0])
        real = files[0].with_name(name + ".real")
        if real.is_file():
            hashes[real.name] = sha(real)
    return {"tag": tag, "sha256": hashes}


def ffmpeg_tag():
    runtime = (ROOT / "crates/ersatzrs-ffmpeg/src/runtime.rs").read_text()
    return re.search(r'DEFAULT_MANAGED_FFMPEG_TAG: &str = "([^"]+)"', runtime)[1]


def clean_environment():
    # Keep system/user toolchain configuration out of the acceptance profile.
    allow = {"PATH", "SystemRoot", "SYSTEMROOT", "WINDIR", "COMSPEC", "PATHEXT", "SYSTEMDRIVE",
             "LD_LIBRARY_PATH", "LANG", "LC_ALL", "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY",
             "https_proxy", "http_proxy", "no_proxy", "SSL_CERT_FILE", "SSL_CERT_DIR"}
    return {key: value for key, value in os.environ.items() if key in allow}


def windows_host_options():
    import ctypes

    # Git Bash can pass an ignored Ctrl+C flag to Python. A private console
    # isolates the signal, but the host still inherits that flag at launch.
    if not ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False):
        raise ctypes.WinError()
    info = subprocess.STARTUPINFO()
    info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    return {"startupinfo": info, "creationflags": subprocess.CREATE_NEW_CONSOLE}


def graceful_windows(pid):
    # The packaged Windows launcher uses exactly this Ctrl+C/console contract.
    helper = """
import ctypes, sys, time
k=ctypes.windll.kernel32
k.FreeConsole()
if not k.AttachConsole(int(sys.argv[1])) or not k.SetConsoleCtrlHandler(None,True):
    raise ctypes.WinError()
if not k.GenerateConsoleCtrlEvent(0,0):
    raise ctypes.WinError()
time.sleep(.4)
"""
    command([sys.executable, "-c", helper, str(pid)], creationflags=subprocess.DETACHED_PROCESS)


class Host:
    def __init__(self, args, package, profile, offline):
        self.args, self.package, self.profile, self.offline = args, package, profile, offline
        self.image = args.image or args.runtime_image
        self.container = None
        self.child = None
        self.proxy = None
        self.log = None
        self.receipt = {}

    def __enter__(self):
        try:
            self.start()
            return self
        except BaseException as error:
            self.note_failure(error)
            try:
                self.stop()
            except Exception as stop_error:
                error.add_note(f"Host cleanup: {stop_error}")
            raise

    def __exit__(self, *exc):
        self.stop()

    def note_failure(self, error):
        # Paths, publisher URLs and control sequences must never reach CI logs.
        # Report known milestones from the tail, never arbitrary log text.
        try:
            if self.container:
                tail = subprocess.run(["docker", "logs", "--tail", "80", self.container],
                                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                      timeout=10, check=True).stdout
            elif self.log:
                with (self.profile / "host.log").open("rb") as log:
                    log.seek(max(0, log.seek(0, os.SEEK_END) - 65536))
                    tail = log.read()
            else:
                return
        except (OSError, subprocess.SubprocessError):
            return
        lines = tail.decode("utf-8", "replace").splitlines()[-80:]
        markers = ("GLIBC_2.39", "FFmpeg runtime acquisition failed", "Access is denied",
                   "FFmpeg 9 runtime detected", "Next runtime ready", "local programme timezone is unavailable",
                   "ersatzrs-web listening", "received Ctrl+C", "received SIGTERM",
                   "timed out draining background tasks", "shutdown complete")
        observed = [marker for marker in markers if any(marker in line for line in lines)]
        error.add_note("Packaged host markers in last 80 lines: " + (", ".join(observed) or "none"))

    def start(self):
        for folder in ("state", "data", "tmp"):
            (self.profile / folder).mkdir(exist_ok=True)
            if self.image:
                (self.profile / folder).chmod(0o777)
        if self.image:
            self.profile.chmod(0o777)
            base = "/data"
            port = 8409
        else:
            base = str(self.profile)
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
        self.base = f"http://127.0.0.1:{port}"
        db_url = f"sqlite:{base}/candidate.db"
        env = {"HOME": base, "USERPROFILE": base, "TMPDIR": base + "/tmp",
               "TEMP": base + "/tmp", "TMP": base + "/tmp", "LOCALAPPDATA": base + "/data",
               "APPDATA": base + "/data", "DATABASE_URL": db_url,
               "ERSATZRS_APP_STATE_DIR": base + "/state", "ERSATZRS_APP_DATA_DIR": base + "/data",
               "ERSATZRS_FFMPEG_RELEASE_TAG": ffmpeg_tag(),
               "LEPTOS_SITE_ADDR": f"127.0.0.1:{port}", "LEPTOS_OUTPUT_NAME": "ersatzrs-web"}
        if self.offline:
            env["ERSATZRS_FFMPEG_DOWNLOAD"] = "false"
        if self.image:
            name = "oad-host-" + uuid.uuid4().hex
            cmd = ["docker", "run", "-d", "--pull=never", "--name", name,
                   "--platform", PLATFORMS[self.args.rid], "--read-only",
                   "--tmpfs", "/tmp:rw,nosuid,nodev", "-v", f"{self.profile}:/data"]
            if self.offline:
                cmd += ["--network", "none"]
            if self.package:
                cmd += ["-v", f"{self.package}:/opt/package:ro", "--entrypoint", "/opt/package/ersatzrs-web"]
                env["LEPTOS_SITE_ROOT"] = "/opt/package/site"
            for key, value in env.items():
                cmd += ["-e", key + "=" + value]
            self.container = name
            command(cmd + [self.image])
        else:
            env["LEPTOS_SITE_ROOT"] = str(self.package / "site")
            env["XDG_CACHE_HOME"] = base + "/tmp"
            env["XDG_CONFIG_HOME"] = base + "/state"
            env["XDG_DATA_HOME"] = base + "/data"
            if self.offline:
                self.proxy = DenyProxy()
                threading.Thread(target=self.proxy.serve_forever, daemon=True).start()
                for key in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"):
                    env[key] = "http://127.0.0.1:" + str(self.proxy.server_address[1])
                env.update(NO_PROXY="127.0.0.1,localhost,::1", no_proxy="127.0.0.1,localhost,::1")
            binary = self.package / ("ersatzrs-web.exe" if os.name == "nt" else "ersatzrs-web")
            kwargs = {"start_new_session": os.name != "nt"}
            if os.name == "nt":
                kwargs.update(windows_host_options())
            self.log = (self.profile / "host.log").open("ab")
            self.child = subprocess.Popen([binary], cwd=self.profile, env=clean_environment() | env,
                                          stdout=self.log, stderr=subprocess.STDOUT, **kwargs)
        wait(lambda: self.http("/healthz")[0] == 200, self.args.timeout, "healthy packaged host")
        assert_config(self.profile, "ffmpeg.paths_managed", "true")
        print(f"Healthy {self.profile.name} host ({'offline' if self.offline else 'online'})", flush=True)

    def http(self, path, fields=None):
        data = urllib.parse.urlencode(fields).encode() if fields is not None else None
        if self.container:
            cmd = ["docker", "exec", self.container, "curl", "--max-time", "8", "--noproxy", "*",
                   "-sS", "-w", "\n%{http_code}", "-L"]
            if data is not None:
                cmd += ["--data", data.decode()]
            response = subprocess.run(cmd + [self.base + path], capture_output=True, timeout=20)
            if response.returncode:
                state = command(["docker", "inspect", "-f", "{{.State.Running}}", self.container]).strip()
                require(state == b"true", "packaged container stopped before readiness")
                return 0, b""
            body, status = response.stdout.rsplit(b"\n", 1)
            return int(status), body
        require(self.child.poll() is None, "packaged host exited before readiness")
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        try:
            with opener.open(self.base + path, data=data, timeout=8) as response:
                return response.status, response.read()
        except urllib.error.HTTPError as error:
            return error.code, b""

    def change(self, action, field=None):
        code, source = self.http(SOURCES)
        require(code == 200, "Sources page was unavailable")
        form = SourceToken()
        form.feed(source.decode())
        require(len(form.tokens) == 1, "Sources did not supply a consistent owner token")
        token = form.tokens.pop()
        require(isinstance(token, str) and re.fullmatch("[0-9a-f]{64}", token), "invalid owner token")
        endpoint = ACTION
        fields = {"expected_owner": token}
        if action == "automatic":
            endpoint += "/automatic"
            if field:
                fields["automatic"] = "true"
        else:
            fields["action"] = action
        require(self.http(endpoint, fields)[0] == 200, f"Sources action failed: {action}")

    def stop(self):
        try:
            if self.container:
                try:
                    # Only the owned bind mount is writable. Make test directories removable
                    # by the host runner after the image's service user has finished writing.
                    subprocess.run(["docker", "exec", self.container, "sh", "-c",
                                    'find /data -type d -user "$(id -u)" -exec chmod a+rwx {} +'],
                                   capture_output=True, timeout=30)
                    command(["docker", "stop", "-t", "45", self.container])
                    code = command(["docker", "inspect", "-f", "{{.State.ExitCode}}", self.container]).strip()
                    require(code == b"0", "container did not shut down cleanly")
                except BaseException as error:
                    self.note_failure(error)
                    raise
                finally:
                    subprocess.run(["docker", "rm", "-f", "-v", self.container], capture_output=True, timeout=30)
            elif self.child:
                try:
                    require(self.child.poll() is None, "host exited unexpectedly")
                    if os.name == "nt":
                        graceful_windows(self.child.pid)
                    else:
                        self.child.send_signal(signal.SIGTERM)
                    require(self.child.wait(timeout=45) == 0, "host did not shut down cleanly")
                except BaseException as error:
                    self.note_failure(error)
                    raise
                finally:
                    if self.child.poll() is None:
                        if os.name == "nt":
                            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.child.pid)],
                                           capture_output=True, timeout=15)
                        else:
                            os.killpg(self.child.pid, signal.SIGKILL)
                        self.child.wait(timeout=15)
        finally:
            if self.proxy:
                self.receipt["publisher_connect_denied"] = self.proxy.denied
                self.proxy.shutdown()
                self.proxy.server_close()
            if self.log:
                self.log.close()


def image_metadata(image, rid, revision):
    meta = json.loads(command(["docker", "image", "inspect", image]))[0]
    target = PLATFORMS[rid].split("/")
    require(meta["Os"] == target[0] and meta["Architecture"] == target[1], "wrong image platform")
    if len(target) == 3:
        require(meta.get("Variant") == target[2], "wrong ARM image variant")
    require((meta["Config"].get("Labels") or {}).get("org.opencontainers.image.revision") == revision,
            "wrong image source revision")
    daemon = command(["docker", "info", "--format", "{{.Architecture}}"]).decode().strip().lower()
    require(daemon in ("x86_64", "amd64"), "this acceptance matrix requires an x64 Docker host")
    return {"id": meta["Id"], "platform": PLATFORMS[rid], "daemon_architecture": daemon, "revision": revision}


def image_identity(image, rid):
    prefix = ["docker", "run", "--rm", "--pull=never", "--network", "none", "--read-only",
              "--platform", PLATFORMS[rid], "--entrypoint"]
    folder = "/usr/local/bin/"
    source = "assets/official-addons/"
    expected = {source + filename: sha(PIN_DIR / filename) for filename in
                ("pin.json", "LICENSE", "ErsatzRS-addons.zip")}
    declared = NEXT["runtime_packages"][rid]["payload_sha256"]
    expected.update({("next/" if name == "LICENSE" else "") + name: digest
                     for name, digest in declared.items()})
    files = [*expected, "ersatzrs-web", "next/origin.json", "site/bundle.css"]
    output = command(prefix + ["sha256sum", image] + [folder + name for name in files])
    measured = {name.removeprefix(folder): digest for line in output.decode().splitlines()
                for digest, name in [line.split(maxsplit=1)]}
    require(all(measured.get(k) == v for k, v in expected.items()), "image asset bytes differ from source pins")
    origin = json.loads(command(prefix + ["cat", image, folder + "next/origin.json"]))
    require(origin["rid"] == rid and origin["payload_sha256"] == declared, "incorrect packaged Next origin")
    return {"executable_sha256": measured["ersatzrs-web"], "bundle_sha256": PIN["sha256"],
            "next_origin_sha256": measured["next/origin.json"], "css_sha256": measured["site/bundle.css"]}


def new_profile(work, name, managed=None):
    profile = work / name
    profile.mkdir()
    if managed:
        dest = profile / "state/ffmpeg"
        dest.mkdir(parents=True)
        for link in (managed / "current").rglob("*"):
            if link.is_symlink():
                require(not Path(os.readlink(link)).is_absolute() and link.resolve().is_relative_to((managed / "current").resolve()),
                        "managed runtime contains a link outside the provisioned payload")
        shutil.copytree(managed / "current", dest / "current", symlinks=True)
        shutil.copyfile(managed / "current-tag", dest / "current-tag")
    return profile


def assert_registered(profile, state, enabled, automatic):
    actual = policy(profile)
    require((actual["State"], actual["Enabled"], actual["AutomaticUpdates"]) ==
            (state, enabled, automatic), f"unexpected source policy after {state} transition")
    return actual


def successful_online(profile):
    actual = policy(profile)
    return actual if actual["LastSuccess"] and not actual["RefreshError"] else None


def assert_config(profile, key, expected):
    require(database(profile, "SELECT Value FROM ConfigElement WHERE Key=?", (key,)) ==
            [{"Value": expected}], "existing profile setting was changed")


def scope(args, package, work, identity, report):
    online = new_profile(work, "online", args.ffmpeg_root)
    with Host(args, package, online, False) as host:
        status, css = host.http("/public/bundle.css")
        require(status == 200 and hashlib.sha256(css).hexdigest() == identity["css_sha256"],
                "host is not serving its packaged admin assets")
        # A first-start automatic check is already due. If it has just finished,
        # record that real outcome; do not generate another publisher request.
        observed = wait(lambda: successful_online(online), args.timeout, "successful online catalog check")
        assert_registered(online, "active", 1, 1)
        require(offers(online), "no offers after successful online check")
        require(not database(online, "SELECT AddonId FROM AddonInstallation"), "bootstrap installed an add-on")
        report["online"] = observed

    managed = online / "state/ffmpeg"
    report["ffmpeg"] = managed_identity(managed, args.rid)
    offline = new_profile(work, "offline", managed)
    with Host(args, package, offline, True) as host:
        observed = wait(lambda: policy(offline)["RefreshError"], args.timeout, "denied publisher check")
        require(observed == "network", "offline check did not report a network failure")
        fresh = assert_registered(offline, "active", 1, 1)
        require(fresh["ArchiveSha256"] == PIN["sha256"] and fresh["Version"] == PIN["version"]
                and not fresh["Downloaded"] and fresh["LastAttempt"] and not fresh["LastSuccess"],
                "offline first run did not retain the verified bundle")
        catalog = offers(offline)
        require(catalog == bundled_offers(), "offline available offers differ from the bundle")
        require(not database(offline, "SELECT AddonId FROM AddonInstallation"), "offline bootstrap installed packages")
        trust = database(offline, "SELECT Value FROM ConfigElement WHERE Key='addons.allow_unverified_sources'")
        require(not trust or trust[0]["Value"].lower() == "false", "opening bundled offers enabled unknown sources")
        host.change("automatic", False)
        assert_registered(offline, "active", 1, 0)
        host.change("disable")
        disabled = assert_registered(offline, "active", 0, 0)
    if host.proxy:
        require(host.receipt["publisher_connect_denied"] > 0, "offline proxy observed no publisher CONNECT")
    report["offline"] = {"initial": fresh, "offers": catalog,
                         "network": "docker-network-none" if host.image else "denied-https-proxy",
                         **host.receipt}
    with Host(args, package, offline, True) as host:
        restarted = assert_registered(offline, "active", 0, 0)
        require(restarted["Generation"] == disabled["Generation"] and restarted["LastAttempt"] == disabled["LastAttempt"],
                "restart reset the saved policy or performed a disabled check")
        host.change("enable")
        assert_registered(offline, "active", 1, 0)
        host.change("remove")
        assert_registered(offline, "removed", 0, 0)
        require(not offers(offline), "removed official offers are still registered")
    with Host(args, package, offline, True):
        assert_registered(offline, "removed", 0, 0)
        require(not offers(offline), "removed source was automatically recreated")
    report["restart"] = {"disabled_and_auto_off": restarted, "removed_survived_restart": True}

    upgrade = new_profile(work, "upgrade", managed)
    prior_version, count = historical_profile(upgrade / "candidate.db")
    if args.image or args.runtime_image:
        (upgrade / "candidate.db").chmod(0o666)
    with Host(args, package, upgrade, True) as host:
        before = assert_registered(upgrade, "existing", 0, 0)
        require(not offers(upgrade) and before["LastAttempt"] is None, "upgrade opted an older profile in")
        assert_config(upgrade, "oad.qualification.marker", "preserve")
        assert_config(upgrade, "addons.allow_unverified_sources", "true")
        host.change("adopt")
        after = assert_registered(upgrade, "active", 1, 0)
        require(offers(upgrade) == bundled_offers(), "explicit adoption did not expose the offline offers")
    report["upgrade"] = {"prior_schema_version": prior_version, "prior_migrations": count,
                         "existing": before, "after_explicit_adoption": after}
    report["clean_shutdowns"] = 5


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--archive", type=Path)
    source.add_argument("--image", help="already-loaded production image with its OCI source revision")
    parser.add_argument("--runtime-image", help="RID-matched local image for an emulated archive")
    parser.add_argument("--rid", required=True, choices=PLATFORMS)
    parser.add_argument("--sha", required=True, help="full source commit used to build the candidate")
    parser.add_argument("--ffmpeg-root", type=Path, help="optional pre-provisioned managed ffmpeg directory")
    parser.add_argument("--evidence", required=True, type=Path)
    parser.add_argument("--timeout", type=int, default=360, help="maximum seconds for each readiness or check wait")
    args = parser.parse_args()
    require(bool(re.fullmatch(r"[a-f0-9]{40}", args.sha)), "full lowercase commit SHA required")
    require(command(["git", "-C", str(ROOT), "rev-parse", "HEAD"]).decode().strip() == args.sha,
            "source checkout differs from requested candidate revision")
    require(args.timeout > 0, "timeout must be positive")
    require(not args.runtime_image or args.archive, "--runtime-image requires --archive")
    container = args.runtime_image or args.image
    if container:
        require(os.name != "nt" and args.rid != "win-x64", "Docker qualification requires a Linux host and target")
    else:
        native = ("win" if os.name == "nt" else platform.system().lower(), platform.machine().lower())
        expected = {"linux-x64": {("linux", "x86_64")}, "win-x64": {("win", "amd64"), ("win", "x86_64")}}
        require(native in expected.get(args.rid, set()), "archive RID requires native x64 or an emulation container")
    if args.ffmpeg_root:
        args.ffmpeg_root = args.ffmpeg_root.resolve(strict=True)
        managed_identity(args.ffmpeg_root, args.rid)
    source_edits = command(["git", "-C", str(ROOT), "status", "--porcelain", "--untracked-files=normal", "--",
                            "crates", "migrations", "assets", "scripts/release", "Dockerfile.release",
                            "Cargo.toml", "Cargo.lock", ".github"])
    report = {"rid": args.rid, "source_sha": args.sha, "bundle_version": PIN["version"],
              "source_state": "modified" if source_edits.strip() else "clean",
              "execution": ("emulated" if args.rid in ("linux-arm", "linux-arm64") else "native"),
              "kind": "image" if args.image else "archive", "passed": False}
    args.evidence.parent.mkdir(parents=True, exist_ok=True)
    try:
        if container:
            report["image"] = image_metadata(container, args.rid, args.sha)
        with tempfile.TemporaryDirectory(prefix="ersatzrs-official-host-") as temp:
            work = Path(temp).resolve()
            package = None
            if args.archive:
                report["archive_sha256"] = sha(args.archive)
                extraction = work / "package"
                extraction.mkdir()
                package = unpack(args.archive, extraction)
                identity = verify_package(package, args.rid)
            else:
                identity = image_identity(args.image, args.rid)
            report["package"] = identity
            # Docker mounts the package or image root read-only; Unix/Windows archives
            # run under the tester's ordinary account with a verified read-only extraction.
            guard = read_only(package) if package and not container else contextlib.nullcontext()
            with guard:
                scope(args, package, work, identity, report)
        report["passed"] = True
    finally:
        args.evidence.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Packaged official catalog qualification passed ({args.rid}, {report['kind']})")


if __name__ == "__main__":
    main()
