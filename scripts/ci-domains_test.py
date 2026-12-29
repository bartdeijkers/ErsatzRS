#!/usr/bin/env python3
"""Regression tests for the pull request domain selection (scripts/ci-domains.py)."""

import importlib.util
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("ci_domains", ROOT / "scripts/ci-domains.py")
domains = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(domains)

MEMBERS = domains.workspace_members()
SPECS = domains.spec_names()


def select(*paths, importers=lambda path: None):
    return domains.select(list(paths), MEMBERS, SPECS, importers=importers)


class DomainSelection(unittest.TestCase):
    def test_mpegts_wrapper_selects_upgrade_and_playback(self):
        scope = select("assets/Scripts/MpegTs/run.bat")
        self.assertFalse(scope["everything"])
        self.assertTrue(scope["teletext_rust"])
        self.assertTrue(scope["next"])
        self.assertIn("ersatzrs-web", scope["rust_packages"])
        self.assertNotIn("teletext-editor-flow", scope["teletext_specs"])
        before = 'const OLD_DEFAULT_MPEGTS_RUN_SH: &[u8] = b"old";\nfn other() {}\n'
        after = before.replace('b"old"', 'b"new"')
        self.assertTrue(domains.only_mpegts_bootstrap_changes(before, after))
        self.assertFalse(domains.only_mpegts_bootstrap_changes(before, after + "fn unrelated() {}\n"))

    def test_reviewed_cross_domain_consumers_are_retained(self):
        for path, required in (
            ("crates/ersatzrs-web/src/admin/server_fns/media_browser/kinds/remote_streams.rs", "remote-streams"),
            ("crates/ersatzrs-web/src/admin/server_fns/ffmpeg_profiles.rs", "profile-deletion"),
            ("crates/ersatzrs-web/src/admin/server_fns/libraries.rs", "windows-release-regressions"),
            ("crates/ersatzrs-web/public/channel-preview.js", "troubleshooting-playback"),
            ("crates/ersatzrs-web/src/transport/iptv/stream.rs", "addon-prepared-playback"),
        ):
            with self.subTest(path=path):
                self.assertTrue((ROOT / path).is_file())
                self.assertIn(required, SPECS)
                selection = domains.select([path])
                self.assertFalse(selection["everything"])
                self.assertIn(required, selection["general_specs"])
                self.assertNotIn("teletext-editor-flow", selection["teletext_specs"])

    def test_reviewed_foundation_ownership_keeps_integration_and_rust_consumers(self):
        for path in ("crates/ersatzrs-core/src/repositories/watermark.rs",
                     "crates/ersatzrs-domain/src/teletext/mod.rs"):
            with self.subTest(path=path):
                selection = domains.select([path])
                self.assertFalse(selection["everything"])
                self.assertTrue(selection["rust_packages"])
                self.assertTrue(selection["next"])
                self.assertIn("channel-watch", selection["general_specs"])
                self.assertNotIn("local-library-deletion", selection["general_specs"])
                if "teletext" in path:
                    self.assertTrue(selection["teletext_rust"])
                    self.assertIn("teletext-editor-flow", selection["teletext_specs"])
                else:
                    self.assertIn("watermark-preview", selection["general_specs"])
                self.assertTrue(domains.select([path], added_paths=[path])["everything"])
        for path in ("crates/ersatzrs-domain/src/lib.rs", "crates/ersatzrs-core/src/locking.rs",
                     "crates/ersatzrs-core/src/teletext/deleted.rs", "crates/ersatzrs-time/src/lib.rs",
                     ".github/workflows/ci-fast.yml", ".github/workflows/full-verification.yml",
                     ".github/workflows/heavy-checks.yml", ".github/workflows/qualify-host-packages.yml"):
            self.assertTrue(domains.select([path])["everything"])
        mixed = domains.select(["crates/ersatzrs-core/src/repositories/watermark.rs", "Cargo.lock"])
        self.assertTrue(mixed["everything"])

    def test_audited_domain_behavior(self):
        cases = json.loads((ROOT / "scripts/ci-domain-cases.json").read_text())
        for case in cases:
            with self.subTest(case=case["name"]):
                result = domains.select(case["paths"])
                general = set(SPECS) - set(s for s in SPECS if domains.TELETEXT_PATH.search(s)) \
                    if result["general_specs"] == "all" else set(result["general_specs"])
                selected = general | set(result["teletext_specs"])
                self.assertEqual(bool(result["rust_packages"]), case["rust"], result)
                self.assertEqual(result["teletext_browser"], case["teletext"], result)
                self.assertEqual(result["next"], case["next"], result)
                self.assertTrue(set(case["include"]) <= selected, result)
                self.assertFalse(set(case["exclude"]) & selected, result)
                self.assertTrue(result["reasons"])

    def test_base_teletext_inventory_is_complete_without_promoting_enhanced(self):
        base = {s for s in SPECS if re.search(domains._suites.browser_filter("1.5"), s + ".spec.ts")}
        owned = set().union(*map(set, domains.TELETEXT_SPECS.values()))
        self.assertEqual(owned, base)
        self.assertFalse(owned & set(domains._suites.ENHANCED_SPECS))
        result = domains.select(["crates/ersatzrs-web/src/transport/iptv/teletext_output.rs"],
                                specs=SPECS + ["teletext-new-unowned"])
        self.assertTrue(result["everything"])
        self.assertIn("teletext-new-unowned", result["teletext_specs"])

    def test_union_never_drops_required_checks(self):
        paths = ["crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css",
                 "crates/ersatzrs-web/src/transport/iptv/teletext_output.rs"]
        merged = domains.select(paths)
        for path in paths:
            single = domains.select([path])
            for key in ("rust_packages", "teletext_specs", "general_specs"):
                self.assertTrue(set(single[key]) <= set(merged[key]), key)
            for key in ("next", "teletext_rust", "teletext_browser"):
                self.assertTrue(not single[key] or merged[key], key)
        self.assertEqual(merged, domains.select(list(reversed(paths)) + paths))

    def test_added_deleted_and_invalid_paths_fail_broad_or_closed(self):
        path = "crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css"
        for new in ("crates/ersatzrs-infra/src/repositories/library.rs",
                    "crates/ersatzrs-web/src/admin/server_fns/libraries.rs",
                    "crates/ersatzrs-web/src/admin/layout/nav.rs",
                    "crates/ersatzrs-web/public/channel-preview.js"):
            with self.subTest(new=new):
                self.assertTrue(domains.select([new], added_paths=[new])["everything"])
        self.assertTrue(domains.select(["crates/ersatzrs-web/src/removed.rs", path])["everything"])
        for paths in ([], [""], ["../outside.rs"], ["/outside.rs"], ["crates\\outside.rs"]):
            with self.subTest(paths=paths), self.assertRaises(ValueError):
                domains.select(paths)
        with self.assertRaises(ValueError):
            domains.select([path], added_paths=["unlisted.rs"])

    def test_source_health_is_not_missed_by_teletext_filename(self):
        result = domains.select(["crates/ersatzrs-infra/src/repositories/media_source.rs"])
        self.assertIn("teletext-decoder-health", result["teletext_specs"])
        self.assertNotIn("teletext-editor-flow", result["teletext_specs"])

    def test_docs_only_compares_the_entire_git_range_including_renames(self):
        for guide in (".github/copilot-instructions.md", ".agents/skills/parity-slice/SKILL.md",
                      "skills/parity-slice.md", "scripts/e2e/README.md"):
            self.assertTrue(domains.clippy_docs_only(["README.md", guide]))
        for source in ("docs/example.rs", "docs/example/Cargo.toml", "assets/served.md", "fixtures/response.md"):
            self.assertFalse(domains.clippy_docs_only(["README.md", source]))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, text=True).strip()

            git("init", "--quiet")
            git("config", "user.email", "ci@example.test")
            git("config", "user.name", "CI fixture")
            (root / "worker.rs").write_text("baseline")
            git("add", ".")
            git("commit", "-qm", "base")
            base = git("rev-parse", "HEAD")

            def docs_only():
                return subprocess.check_output([sys.executable, ROOT / "scripts/ci-domains.py",
                                                "docs-only", base], cwd=root, text=True).strip()

            self.assertEqual(docs_only(), "docs_only=false")
            (root / "README.md").write_text("docs")
            git("add", ".")
            git("commit", "-qm", "docs")
            self.assertEqual(docs_only(), "docs_only=true")
            git("mv", "worker.rs", "notes.md")
            git("commit", "-qm", "mixed change")
            self.assertEqual(docs_only(), "docs_only=false")
            base = git("rev-parse", "HEAD")
            (root / "CHANGELOG.md").write_text("embedded")
            git("add", ".")
            git("commit", "-qm", "embedded changelog")
            self.assertEqual(docs_only(), "docs_only=true")
            git("mv", "notes.md", "worker.rs")
            git("commit", "-qm", "restore source")
            self.assertEqual(docs_only(), "docs_only=false")

    def test_changelog_does_not_request_build_products(self):
        for paths in (["CHANGELOG.md"], ["CHANGELOG.md", "docs/progress/phase.toml", "plans/INDEX.md"]):
            result = select(*paths)
            self.assertTrue(result["docs_only"])
            self.assertFalse(any(domains.build_products(result).values()))
        source = "xtask/src/affected_checks.rs"
        mixed = select(source, "CHANGELOG.md")
        self.assertFalse(mixed["docs_only"])
        self.assertEqual(mixed["rust_packages"], select(source)["rust_packages"])
        self.assertTrue(domains.build_products(mixed)["rust"])
        self.assertFalse(domains.build_products(mixed)["web"])

    def test_empty_or_unescaped_browser_filter_fails_closed(self):
        for names in ([], [".*"], ["missing.spec.ts"]):
            with self.subTest(names=names), self.assertRaises(ValueError):
                domains.spec_filter(names)

    def test_new_file_metadata_reaches_command_line_selection(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = "crates/ersatzrs-infra/src/repositories/library.rs"
            changed, added = Path(tmp, "changed"), Path(tmp, "added")
            changed.write_text(path + "\n")
            added.write_text(path + "\n")
            command = [sys.executable, str(ROOT / "scripts/ci-domains.py"), "select", str(changed)]
            normal = json.loads(subprocess.run(command, check=True, text=True, capture_output=True).stdout)
            new = json.loads(subprocess.run(command + ["--added-files", str(added)],
                                            check=True, text=True, capture_output=True).stdout)
            self.assertFalse(normal["everything"])
            self.assertTrue(new["everything"])

    def test_presentation_wrapper_invalidates_on_added_native_behavior(self):
        path = "crates/ersatzrs-web/src/admin/pages/media/images.rs"
        source = (ROOT / path).read_text()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / path
            target.parent.mkdir(parents=True)
            target.write_text(source)
            self.assertEqual(domains.select([path], root=root)["rust_packages"], [])
            for addition in ("\n#[test] fn regression() {}", "\nuse sqlx::Row;",
                             "\n#[server] pub async fn mutate() {}", "\nmod native;"):
                target.write_text(source + addition)
                self.assertEqual(domains.select([path], root=root)["rust_packages"], ["ersatzrs-web"])

    def test_transitive_helper_imports_cycles_and_dynamic_consumers(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            e2e = root / "tests/e2e"
            (e2e / "helpers").mkdir(parents=True)
            (e2e / "helpers/data.ts").write_text("export const x = 1;")
            (e2e / "helpers/wrapper.ts").write_text("export {x} from './data';")
            (e2e / "selected.spec.ts").write_text("import {x} from './helpers/wrapper';")
            (e2e / "unrelated.spec.ts").write_text("import {test} from '@playwright/test';")
            path = "tests/e2e/helpers/data.ts"
            self.assertEqual(domains.importers(path, root), {"selected"})
            (e2e / "helpers/data.ts").write_text("import './wrapper'; export const x = 1;")
            self.assertEqual(domains.importers(path, root), {"selected"})
            (e2e / "dynamic.spec.ts").write_text("await import(variable);")
            self.assertEqual(domains.importers(path, root), {"selected", "dynamic"})
            (e2e / "broken.spec.ts").write_text("import './missing';")
            self.assertIsNone(domains.importers(path, root))

    def test_audited_domain_case_inventory(self):
        cases = json.loads((ROOT / "scripts/ci-domain-cases.json").read_text())
        self.assertEqual(len({case["name"] for case in cases}), len(cases))
        for case in cases:
            with self.subTest(case=case["name"]):
                for path in case["paths"]:
                    self.assertTrue((ROOT / path).is_file(), path)
                for spec in case["include"] + case["exclude"]:
                    self.assertIn(spec, SPECS)
                self.assertFalse(set(case["include"]) & set(case["exclude"]))

    def test_build_and_ci_inputs_select_everything(self):
        for path in ("Cargo.toml", "Cargo.lock", ".github/workflows/ci.yml", "scripts/ci-domains.py",
                     "playwright.config.ts", "crates/ersatzrs-core/src/lib.rs",
                     "crates/ersatzrs-domain/src/teletext/page.rs", "unmapped-root-file.txt",
                     "crates/ersatzrs-unknown/src/lib.rs"):
            with self.subTest(path=path):
                result = select(path)
                self.assertTrue(result["everything"], result)
                self.assertEqual(result["general_specs"], "all")
                self.assertEqual(result["rust_packages"], sorted(MEMBERS))
                self.assertTrue(result["next"])
                # Teletext checks run only when the change touches teletext.
                touched = bool(domains.TELETEXT_PATH.search(path))
                self.assertEqual(result["teletext_rust"], touched)
                self.assertEqual(result["teletext_browser"], touched)

    def test_docs_and_other_workflows_select_nothing(self):
        result = select("docs/adr/0001.md", "README.md", ".github/workflows/cleanup-actions.yml",
                        ".github/ISSUE_TEMPLATE/bug.yml")
        self.assertFalse(result["everything"])
        self.assertEqual(result["rust_packages"], [])
        self.assertEqual(result["general_specs"], [])
        self.assertFalse(result["next"] or result["teletext_rust"] or result["teletext_browser"])

    def test_admin_page_selects_its_area_specs_and_the_smoke_set(self):
        result = select("crates/ersatzrs-web/src/admin/pages/libraries/mod.rs")
        self.assertEqual(result["rust_packages"], ["ersatzrs-web"])
        self.assertIn("local-library-scan-lifecycle", result["general_specs"])
        self.assertNotIn("scheduling-route-family", result["general_specs"])
        for smoke in domains.SMOKE_SPECS:
            self.assertIn(smoke, result["general_specs"])
        self.assertFalse(result["next"] or result["teletext_browser"])

    def test_application_shell_selects_the_specs_naming_its_elements(self):
        for path in ("crates/ersatzrs-web/src/admin/layout/nav.rs",
                     "crates/ersatzrs-web/src/admin/app.rs",
                     "crates/ersatzrs-web/src/admin/hydration.js",
                     "crates/ersatzrs-web/src/admin/style/globals.module.css"):
            with self.subTest(path=path):
                result = select(path)
                self.assertFalse(result["everything"])
                self.assertEqual(result["domains"], ["admin-shell"])
                # The navigation drawer and its badges are named by these specs.
                for spec in ("support-pages", "next-version") + domains.SMOKE_SPECS:
                    self.assertIn(spec, result["general_specs"])
                self.assertNotIn("scheduling-route-family", result["general_specs"])
                self.assertFalse(result["teletext_browser"] or result["next"] or result["teletext_rust"])
        # The route table's own style has no traceable owner.
        result = select("crates/ersatzrs-web/src/admin/app.module.css")
        self.assertEqual(result["general_specs"], "all")
        self.assertFalse(result["teletext_browser"])
        # A new shell file still needs an ownership review.
        path = "crates/ersatzrs-web/src/admin/layout/nav.rs"
        self.assertTrue(domains.select([path], added_paths=[path])["everything"])

    def test_shell_without_named_elements_keeps_every_browser_spec(self):
        with tempfile.TemporaryDirectory() as folder:
            path = "crates/ersatzrs-web/src/admin/app.rs"
            target = Path(folder) / path
            target.parent.mkdir(parents=True)
            target.write_text("pub fn App() {}\n")
            result = domains.select([path], members={"ersatzrs-web"}, specs=SPECS, root=Path(folder))
            self.assertEqual(result["general_specs"], "all")
            self.assertFalse(result["teletext_browser"])

    def test_unreviewed_server_functions_select_their_calling_pages(self):
        logs = select("crates/ersatzrs-web/src/admin/server_fns/logs.rs")
        self.assertFalse(logs["everything"] or logs["next"] or logs["teletext_browser"])
        self.assertEqual(logs["rust_packages"], ["ersatzrs-web"])
        self.assertFalse(logs["teletext_rust"])
        self.assertIn("logs-workbench", logs["general_specs"])
        self.assertNotIn("scheduling-route-family", logs["general_specs"])
        # The shell reads settings, so its specs join the settings page specs;
        # server modules that call a settings helper keep their reviewed areas.
        settings = select("crates/ersatzrs-web/src/admin/server_fns/settings.rs")
        self.assertFalse(settings["everything"])
        self.assertTrue({"admin-shell", "settings", "scheduling"} <= set(settings["domains"]))
        for spec in ("settings-i18n", "hdhr-jwt", "next-version", "playouts-feedback"):
            self.assertIn(spec, settings["general_specs"])
        self.assertNotIn("watermark-preview", settings["general_specs"])
        # Reviewed areas, the module table and new modules are unchanged.
        channels = select("crates/ersatzrs-web/src/admin/server_fns/channels.rs")
        self.assertTrue(channels["next"])
        self.assertNotIn("server-functions", channels["domains"])
        self.assertTrue(select("crates/ersatzrs-web/src/admin/server_fns/mod.rs")["everything"])
        path = "crates/ersatzrs-web/src/admin/server_fns/logs.rs"
        self.assertTrue(domains.select([path], added_paths=[path])["everything"])

    def test_page_without_any_spec_selects_only_the_smoke_set(self):
        # Isolate the no-coverage branch: the real element list now has
        # upload coverage through the shared custom-page browser helper.
        with patch.object(domains._evidence.Evidence, "page_specs", return_value=set()):
            result = select("crates/ersatzrs-web/src/admin/pages/teletext_elements/list.rs")
        self.assertFalse(result["everything"] or result["teletext_browser"] or result["next"])
        self.assertEqual(result["general_specs"], sorted(domains.SMOKE_SPECS))

    def test_custom_page_uploads_select_their_real_element_list_coverage(self):
        result = select("crates/ersatzrs-web/src/admin/pages/teletext_elements/list.rs")
        self.assertFalse(result["everything"] or result["next"])
        self.assertTrue(result["teletext_browser"])
        self.assertEqual(
            result["general_specs"],
            sorted([*domains.SMOKE_SPECS, "admin-asset-lists", "admin-navigation"]),
        )
        self.assertEqual(result["teletext_specs"], ["teletext-guide-authoring-flow", "teletext-restart-flow"])

    def test_backend_items_used_only_by_admin_code_select_their_pages(self):
        path = "crates/ersatzrs-app/src/queries.rs"
        current = (ROOT / path).read_text()
        anchor = "pub async fn list_watermarks("
        changed = current.replace(anchor, "/// Lists one page of watermarks.\n" + anchor, 1)
        self.assertNotEqual(changed, current)
        result = domains.select([path], MEMBERS, SPECS, base_text=lambda name: changed)
        self.assertFalse(result["everything"] or result["next"], result["reasons"])
        self.assertIn("ersatzrs-app", result["rust_packages"])
        self.assertIn("watermark-preview", result["general_specs"])
        self.assertNotIn("scheduling-route-family", result["general_specs"])
        self.assertEqual(result["teletext_specs"], [])
        # A query the machine API also uses relies on the web Rust tests;
        # without a base revision the change stays broad.
        anchor = "pub async fn list_smart_collections("
        if anchor in current:
            shared = current.replace(anchor, "/// Smart collections.\n" + anchor, 1)
            api = domains.select([path], MEMBERS, SPECS, base_text=lambda name: shared)
            self.assertFalse(api["everything"] or api["next"], api["reasons"])
            self.assertIn("ersatzrs-web", api["rust_packages"])
        self.assertTrue(domains.select([path], MEMBERS, SPECS)["everything"])

    def test_page_file_selects_the_specs_that_name_its_routes(self):
        # Sibling pages of one area no longer run each other's specs.
        epg = select("crates/ersatzrs-web/src/admin/pages/channels/epg.module.css")
        self.assertIn("channel-watch", epg["general_specs"])
        self.assertNotIn("channels-edit-numbers", epg["general_specs"])
        self.assertEqual(epg["teletext_specs"], [])
        self.assertEqual(epg["rust_packages"], [])
        # The channel editor is not a teletext change: no teletext checks.
        editor = select("crates/ersatzrs-web/src/admin/pages/channels/editor.rs")
        self.assertEqual(editor["teletext_specs"], [])
        self.assertFalse(editor["teletext_rust"])
        # The channel teletext page keeps its teletext specs and Rust job.
        page = select("crates/ersatzrs-web/src/admin/pages/channels/teletext.rs")
        self.assertIn("channels-source-teletext-delivery", page["teletext_specs"])
        self.assertTrue(page["teletext_rust"])
        # Route evidence crosses the directory layout.
        workspace = select("crates/ersatzrs-web/src/admin/pages/media/addon_lists/workspace.rs")
        self.assertIn("addon-list-workspace", workspace["general_specs"])
        self.assertNotIn("collections", workspace["general_specs"])
        addons = select("crates/ersatzrs-web/src/admin/pages/addons.rs")
        self.assertIn("addons", addons["general_specs"])
        self.assertNotIn("addon-list-workspace", addons["general_specs"])
        for result in (epg, editor, workspace, addons):
            self.assertFalse(result["everything"])
            for smoke in domains.SMOKE_SPECS:
                self.assertIn(smoke, result["general_specs"])

    def test_page_helper_selects_the_pages_that_use_it(self):
        result = select("crates/ersatzrs-web/src/admin/pages/media/multi_select_browser.rs")
        self.assertIn("media-browser-actions", result["general_specs"])
        self.assertNotEqual(result["general_specs"], "all")
        self.assertNotIn("scheduling-route-family", result["general_specs"])

    def test_shared_primitive_selects_the_pages_that_use_it(self):
        narrow = select("crates/ersatzrs-web/src/admin/ui/primitives/row_actions.rs")
        self.assertNotEqual(narrow["general_specs"], "all")
        self.assertIn("admin-row-actions", narrow["general_specs"])
        self.assertNotIn("addon-list-workspace", narrow["general_specs"])
        self.assertEqual(narrow["teletext_specs"], [])
        self.assertFalse(narrow["teletext_rust"])
        styled = select("crates/ersatzrs-web/src/admin/ui/primitives/row_actions.module.css")
        for key in ("general_specs", "teletext_specs"):
            self.assertEqual(narrow[key], styled[key])
        self.assertEqual(styled["rust_packages"], [])
        # A shared primitive also used by the teletext pages is not a teletext
        # change: its general consumers run, the teletext checks do not.
        wide = select("crates/ersatzrs-web/src/admin/ui/primitives/button.rs")
        self.assertEqual(wide["teletext_specs"], [])
        self.assertFalse(wide["teletext_rust"])
        self.assertIn("ffmpeg-profiles", wide["general_specs"])

    def test_new_admin_interface_module_is_classified_by_location(self):
        page = "crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css"
        self.assertEqual(domains.select([page], added_paths=[page]), domains.select([page]))
        primitive = "crates/ersatzrs-web/src/admin/ui/primitives/row_actions.rs"
        self.assertEqual(domains.select([primitive], added_paths=[primitive]), domains.select([primitive]))

    def test_translations_select_the_pages_showing_the_changed_keys(self):
        i18n = "crates/ersatzrs-web/src/admin/i18n.rs"
        dutch = "crates/ersatzrs-web/src/admin/languages/nl.rs"
        # Without the earlier revision the reach is unknown.
        self.assertEqual(domains.select([dutch])["general_specs"], "all")
        current = {path: (ROOT / path).read_text() for path in (i18n, dutch)}
        key = "SaveWatermark"
        self.assertIn(f"TextKey::{key} =>", current[dutch])
        before = dict(current)
        before[dutch] = re.sub(rf"(TextKey::{key} =>\s*\{{?\s*\")", r"\1Oude ", current[dutch], count=1)
        self.assertNotEqual(before[dutch], current[dutch])
        result = domains.select([dutch], base_text=before.get)
        self.assertNotEqual(result["general_specs"], "all")
        self.assertIn("settings-i18n", result["general_specs"])
        self.assertIn("watermark-preview", result["general_specs"])
        self.assertNotIn("ffmpeg-profiles", result["general_specs"])
        self.assertFalse(result["teletext_rust"])
        # A change outside the key tables and helper functions stays broad.
        before[dutch] = current[dutch].replace("pub struct DutchStrings;", "pub struct DutchStrings {}")
        self.assertEqual(domains.select([dutch], base_text=before.get)["general_specs"], "all")
        # An unchanged file selects only the translation smoke.
        same = domains.select([i18n], base_text=current.get)
        self.assertNotEqual(same["general_specs"], "all")

    def test_reexport_and_route_changes_follow_the_changed_names(self):
        module = "crates/ersatzrs-web/src/admin/ui/primitives/mod.rs"
        current = (ROOT / module).read_text()
        self.assertEqual(domains.select([module])["general_specs"], "all")
        declared = current.replace("pub mod row_actions;\n", "", 1)
        self.assertNotEqual(declared, current)
        result = domains.select([module], base_text={module: declared}.get)
        self.assertNotEqual(result["general_specs"], "all")
        self.assertFalse(result["teletext_browser"])
        routes = "crates/ersatzrs-web/src/admin/routes.rs"
        current = (ROOT / routes).read_text()
        earlier = current.replace("view=WatermarksListPage", "view=WatermarkEditorPage", 1)
        self.assertNotEqual(earlier, current)
        result = domains.select([routes], base_text={routes: earlier}.get)
        self.assertNotEqual(result["general_specs"], "all")
        self.assertIn("watermark-preview", result["general_specs"])
        self.assertEqual(domains.select([routes])["general_specs"], "all")

    def test_missing_route_table_keeps_every_browser_spec(self):
        path = "crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css"
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / path
            target.parent.mkdir(parents=True)
            target.write_text("")
            result = domains.select([path], MEMBERS, SPECS, root=Path(tmp))
            self.assertEqual(result["general_specs"], "all")
            self.assertFalse(result["teletext_browser"])

    def test_every_required_spec_has_route_evidence_or_a_reviewed_area(self):
        evidence = domains._evidence.Evidence(ROOT)
        general = {s for s in SPECS if re.search(domains._suites.browser_filter("general"), s + ".spec.ts")}
        base = {s for s in SPECS if re.search(domains._suites.browser_filter("1.5"), s + ".spec.ts")}
        reviewed = set().union(*(domains.expand(patterns, SPECS) for patterns in domains.AREA_SPECS.values()))
        unowned = {s for s in general | base if not evidence.spec_pages()[s] and s not in reviewed}
        # Host-level specs that drive no admin page run with every full selection.
        self.assertEqual(unowned, {"isolated-host-startup"})
        for module in evidence.route_modules():
            self.assertTrue((ROOT / module).is_file(), module)

    def test_addon_page_requests_select_teletext_and_reverse_dependents(self):
        crate = "ersatzrs-addon-contract"
        for module in ("src/teletext_pages_request.rs", "src/teletext_pages_request_tests.rs",
                       "tests/teletext_pages_request.rs"):
            with self.subTest(module=module):
                result = select(f"crates/{crate}/{module}")
                self.assertEqual(result["rust_packages"], [crate])
                self.assertEqual(domains.nextest_filter(result["rust_packages"], MEMBERS),
                                 "rdeps(ersatzrs-addon-contract)")
                self.assertTrue(result["teletext_rust"])
                self.assertIn("teletext-guide-authoring-flow", result["teletext_specs"])
                self.assertFalse(result["next"])
                self.assertFalse(domains.build_products(result)["smoke_server"])

    def test_shared_addon_inputs_keep_next_even_with_a_page_request_change(self):
        src = "crates/ersatzrs-addon-contract/src/"
        for module in ("remote_stream_retained_play.rs", "lib.rs"):
            with self.subTest(module=module):
                self.assertTrue(select(src + module)["next"])
                mixed = select(src + "teletext_pages_request.rs", src + module)
                self.assertTrue(mixed["next"] and mixed["teletext_rust"])

    def test_teletext_and_next_paths_select_their_jobs(self):
        teletext = select("crates/ersatzrs-infra/src/addon_teletext_command.rs")
        self.assertTrue(teletext["teletext_rust"] and teletext["teletext_browser"])
        self.assertFalse(teletext["next"])
        nxt = select("crates/ersatzrs-infra/src/next_engine/coordinator.rs")
        self.assertTrue(nxt["next"])
        self.assertFalse(nxt["teletext_browser"] or nxt["teletext_rust"])
        self.assertFalse(select("tests/e2e/next-version.spec.ts")["next"])

    def test_teletext_checks_need_a_teletext_change(self):
        # Maintainer decision 2026-11-20: playback-only changes skip teletext.
        heartbeat = select("crates/ersatzrs-infra/src/next_engine/process.rs", "CHANGELOG.md")
        self.assertTrue(heartbeat["next"])
        self.assertFalse(heartbeat["teletext_rust"] or heartbeat["teletext_browser"])
        self.assertIn("no teletext change: Teletext Rust and teletext browser checks not selected",
                      heartbeat["reasons"])
        # Adding a teletext path to the same change selects them again.
        mixed = select("crates/ersatzrs-infra/src/next_engine/process.rs",
                       "crates/ersatzrs-web/src/transport/iptv/teletext_output.rs")
        self.assertTrue(mixed["teletext_rust"] and mixed["teletext_browser"])
        # Provider-source Health stays proven by its only spec.
        source = select("crates/ersatzrs-infra/src/repositories/media_source.rs")
        self.assertEqual(source["teletext_specs"], ["teletext-decoder-health"])
        self.assertFalse(source["teletext_rust"])

    def test_service_crate_files_map_by_keyword_or_select_everything_general(self):
        mapped = select("crates/ersatzrs-infra/src/repositories/media_source.rs")
        self.assertIn("plex-reauthentication", mapped["general_specs"])
        self.assertNotIn("graphics-elements", mapped["general_specs"])
        unmapped = select("crates/ersatzrs-infra/src/db.rs")
        self.assertEqual(unmapped["general_specs"], "all")

    def test_changed_spec_runs_itself_and_teletext_specs_run_their_suite(self):
        result = select("tests/e2e/watermark-preview.spec.ts")
        self.assertEqual(result["rust_packages"], [])
        self.assertIn("watermark-preview", result["general_specs"])
        teletext = select("tests/e2e/teletext-editor-flow.spec.ts")
        self.assertTrue(teletext["teletext_browser"])
        self.assertFalse(teletext["teletext_rust"])
        self.assertNotIn("teletext-editor-flow", teletext["general_specs"])

    def test_shared_playwright_module_selects_its_importers(self):
        result = select("tests/e2e/helpers/scanned-library.ts",
                        importers=lambda path: {"local-library-deletion"})
        self.assertIn("local-library-deletion", result["general_specs"])
        self.assertFalse(result["teletext_browser"])
        unknown = select("tests/e2e/hydration.ts", importers=lambda path: None)
        self.assertEqual(select("tests/e2e/fixtures/clip.mp4", importers=lambda path: set())["general_specs"], "all")
        self.assertEqual(unknown["general_specs"], "all")
        self.assertTrue(unknown["teletext_browser"])
        teletext = select("tests/e2e/helpers/teletext-native-editor.ts",
                          importers=lambda path: {"teletext-editor-flow"})
        self.assertTrue(teletext["teletext_browser"])

    def test_importers_reads_real_spec_imports(self):
        users = domains.importers("tests/e2e/helpers/teletext-channel-fixture.ts")
        self.assertTrue(users is None or all(u in SPECS for u in users))

    def test_every_area_mapping_names_existing_specs(self):
        for area, patterns in {**domains.AREA_SPECS, **domains.CRATE_SPECS}.items():
            for pattern in patterns:
                with self.subTest(area=area, pattern=pattern):
                    self.assertTrue(domains.expand((pattern,), SPECS), f"{pattern} matches no spec")
        for areas in (*domains.SERVER_AREAS.values(), *domains.REPOSITORY_AREAS.values()):
            for area in areas:
                self.assertIn(area, domains.AREA_SPECS)
        for crate in domains.CRATE_SPECS:
            self.assertIn(crate, MEMBERS)
        for smoke in domains.SMOKE_SPECS:
            self.assertIn(smoke, SPECS)

    def test_archive_holds_what_the_selected_jobs_run(self):
        self.assertEqual(domains.archive_packages(select("Cargo.toml")), [])
        self.assertEqual(domains.archive_packages(select("tests/e2e/watermark-preview.spec.ts")), [])
        scanner = select("crates/ersatzrs-scanner/src/lib.rs")
        self.assertEqual(domains.archive_packages(scanner), ["ersatzrs-infra", "ersatzrs-scanner", "ersatzrs-web"])
        nxt = select("crates/ersatzrs-infra/src/next_engine/coordinator.rs")
        self.assertEqual(domains.archive_packages(nxt), ["ersatzrs-infra", "ersatzrs-web"])

    def test_build_products_follow_actual_consumers(self):
        for path, expected in (
            ("tests/e2e/watermark-preview.spec.ts", (False, False, False)),
            ("crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css", (False, True, False)),
            ("xtask/src/affected_checks.rs", (True, False, False)),
            ("crates/ersatzrs-web/src/admin/pages/libraries/mod.rs", (True, True, False)),
            ("crates/ersatzrs-infra/src/next_engine/coordinator.rs", (True, False, True)),
            ("Cargo.toml", (True, False, True)),
            ("plans/INDEX.md", (False, False, False)),
        ):
            with self.subTest(path=path):
                actual = domains.build_products(select(path))
                self.assertEqual(actual, dict(zip(("rust", "web", "smoke_server"), expected)))

    def test_ci_runtime_commands_and_developer_pages_cannot_select_nothing(self):
        for path in ("xtask/src/main.rs", "xtask/src/smoke.rs", "xtask/src/smoke_next.rs"):
            self.assertTrue(select(path)["everything"])
        self.assertEqual(set(domains.AREA_SPECS["dev"]), set(domains.SMOKE_SPECS))

    def test_reverse_closure_follows_workspace_dependents(self):
        metadata = {
            "workspace_members": ["a", "b", "c", "d"],
            "packages": [
                {"id": "a", "name": "core", "dependencies": []},
                {"id": "b", "name": "infra", "dependencies": [{"name": "core"}]},
                {"id": "c", "name": "web", "dependencies": [{"name": "infra"}, {"name": "serde"}]},
                {"id": "d", "name": "scanner", "dependencies": [{"name": "core"}]},
            ],
        }
        self.assertEqual(domains.reverse_closure(["infra"], metadata), ["infra", "web"])
        self.assertEqual(domains.reverse_closure(["core"], metadata), ["core", "infra", "scanner", "web"])
        self.assertEqual(domains.reverse_closure(["web"], metadata), ["web"])

    def test_archive_target_kinds_preserve_full_coverage_and_binary_only_crates(self):
        metadata = {"workspace_members": ["a", "b"], "packages": [
            {"id": "a", "name": "tool", "targets": [{"kind": ["bin"]}, {"kind": ["test"]}]},
            {"id": "b", "name": "library", "targets": [{"kind": ["rlib", "cdylib"]}]},
        ]}
        self.assertEqual(domains.archive_target_flags([], metadata), ["--lib", "--bins", "--tests"])
        self.assertEqual(domains.archive_target_flags(["tool"], metadata), ["--bins", "--tests"])
        self.assertEqual(domains.archive_target_flags(["library"], metadata), ["--lib", "--tests"])
        with self.assertRaises(ValueError):
            domains.archive_target_flags(["absent"], metadata)

    def test_filters(self):
        self.assertEqual(domains.nextest_filter([], MEMBERS), "none()")
        self.assertEqual(domains.nextest_filter(sorted(MEMBERS), MEMBERS), "all()")
        self.assertEqual(domains.nextest_filter(["ersatzrs-scanner", "ersatzrs-web"], MEMBERS),
                         "rdeps(ersatzrs-scanner) | rdeps(ersatzrs-web)")
        pattern = re.compile(domains.spec_filter(["collections", "hydration-startup"]))
        self.assertTrue(pattern.search("tests/e2e/collections.spec.ts"))
        self.assertFalse(pattern.search("tests/e2e/collection-detail.spec.ts"))

    def test_hydration_dependency_upgrade_and_mixed_changes(self):
        lock = '[[package]]\nname = "tachys"\nversion = "1"\n[[package]]\nname = "sqlx"\nversion = "1"\n'
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for package, expected in (("tachys", True), ("sqlx", False)):
                (root / "Cargo.lock").write_text(lock.replace(f'name = "{package}"\nversion = "1"',
                                                            f'name = "{package}"\nversion = "2"'))
                self.assertEqual(domains.needs_pr_smoke(["Cargo.lock"], root, lambda _: lock), expected)
            self.assertTrue(domains.needs_pr_smoke(["Cargo.lock"], root, None))
        paths = ["docs/guide.md", "crates/ersatzrs-web/public/channel-preview.js"]
        self.assertTrue(select(*paths)["pr_smoke"])

    def test_pr_smoke_runs_the_standard_smoke_set(self):
        # The automatic PR browser check runs exactly the standard admin smoke
        # set, and changing any of its specs schedules that check.
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        line = re.search(r"if \[\[ \"\$BROWSER_SUITE\" == 'smoke' \]\]; then\n(?:\s*#[^\n]*\n)*\s*playwright_args\+=\(([^)]*)\)",
                         workflow)[1]
        self.assertEqual(line.split(), [f"tests/e2e/{spec}.spec.ts" for spec in domains.SMOKE_SPECS])
        self.assertNotIn("--grep", line)
        for spec in domains.SMOKE_SPECS:
            self.assertTrue((ROOT / f"tests/e2e/{spec}.spec.ts").is_file(), spec)
            self.assertTrue(domains.needs_pr_smoke([f"tests/e2e/{spec}.spec.ts"], ROOT, None), spec)

    def test_command_line_and_workflow_selection_step(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        code = re.search(r"python3 - \"\$RUNNER_TEMP/selection.json\" >> \"\$GITHUB_OUTPUT\" <<'PY'\n(.*?)^          PY$",
                         workflow, re.S | re.M)[1]
        code = "\n".join(line[10:] for line in code.splitlines())
        cases = {
            "crates/ersatzrs-web/src/admin/pages/watermarks/list.rs":
                dict(lane="pr", run_next="false", run_teletext="false", run_browser="true", build_web="true"),
            "crates/ersatzrs-web/src/lib.rs": dict(lane="pr", run_browser="true", build_web="true"),
            "tests/e2e/hydration-startup.spec.ts": dict(lane="pr", run_browser="true"),
            "tests/e2e/island-hydration.spec.ts": dict(lane="pr", run_browser="true"),
            "tests/e2e/admin-route-contract.spec.ts": dict(lane="pr", run_browser="true"),
            "tests/e2e/collections.spec.ts": dict(lane="light", run_browser="false", build_web="false", lint_hydration="true"),
            "docs/readme-only.md": dict(lane="light", run_browser="false"),
            "Cargo.toml": dict(lane="pr", run_next="true", run_teletext="false", run_browser="false", build_web="false", lint_hydration="true"),
            "crates/ersatzrs-domain/src/teletext/page.rs":
                dict(lane="pr", run_next="true", run_teletext="true", run_browser="false", build_web="false", lint_hydration="true"),
        }
        with tempfile.TemporaryDirectory() as tmp:
            for path, expected in cases.items():
                with self.subTest(path=path):
                    files = Path(tmp, "files.txt")
                    files.write_text(path + "\n")
                    selection = subprocess.run(
                        [sys.executable, str(ROOT / "scripts/ci-domains.py"), "select", str(files)],
                        check=True, text=True, capture_output=True).stdout
                    Path(tmp, "selection.json").write_text(selection)
                    out = subprocess.run([sys.executable, "-c", code, str(Path(tmp, "selection.json"))],
                                         check=True, text=True, capture_output=True).stdout
                    outputs = dict(line.split("=", 1) for line in out.splitlines())
                    for key, value in expected.items():
                        self.assertEqual(outputs[key], value, outputs)
                    self.assertEqual(outputs["run_browser"], outputs["build_web"])
                    self.assertEqual("build" in json.loads(outputs["deselected"]), outputs["lane"] == "light")
                    self.assertNotIn("pr_matrix", outputs)
                    self.assertEqual("hydration" in json.loads(outputs["deselected"]), outputs["run_browser"] == "false")
                    deselected = set(json.loads(outputs["deselected"]))
                    self.assertEqual("next_engine" in deselected, outputs["run_next"] == "false")


if __name__ == "__main__":
    unittest.main()
