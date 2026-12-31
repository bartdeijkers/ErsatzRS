#!/usr/bin/env python3
"""Verify a viewer's requested clip on two public outputs inside one running Block."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import datetime as dt
from http.cookiejar import CookieJar
from ipaddress import IPv4Address
from itertools import accumulate
import json
import os
from pathlib import Path
import re
import shutil
import socket
import sqlite3
import subprocess
import tempfile
from threading import Timer
import time
import tomllib
from urllib.parse import urlencode
from urllib.request import build_opener, HTTPCookieProcessor
import xml.etree.ElementTree as ET

import jukebox


def now():
    return dt.datetime.now(dt.timezone.utc)


def timestamp(value):
    return dt.datetime.fromisoformat(value).replace(tzinfo=dt.timezone.utc)


def seed(db, clips, start, mode):
    jukebox.seed(db, clips[0][3], start, clips[0][2])
    with closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("PRAGMA foreign_keys=ON")
        conn.execute("UPDATE Block SET Minutes=60 WHERE Id=10")
        conn.execute("UPDATE MediaVersion SET RFrameRate='25/1' WHERE Id=11")
        conn.execute(
            "UPDATE FFmpegProfile SET ThreadCount=2 WHERE Id=(SELECT FFmpegProfileId FROM Channel WHERE Id=1)"
        )
        conn.execute(
            "UPDATE Channel SET StreamingMode=?,StreamingEngine=? WHERE Id=1",
            (2 if mode == "direct" else 4, int(mode == "next")),
        )
        for index, (media, title, seconds, path) in enumerate(clips):
            if index:
                conn.execute(
                    "INSERT INTO MediaItem(Id,LibraryPathId,State) VALUES(?,10,0)", (media,)
                )
                conn.execute("INSERT INTO MusicVideo(Id,ArtistId) VALUES(?,10)", (media,))
                conn.execute(
                    "INSERT INTO MusicVideoMetadata(MusicVideoId,Title,DateAdded,DateUpdated,MetadataKind) "
                    "VALUES(?,?,'2026-01-01','2026-01-01',0)",
                    (media, title),
                )
                duration = str(dt.timedelta(seconds=seconds))
                conn.execute(
                    "INSERT INTO MediaVersion(Id,MusicVideoId,DateAdded,DateUpdated,Duration,Width,Height,RFrameRate,VideoScanKind) "
                    "SELECT ?,?,DateAdded,DateUpdated,?,Width,Height,RFrameRate,VideoScanKind FROM MediaVersion WHERE Id=11",
                    (media, media, duration),
                )
                conn.execute(
                    "INSERT INTO MediaFile(MediaVersionId,Path,PathHash) VALUES (?,?,?)",
                    (media, str(path), title),
                )
                conn.execute(
                    'INSERT INTO MediaStream("Index",Codec,MediaStreamKind,Language,Channels,"Default",Forced,MediaVersionId,PixelFormat) '
                    'SELECT "Index",Codec,MediaStreamKind,Language,Channels,"Default",Forced,?,PixelFormat FROM MediaStream WHERE MediaVersionId=11',
                    (media,),
                )
                conn.execute(
                    "INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES(10,?)", (media,)
                )
            conn.execute(
                "UPDATE MusicVideoMetadata SET Title=?,ReleaseDate=? WHERE MusicVideoId=?",
                (title, f"2026-01-{index+1:02d}", media),
            )
        # One configured source slot per draw, populated well beyond this seam.
        for slot in range(1, 30):
            conn.execute(
                'INSERT INTO BlockItem(Id,"Index",BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide) '
                "VALUES(?,?,10,'Collection',10,'Chronological',1)",
                (10 + slot, slot),
            )
        # Keep encoding the simultaneous fixture outputs lightweight.
        conn.execute(
            "UPDATE Resolution SET Width=320,Height=180 WHERE Id=(SELECT p.ResolutionId FROM "
            "FFmpegProfile p JOIN Channel c ON c.FFmpegProfileId=p.Id WHERE c.Id=1)"
        )


def bind_fixture(conn, clips, package=None):
    conn.execute("UPDATE Collection SET IsJukebox=1 WHERE Id=10")
    entries = [
        dict(code=f"{i:03d}", media_item_id=media, artist="", title=title)
        for i, (media, title, _, _) in enumerate(clips, 1)
    ]
    document = dict(generation="test", title="Fixture jukebox", prompt="Choose", entries=entries)
    manifest = dict(
        manifest_version=6,
        id="org.ersatzrs.fixture",
        version="1.0.0",
        license="Zlib",
        name={"en-US": "Fixture"},
        summary={"en-US": "Synthetic jukebox"},
        host_version="*",
        source_url="https://example.test/fixture",
        capabilities=[{"id": "addon.check.v1"}, {"id": "jukebox.viewer.v1"}],
        entrypoints={"linux-x64": {"path": "addon.sh", "kind": "posix_shell"}},
    )
    if package:
        manifest = tomllib.loads(package.read_text())
    conn.execute(
        "INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) "
        "VALUES(?,?,1,'digest','digest',?,'fixture','2026-01-01','2026-01-01')",
        (manifest["id"], manifest["version"], json.dumps(manifest)),
    )
    conn.execute(
        "INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document,VideoCooldownMinutes,ArtistCooldownMinutes) "
        "VALUES(10,?,'digest','test',?,0,0)",
        (manifest["id"], json.dumps(document)),
    )
    conn.execute("INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES(1,10)")
    conn.execute(
        "INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval) VALUES(1,10,1)"
    )

    return manifest["id"]


def colors(ffmpeg, url, seconds, root, name, *, read_to_eof=False):
    # Decode the middle of the picture, away from the real on-air ticker.
    command = [
        ffmpeg,
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "info",
        "-rw_timeout",
        "65000000",
        "-analyzeduration",
        "15000000",
        "-probesize",
        "24000000",
        "-threads",
        "1",
        "-i",
        url,
        "-map",
        "0:v:0",
        "-an",
        *([] if read_to_eof else ["-t", str(seconds)]),
        "-vf",
        "fps=1,crop=8:8:(iw-8)/2:(ih-8)/2,scale=1:1,format=rgb24",
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "pipe:1",
    ]
    with (root / f"{name}.log").open("ab") as log:
        result = subprocess.run(command, stdout=subprocess.PIPE, stderr=log, timeout=seconds + 85)
    if result.returncode:
        raise RuntimeError(
            f"{name} could not decode the fixture: {(root/f'{name}.log').read_text()[-2400:]}"
        )
    output = result.stdout
    order = []
    for i in range(0, len(output) - 2, 3):
        pixel = output[i : i + 3]
        if max(pixel) < 70 or max(pixel) - min(pixel) < 55:
            continue
        label = "Other" if min(pixel[:2]) > 120 else ("A", "B", "C")[pixel.index(max(pixel))]
        if not order or order[-1] != label:
            order.append(label)
    return order


def gold_pixels(strip):
    return {
        offset // 3
        for offset in range(0, len(strip), 3)
        if strip[offset] > 155 and strip[offset + 1] > 120 and strip[offset + 2] < 120
    }


def expected_code_pixels(ffmpeg, code, width, band, full_height=None, position=0.99):
    font_dir = Path(__file__).resolve().parents[2] / "assets/fonts"
    pixels = subprocess.check_output(
        [
            ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            f"color=black:s={width}x{full_height or band},format=rgba,"
            f"drawtext=fontfile=Roboto-Regular.ttf:text={code}:fontsize={full_height * 0.05 if full_height else band * 0.66}:"
            f"fontcolor=0xffcc00:x=(w-tw)/2:y=(h-th)*{position if full_height else 0.5},crop=iw:{band}:0:ih-{band}",
            "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ],
        cwd=font_dir,
        timeout=10,
    )
    return gold_pixels(pixels)


def upgrade_graphics(conn, addon_id, package):
    updated = tomllib.loads(package.read_text())
    old_version, = conn.execute("SELECT Version FROM AddonInstallation WHERE AddonId=?", (addon_id,)).fetchone()
    assert updated["id"] == addon_id and updated["version"] != old_version

    def upgrade():
        conn.execute("UPDATE AddonInstallation SET Version=?,ManifestJson=? WHERE AddonId=?",
                     (updated["version"], json.dumps(updated), addon_id))

    # Exercise an explicitly bound, edited graphic and the untouched defaults
    # independently from the same pre-upgrade state.
    conn.execute("SAVEPOINT edited")
    cards, = conn.execute("SELECT GraphicsElementId FROM JukeboxPackageGraphic WHERE Role='cards'").fetchone()
    alert, = conn.execute("SELECT GraphicsElementId FROM JukeboxPackageGraphic WHERE Role='request'").fetchone()
    edited = updated["jukebox_graphics"]["request"]["template"].replace("Thanks!", "Station ID")
    assert "Station ID" in edited
    conn.execute("UPDATE GraphicsElement SET Config=json_set(Config,'$.template',?) WHERE Id=?", (edited, alert))
    conn.execute("UPDATE JukeboxViewerBinding SET CatalogueGraphicId=?,RequestGraphicId=? WHERE ChannelId=1",
                 (cards, alert))
    upgrade()
    assert conn.execute(
        "SELECT b.CatalogueGraphicId,b.RequestGraphicId,g.Config->>'$.template' "
        "FROM JukeboxViewerBinding b JOIN GraphicsElement g ON g.Id=b.RequestGraphicId WHERE b.ChannelId=1"
    ).fetchone() == (cards, alert, edited)
    conn.execute("ROLLBACK TO edited")
    conn.execute("RELEASE edited")
    upgrade()
    assert conn.execute(
        "SELECT CatalogueGraphicId,RequestGraphicId FROM JukeboxViewerBinding WHERE ChannelId=1"
    ).fetchone() == (None, None)


def assert_default_graphics(package, rows):
    graphics = tomllib.loads(package.read_text())["jukebox_graphics"]
    assert rows(
        "SELECT g.Name,g.Config->>'$.template' FROM GraphicsElement g "
        "JOIN JukeboxTickerGraphic t ON t.GraphicsElementId=g.Id"
    ) == [("Jukebox ticker", graphics["ticker"]["template"])]
    assert rows(
        "SELECT g.Name,g.Config->>'$.template' FROM GraphicsElement g "
        "JOIN JukeboxPackageGraphic p ON p.GraphicsElementId=g.Id WHERE p.Role='request'"
    ) == [("Jukebox request alert", graphics["request"]["template"])]
    print("Both default elements match the package names and authored templates.", flush=True)


def check_messages(ffmpeg, viewer, origin, url, rows, root):
    """Compare decoded gold text at screen centre with independently typeset ASS labels."""
    element, source = rows(
        "SELECT g.Id,g.Config->>'$.template' FROM GraphicsElement g "
        "JOIN JukeboxTickerGraphic t ON t.GraphicsElementId=g.Id"
    )[0]
    template = source.replace("; JukeboxSpeed: 60", "; JukeboxSpeed: 240")
    assert template != source
    labels = ["LIVE NOW", "UP NEXT", "001  INTRO", "002  A", "003  C", "004  OTHER", "005  B"]
    references = {}
    (root / "fonts").mkdir()
    shutil.copy(Path(__file__).resolve().parents[2] / "assets/fonts/Roboto-Regular.ttf", root / "fonts")
    for label in labels:
        event = r"Dialogue: 0,0:00:00.00,0:00:01.00,Crawl,,0,0,0,,{\an4\pos(0,17)}" + label
        (root / "expected.ass").write_text(source.replace("{{ JukeboxCrawl }}", event), encoding="utf-8")
        rendered = subprocess.check_output([
            ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            "color=black:s=640x26,format=rgba,subtitles=expected.ass:fontsdir=fonts",
            "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ], cwd=root, timeout=10)
        mask = gold_pixels(rendered)
        references[label] = mask, max(i % 640 for i in mask) + 1

    def observe(text, interval, enabled=True):
        instruction = json.dumps(dict(messages=[text], every_items=interval, enabled=enabled))
        edited = template.replace("; JukeboxGap:", f"; JukeboxMessages: {instruction}\n; JukeboxGap:")
        fields = dict(id=element, intent="save", kind="Subtitle", name="Jukebox ticker", template=edited)
        with viewer.open(origin + "/admin-api/graphics-elements/author", urlencode(fields).encode(), timeout=12) as result:
            assert "saved=1" in result.geturl(), result.geturl()
        # A new viewer receives the current graphic on the same live channel.
        strip_size = 640 * 26 * 3
        strips = subprocess.check_output([
            ffmpeg, "-nostdin", "-v", "error", "-rw_timeout", "20000000", "-threads", "1",
            "-probesize", "24000000", "-analyzeduration", "15000000", "-i", url,
            "-an", "-vf", "fps=10,crop=640:26:0:334", "-frames:v", "130",
            "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ], timeout=45)
        assert len(strips) == 130 * strip_size
        observed = []
        for offset in range(0, len(strips), strip_size):
            gold = gold_pixels(strips[offset:offset + strip_size])
            counts = [0] * 640
            for i in gold:
                counts[i % 640] += 1
            totals = list(accumulate(counts, initial=0))

            # Compare intersection over union in the label's own rectangle.
            # Three samples across the centre at 120 px/s tolerate subpixel motion.
            def similarity(label):
                mask, width = references[label]
                best = 0
                for x in range(302, 339):
                    overlap = sum(i + x in gold for i in mask)
                    actual = totals[x + width] - totals[x]
                    best = max(best, overlap / (len(mask) + actual - overlap))
                return best
            score, match = max((similarity(label), label) for label in labels)
            if score >= 0.45 and (not observed or observed[-1] != match):
                observed.append(match)
        print("Decoded ticker:", observed, flush=True)
        assert not rows("SELECT 1 FROM JukeboxRequest")
        tracks = [labels.index(label) - 2 for label in observed if label in labels[2:]]
        assert len(tracks) >= 5 and all(b == (a + 1) % 5 for a, b in zip(tracks, tracks[1:]))
        messages = [i for i, label in enumerate(observed) if label in labels[:2]]
        if enabled:
            assert len(messages) >= 3 and all(observed[i] == text for i in messages)
            assert all(b - a == interval + 1 for a, b in zip(messages, messages[1:]))
        else:
            assert not messages

    observe("LIVE NOW", 3)
    observe("UP NEXT", 1)
    observe("UP NEXT", 1, enabled=False)


def configure_request_sequence(viewer, origin, rows):
    element, template = rows(
        "SELECT g.Id,g.Config->>'$.template' FROM GraphicsElement g "
        "JOIN JukeboxPackageGraphic p ON p.GraphicsElementId=g.Id WHERE p.Role='request'"
    )[0]
    directive = re.search(r"^; JukeboxRequest: (.+)$", template, re.MULTILINE)
    style = json.loads(directive[1])
    style.update(duration_ms=8000, stages=[
        {"duration_ms": 1000, "text": ""},
        {"duration_ms": 5000, "text": "{{ Code }}"},
        {"duration_ms": 1000, "text": "bedankt!"},
        {"duration_ms": 1000, "text": ""},
    ])
    template = template.replace(directive[0], "; JukeboxRequest: " + json.dumps(style))
    fields = dict(id=element, intent="save", kind="Subtitle", name="Jukebox request alert", template=template)
    with viewer.open(origin + "/admin-api/graphics-elements/author", urlencode(fields).encode(), timeout=12) as result:
        assert "saved=1" in result.geturl(), result.geturl()


def published_jukebox_block(viewer, origin, rows):
    with viewer.open(origin + "/iptv/xmltv.xml", timeout=12) as response:
        guide = ET.parse(response)
    window = rows("SELECT GuideStart,GuideFinish FROM PlayoutItem WHERE PlayoutId=10 "
                  "AND Start<=? AND Finish>? LIMIT 1", (now().isoformat(" ")[:19],) * 2)[0]
    occurrences = [entry for entry in guide.findall("programme")
                   if dt.datetime.strptime(entry.get("start"), "%Y%m%d%H%M%S %z")
                   <= now() < dt.datetime.strptime(entry.get("stop"), "%Y%m%d%H%M%S %z")]
    assert len(occurrences) == 1, [entry.findtext("title") for entry in occurrences]
    programme = occurrences[0]
    assert programme.findtext("title") == rows("SELECT Name FROM Block WHERE Id=10")[0][0]
    bounds = tuple(dt.datetime.strptime(programme.get(key), "%Y%m%d%H%M%S %z") for key in ("start", "stop"))
    assert bounds == tuple(timestamp(bound) for bound in window)
    return programme.findtext("title"), bounds


def check_on_air_code(ffmpeg, url, vote, root, duration=5, qr_url=None, sequence=False, defaults=False):
    """Decode one continuous viewer connection across ticker, code and ticker."""
    width, height, band, rate = 640, 360, 26, 10
    position = 0.97 if defaults else 0.99
    full_height = height if qr_url or defaults else None
    wanted = expected_code_pixels(ffmpeg, "005", width, band, full_height, position)
    control = expected_code_pixels(ffmpeg, "003", width, band, full_height, position)
    assert wanted and wanted != control
    thanks = expected_code_pixels(ffmpeg, "Thanks!" if defaults else "bedankt!", width, band, height, position) if sequence else set()
    with (root / "notice-decoder.log").open("wb") as log, subprocess.Popen(
        [
            ffmpeg, "-nostdin", "-v", "error", "-rw_timeout", "35000000",
            *(("-live_start_index", "-1") if ".m3u8" in url else ()),
            "-threads", "1", "-i", url, "-an", "-vf", f"fps={rate}",
            "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ],
        stdout=subprocess.PIPE,
        stderr=log,
    ) as decoder:
        watchdog = Timer(85, decoder.kill)
        watchdog.start()
        try:
            samples = []
            started = False
            matched = 0
            decoded_url = None
            for _ in range(50 * rate):
                frame = decoder.stdout.read(width * height * 3)
                assert len(frame) == width * height * 3, "the current clip stopped during the notice"
                if qr_url and decoded_url is None:
                    from PIL import Image
                    import zxingcpp
                    barcode = zxingcpp.read_barcode(Image.frombytes("RGB", (width, height), frame))
                    if barcode:
                        decoded_url = barcode.text
                middle = (width * (height // 2) + width // 2) * 3
                assert frame[middle] > 170 and frame[middle + 1] < 65, "red clip was interrupted"
                strip = frame[-width * band * 3 :]
                gold = gold_pixels(strip)
                if sequence and started:
                    def similarity(reference):
                        return len(gold & reference) / max(1, len(gold | reference))
                    if similarity(wanted) > 0.48:
                        samples.append("code")
                    elif similarity(thanks) > 0.48:
                        samples.append("thanks")
                    elif len(gold) < 8:
                        samples.append("blank")
                    else:
                        samples.append("crawl")
                    if "thanks" in samples and samples[-1] == "crawl":
                        break
                    continue
                if gold and any(abs(pixel % width - width // 2) > 24 for pixel in gold):
                    samples.append("crawl")
                    if not started:
                        vote()
                        started = True
                    elif matched >= 5:
                        break
                elif len(gold) >= 8:
                    if len(gold & wanted) > max(len(wanted) * 0.6, len(gold & control)):
                        matched += 1
                    samples.append("code")
                else:
                    samples.append("blank")
            assert started, samples
            if sequence:
                from itertools import groupby
                runs = [(name, len(list(frames)) / rate) for name, frames in groupby(samples)]
                phase = next((i for i, (name, _) in enumerate(runs) if name == "code"), -1)
                assert phase > 1, runs
                interval = runs[phase-1:phase+3]
                assert [v[0] for v in interval] == ["blank", "code", "thanks", "blank"], runs
                for (_, actual), expected in zip(interval, (1, 5, 1, 1)):
                    assert abs(actual - expected) <= 0.4, runs
                assert runs[phase-2][0] == runs[phase+3][0] == "crawl", runs
                assert decoded_url == qr_url
                print(f"Decoded request stages at {rate} fps: {interval}; crawl resumed.")
                return
            assert samples[-1] == "crawl" and matched >= 5, (matched, len(samples))
            visible = samples.count("code") / rate
            assert duration - 0.8 <= visible <= duration + 0.8, (visible, samples)
            assert decoded_url == qr_url, (decoded_url, qr_url)
            if decoded_url:
                assert 'name="code"' in build_opener().open(decoded_url, timeout=5).read().decode()
                print("Decoded the package QR from video and opened the channel request form.")
            print(f"Decoded crawl, centered 005 ({visible:.1f}s), then crawl over uninterrupted red video.")
        finally:
            watchdog.cancel()
            decoder.kill()


def check_catalogue_layouts(ffmpeg, viewer, origin, stream, rows):
    """Select each packaged presentation in the channel form and inspect real video pixels."""
    for role, low, high in (("cards", 230, 315), ("pages", 20, 200)):
        graphic, = rows("SELECT GraphicsElementId FROM JukeboxPackageGraphic WHERE Role=?", (role,))[0]
        saved = viewer.open(origin + "/admin-api/channels/1/jukebox/save", urlencode(dict(
            collection_id=10, automatic_approval="true", catalogue_graphic_id=graphic,
            request_graphic_id=0, show_request_qr="true")).encode(), timeout=12)
        assert "result=saved" in saved.geturl()
        frame = subprocess.check_output([
            ffmpeg, "-nostdin", "-v", "error", "-rw_timeout", "12000000",
            "-analyzeduration", "15000000", "-probesize", "24000000", "-i", stream,
            "-an", "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"
        ], timeout=25)
        occupied = {p // 640 for p in gold_pixels(frame) if p % 640 < 460}
        assert len(occupied) >= 8 and min(occupied) >= low and max(occupied) < high, (role, occupied)
        print(f"Decoded {role} after saving its shared graphics element on the channel.")


def exercise(args, root):
    root.mkdir(exist_ok=True)
    with closing(socket.socket()) as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    origin = f"http://127.0.0.1:{port}"
    public_origin = f"http://{args.wildcard_viewer_ip}:{port}" if args.wildcard_viewer_ip else origin
    db = root / "gate.db"
    env = dict(
        os.environ,
        TOKIO_WORKER_THREADS="2",
        ERSATZRS_APP_STATE_DIR=str(root / "state"),
        ERSATZRS_APP_DATA_DIR=str(root / "data"),
        LEPTOS_SITE_ADDR=f"{'0.0.0.0' if args.wildcard_viewer_ip else '127.0.0.1'}:{port}",
        LEPTOS_SITE_ROOT=str(args.site),
        TMPDIR=str(root),
        CARGO_MANIFEST_DIR=str(Path(__file__).resolve().parents[2] / "crates/ersatzrs-web"),
        DATABASE_URL=f"sqlite:{db}",
        ErsatzRS_DATABASE__URL=f"sqlite:{db}",
        ERSATZRS_DATABASE__URL=f"sqlite:{db}",
        ErsatzRS_FFMPEG__PATH=str(args.ffmpeg),
        ErsatzRS_FFPROBE__PATH=str(args.ffmpeg.with_name("ffprobe" + args.ffmpeg.suffix)),
        ERSATZRS_DISABLE_HDHR_DISCOVERY="1",
        TZ="UTC",
        RUST_LOG=os.environ.get("RUST_LOG", "warn,ersatzrs_web::transport::iptv::stream=info"),
    )
    env.pop("ERSATZRS_STREAMING_ADDR", None)
    if args.next_folder:
        env["ETV_NEXT_FOLDER"] = str(args.next_folder)
    (root / "state").mkdir(mode=0o700)
    (root / "clips").mkdir()
    start = now().replace(second=0, microsecond=0) - dt.timedelta(minutes=1)
    elapsed = int((now() - start).total_seconds())
    clips = []
    for media, title, seconds, color in [
        (11, "Intro", 12, "white"),
        (12, "A", elapsed + (145 if args.protected else 275), "red"),
        (13, "C", 235, "blue"),
        (14, "Other", 20, "yellow"),
        (15, "B", 24, "lime"),
    ]:
        path = root / "clips" / f"{media}.mp4"
        subprocess.run(
            [
                args.ffmpeg,
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                f"color={color}:s=320x180:r=25",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                str(seconds),
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
                "-ac",
                "2",
                str(path),
            ],
            check=True,
        )
        clips.append((media, title, seconds, path))

    def rows(sql, params=()):
        with closing(sqlite3.connect(db)) as conn:
            return conn.execute(sql, params).fetchall()

    active_sql = "SELECT MediaItemId,Start,Finish FROM PlayoutItem WHERE PlayoutId=10 AND Start<=? AND Finish>?"

    def active():
        at = now().strftime("%Y-%m-%d %H:%M:%S")
        return rows(active_sql, (at, at))

    def claim():
        return rows(
            "SELECT i.Id,i.Start,i.Finish FROM PlayoutItem i JOIN JukeboxRequest r ON i.JukeboxRequestId=r.Id "
            "WHERE i.PlayoutId=10 AND i.MediaItemId=15 AND r.PlayoutItemId=i.Id"
        )

    def host():
        return jukebox.host(args.server, env, root, port)

    # Bootstrap the schema, then let the ordinary scheduler materialize the hour.
    with host():
        pass
    seed(db, clips, start, args.mode)
    with closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("DELETE FROM ConfigElement WHERE Key='maintenance.loop.playout.last_run'")
        if args.on_air_code:
            conn.execute(
                "UPDATE Resolution SET Width=640,Height=360 WHERE Id=(SELECT p.ResolutionId FROM "
                "FFmpegProfile p JOIN Channel c ON c.FFmpegProfileId=p.Id WHERE c.Id=1)"
            )
    viewer = build_opener(HTTPCookieProcessor(CookieJar()))
    form_url = origin + "/jukebox/watch/1"
    direct = origin + "/iptv/hls-direct/1.ts"
    hls = origin + "/iptv/channel/1.m3u8?mode=segmenter"
    with host():
        jukebox.wait_for(
            lambda: active() and active()[0][0] == 12, 30, "materialized A in current Block"
        )
        with closing(sqlite3.connect(db)) as conn, conn:
            addon_id = bind_fixture(conn, clips, args.upgrade_from or args.graphics_package)
            if args.upgrade_from:
                upgrade_graphics(conn, addon_id, args.graphics_package)
            intro = conn.execute(
                "SELECT Start, Finish FROM PlayoutItem WHERE PlayoutId=10 AND MediaItemId=11 AND Finish<=? ORDER BY Finish DESC LIMIT 1",
                (active()[0][1],),
            ).fetchone()
            assert intro is not None, "fixture must retain the aired intro"
            conn.execute(
                "DELETE FROM PlayoutHistory WHERE PlayoutId=10 AND [When]=? AND Finish=?", intro
            )
            assert not conn.execute(
                "SELECT 1 FROM PlayoutHistory WHERE PlayoutId=10 AND [When]=?", (intro[0],)
            ).fetchone()
        if args.graphics_package:
            if args.on_air_defaults:
                assert_default_graphics(args.graphics_package, rows)
            elif args.on_air_sequence:
                configure_request_sequence(viewer, origin, rows)
            else:
                subprocess.run(
                    ["node", str(Path(__file__).with_name("jukebox_request_url.cjs")), origin, addon_id, public_origin],
                    check=True, timeout=60,
                )
            assert rows("SELECT Enabled FROM AddonInstallation WHERE AddonId=?", (addon_id,)) == [(1,)]
            assert not rows("SELECT Value FROM AddonSetting WHERE AddonId=? AND Key='PUBLIC_BASE_URL'", (addon_id,))
            desk = viewer.open(origin + "/channels/1/jukebox").read().decode()
            if args.on_air_defaults:
                assert "Jukebox ticker" in desk
            else:
                assert 'name="show_request_qr"' in desk
            for name in ("Jukebox cards", "Jukebox catalogue pages", "Jukebox request alert"):
                assert name in desk
            settings = dict(collection_id=10, automatic_approval="true", catalogue_graphic_id=0,
                            request_graphic_id=0)
            if not args.on_air_defaults:
                settings["show_request_qr"] = "true"
            saved = viewer.open(origin + "/admin-api/channels/1/jukebox/save", urlencode(settings).encode(), timeout=12)
            assert "result=saved" in saved.geturl(), saved.geturl()
            assert rows("SELECT CatalogueGraphicId,RequestGraphicId,ShowRequestQr FROM JukeboxViewerBinding "
                        "WHERE ChannelId=1") == [(None, None, int(not args.on_air_defaults))]
        before = active()[0]
        if args.protected:
            future = rows(
                "SELECT MediaItemId,Finish FROM PlayoutItem WHERE PlayoutId=10 AND Start=?",
                (before[2],),
            )
            assert future[0][0] == 13
            seam = future[0][1]
        else:
            seam = before[2]
        transport = direct if args.mode == "direct" else hls
        if args.on_air_messages:
            check_messages(args.ffmpeg, viewer, origin, transport, rows, root)
            return
        assert colors(args.ffmpeg, transport, 1, root, "before") == ["A"]
        if args.mode == "next":
            identity = (
                args.next_folder / "origin.json"
                if args.next_folder else
                Path(__file__).resolve().parents[2] / "scripts/release/next-patches/manifest.json"
            )
            version = json.loads(identity.read_text())["distribution_version"]
            assert (
                f'Next engine version version="{version}"'
                in (root / "server.log").read_text()
            )

        def vote(session):
            # The request page confirms the code before it offers the posting form.
            page = session.open(form_url + "?code=005", timeout=10).read().decode()
            nonce = re.search(r'name="nonce" value="([^"]+)"', page)[1]
            response = session.open(
                form_url,
                urlencode(dict(generation="test", nonce=nonce, code="005")).encode(),
                timeout=10,
            )
            assert "request=" in response.geturl() and ">B<" in response.read().decode()
            return response.geturl()

        if args.on_air_defaults:
            check_on_air_code(args.ffmpeg, transport, lambda: vote(viewer), root, sequence=True, defaults=True)
            assert rows("SELECT Code,DurationMs FROM JukeboxOnAirRequest") == [("005", 8000)]
            return
        if args.on_air_code:
            seconds = 8 if args.graphics_package else 5
            if args.on_air_sequence:
                listing = published_jukebox_block(viewer, origin, rows)
            check_on_air_code(args.ffmpeg, transport, lambda: vote(viewer), root, seconds,
                              public_origin + "/jukebox/watch/1" if args.graphics_package else None, args.on_air_sequence)
            if args.on_air_sequence:
                assert published_jukebox_block(viewer, origin, rows) == listing
                print("Published XMLTV retained one named programme with the full Block window after the request.")
            assert rows("SELECT Code,DurationMs FROM JukeboxOnAirRequest") == [("005", seconds * 1000)]
            if args.graphics_package and args.mode == "direct":
                check_catalogue_layouts(args.ffmpeg, viewer, origin, transport, rows)
            return

        if args.votes:
            settings = build_opener()
            codes = (
                settings.open(origin + "/collections/jukebox?collection_id=10")
                .read()
                .decode()
            )
            assert "clip=15#item-cooldown" in codes
            settings.open(
                origin + "/admin-api/collections/jukebox/item-cooldown",
                urlencode(
                    dict(
                        collection_id=10,
                        generation="test",
                        media_id=15,
                        expected_video_minutes="",
                        video_minutes="4",
                    )
                ).encode(),
            ).read()
            assert rows(
                "SELECT VideoCooldownMinutes FROM JukeboxItemCooldown WHERE CollectionId=10 AND MediaItemId=15"
            ) == [(4,)]
        assert (
            timestamp(seam) - now()
        ).total_seconds() > 175, "fixture lacks publication time"
        assert active()[0][0] == 12, "A must still be playing at submission"
        receipt = vote(viewer)
        linked = jukebox.wait_for(claim, 45, "next eligible reservation")
        assert len(linked) == 1 and linked[0][1] == seam, (linked, seam)
        if args.votes:
            second = build_opener(HTTPCookieProcessor(CookieJar()))
            second_receipt = vote(second)
            assert receipt != second_receipt
            assert (
                rows(
                    "SELECT State,PlayoutItemId FROM JukeboxRequest WHERE MediaItemId=15 ORDER BY Id"
                )
                == [("Queued", linked[0][0])] * 2
            )
        # The public receipt displays the host-local clock (UTC in the fixture).
        # Preserve the exact reservation check independently of its display precision.
        scheduled, = rows("SELECT ScheduledStart FROM JukeboxRequest WHERE MediaItemId=15 ORDER BY Id LIMIT 1")[0]
        assert timestamp(scheduled) == timestamp(seam), (scheduled, seam)
        assert f"On TV around {timestamp(seam):%H:%M}" in viewer.open(receipt).read().decode()
        print(f"{args.mode}: reserved {seam} inside the running hour", flush=True)
    with host():
        # A normal save of the same binding queues another preserving refresh.
        management = build_opener()
        saved = management.open(
            origin + "/admin-api/channels/1/jukebox/save",
            urlencode(dict(collection_id=10, automatic_approval="true")).encode(),
        )
        assert "result=saved" in saved.geturl(), saved.geturl()
        saved.read()
        jukebox.wait_for(
            lambda: not rows(
                "SELECT 1 FROM ScanPlayoutRefreshIntent WHERE PlayoutId=10"
            ),
            60,
            "post-restart refresh",
        )
        assert claim() == linked

        def watch(index):
            if args.mode != "direct":
                return colors(
                    args.ffmpeg,
                    hls,
                    int((timestamp(seam) - now()).total_seconds()) + 29,
                    root,
                    f"viewer{index}",
                )
            observed = []
            for title in ["A", "C", "B"] if args.protected else ["A", "B"]:
                current = active()[0]
                assert current[0] == {"A": 12, "C": 13, "B": 15}[title], (
                    title,
                    current,
                )
                duration = max(
                    1, int((timestamp(current[2]) - now()).total_seconds()) + 2
                )
                # A direct response is finite. Sample each ordinary clip while it is on air,
                # and read the complete requested clip so its delivery can be confirmed.
                observed.extend(
                    colors(
                        args.ffmpeg,
                        direct,
                        duration if title == "B" else 2,
                        root,
                        f"viewer{index}",
                        read_to_eof=title == "B",
                    )
                )
                if title != "B":
                    jukebox.wait_for(
                        lambda: now() >= timestamp(current[2]),
                        duration + 5,
                        "direct clip change",
                    )
            return observed

        with ThreadPoolExecutor(2) as clients:
            orders = list(clients.map(watch, range(2)))
        expected = ["A", "C", "B"] if args.protected else ["A", "B"]
        assert all(order[: len(expected)] == expected for order in orders), (
            expected,
            orders,
        )
        jukebox.wait_for(
            lambda: rows("SELECT State FROM JukeboxRequest WHERE MediaItemId=15")
            == [("Played",)] * (2 if args.votes else 1),
            25,
            "confirmed transmission",
        )
        assert rows(
            "SELECT State,count(*) FROM JukeboxEvent WHERE State IN ('Queued','Playing','Played') GROUP BY State ORDER BY State"
        ) == [
            (state, 2 if args.votes else 1) for state in ("Played", "Playing", "Queued")
        ]
        assert claim() == linked and "Played at " in viewer.open(receipt).read().decode()
        if args.votes:
            assert "Played at " in second.open(second_receipt).read().decode()
            if not args.protected:
                # The chronological draw after yellow would be green again. With no
                # outstanding request the ordinary rotation must skip it for white.
                following = rows(
                    "SELECT MediaItemId,JukeboxRequestId FROM PlayoutItem "
                    "WHERE PlayoutId=10 AND julianday(Start)>=julianday(?) ORDER BY Start LIMIT 2",
                    (linked[0][2],),
                )
                assert following == [(14, None), (11, None)], following
            third = build_opener(HTTPCookieProcessor(CookieJar()))
            vote(third)
            cutoff = timestamp(seam) + dt.timedelta(minutes=4)

            def cooldown_observed():
                state, scheduled = rows(
                    "SELECT State,ScheduledStart FROM JukeboxRequest ORDER BY Id DESC LIMIT 1"
                )[0]
                return state == "Queued" and scheduled

            next_start = jukebox.wait_for(
                cooldown_observed, 65, "next request beyond the item cooldown"
            )
            assert timestamp(next_start) >= cutoff, (seam, next_start)
            repeats = rows(
                "SELECT Start FROM PlayoutItem WHERE MediaItemId=15 AND PlayoutId=10 AND julianday(Start)>julianday(?) AND julianday(Start)<julianday(?)",
                (seam, cutoff.isoformat()),
            )
            assert not repeats, repeats
            with closing(sqlite3.connect(db)) as conn, conn:
                # Two unscheduled blocks allow editing shared rules while the channel keeps running.
                for block in (21, 22):
                    conn.execute(
                        "INSERT INTO Block(Id,BlockGroupId,Name,DateUpdated,Minutes,StopScheduling) SELECT ?,BlockGroupId,?,DateUpdated,Minutes,StopScheduling FROM Block WHERE Id=10",
                        (block, f"Spacing fixture {block}"),
                    )
                    conn.execute(
                        'INSERT INTO BlockItem("Index",BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide) VALUES(0,?,0,10,3,1)',
                        (block,),
                    )
                graphic_id = conn.execute(
                    "SELECT GraphicsElementId FROM JukeboxTickerGraphic WHERE AddonId='org.ersatzrs.fixture'"
                ).fetchone()[0]
            subprocess.run(
                [
                    "node",
                    str(Path(__file__).with_name("jukebox_rotation_admin.cjs")),
                    origin,
                    str(graphic_id),
                ],
                check=True,
                timeout=120,
            )
            assert rows(
                "SELECT count(*),count(DISTINCT b.SmartShufflePresetId),min(json_extract(p.Policy,'$.after_items')) FROM BlockItem b JOIN SmartShufflePreset p ON p.Id=b.SmartShufflePresetId WHERE b.BlockId IN (21,22)"
            ) == [(2, 1, 7)]
            print(
                f"{args.mode}: both votes fulfilled by one airing, next request {next_start} after cooldown from {seam}",
                flush=True,
            )
        print(
            f"{args.mode}: both viewers decoded {expected}, receipt and exactly one completion verified",
            flush=True,
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("server", "ffmpeg", "site"):
        parser.add_argument(
            "--" + argument, type=lambda v: Path(v).resolve(), required=True
        )
    parser.add_argument("--mode", choices=("direct", "hls", "next"), required=True)
    parser.add_argument("--next-folder", type=lambda v: Path(v).resolve())
    parser.add_argument(
        "--votes",
        action="store_true",
        help="verify distinct viewer votes and per-clip cooldown through the host",
    )
    parser.add_argument("--graphics-package", type=Path,
                        help="install the supplied video jukebox addon.toml in the fixture and decode its QR (Pillow and zxing-cpp)")
    parser.add_argument("--protected", action="store_true")
    parser.add_argument("--wildcard-viewer-ip", type=IPv4Address,
                        help="bind all interfaces and verify this LAN address; use inside an isolated network namespace")
    parser.add_argument(
        "--on-air-code", action="store_true",
        help="decode one ongoing synthetic clip around a real request and verify its on-air notice",
    )
    parser.add_argument("--on-air-sequence", action="store_true", help="decode a four-stage request on a synthetic clip")
    parser.add_argument("--on-air-defaults", action="store_true", help="decode the original package ticker and Thanks! alert")
    parser.add_argument("--on-air-messages", action="store_true", help="edit and decode recurring ticker messages")
    parser.add_argument("--upgrade-from", type=Path, help="seed this previous addon.toml before updating the defaults")
    args = parser.parse_args()
    if args.on_air_messages:
        if args.mode != "direct" or args.on_air_defaults or args.upgrade_from:
            parser.error("--on-air-messages requires --mode direct without --on-air-defaults or --upgrade-from")
        args.on_air_defaults = True
    if args.upgrade_from and not args.on_air_defaults:
        parser.error("--upgrade-from requires --on-air-defaults")
    if args.on_air_defaults:
        if not args.graphics_package or args.on_air_sequence:
            parser.error("--on-air-defaults requires --graphics-package without --on-air-sequence")
        args.on_air_code = True
    if args.on_air_sequence:
        if not args.graphics_package:
            parser.error("--on-air-sequence requires --graphics-package")
        args.on_air_code = True
    if args.mode == "next" and args.next_folder is None and not args.on_air_code:
        parser.error("--mode next requires --next-folder for the qualified worker")
    with tempfile.TemporaryDirectory(prefix="ersatzrs-clip-change-") as work:
        exercise(args, Path(work))
