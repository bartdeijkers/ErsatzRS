//! The manager shows one installation per ID, with each source's offer kept
//! separate so a filter cannot silently redirect an update to another source.

use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_addon_contract::{AddonSettingDefinition, AddonSettingKind};

use super::{
    can_update_from_offer, localized, AddonOverview, AvailableAddonRow, InstalledAddonRow,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Install,
    Update,
    Setup,
    Enable,
    Manage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) summary: String,
    pub(super) icon_url: Option<String>,
    pub(super) installed: Option<InstalledAddonRow>,
    pub(super) offers: Vec<AvailableAddonRow>,
    pub(super) unmet_dependency: Option<String>,
}

fn reviewable(offer: &AvailableAddonRow) -> bool {
    offer.host_compatible && offer.package_available && offer.review_token.is_some()
}

impl Entry {
    pub(super) fn offer(&self, source: Option<&str>) -> Option<&AvailableAddonRow> {
        let repository = match (source.filter(|id| !id.is_empty()), &self.installed) {
            (Some(id), _) => id,
            (None, Some(installed)) => installed.repository_id.as_deref()?,
            (None, None) => return self.offers.first(),
        };
        self.offers
            .iter()
            .find(|offer| offer.repository_id == repository)
    }

    pub(super) fn matches_source(&self, source: &str) -> bool {
        source.is_empty()
            || self
                .installed
                .as_ref()
                .is_some_and(|item| item.repository_id.as_deref().unwrap_or("local") == source)
            || self.offer(Some(source)).is_some()
    }

    pub(super) fn enabled(&self) -> bool {
        self.installed.as_ref().is_some_and(|item| item.enabled)
    }

    pub(super) fn is_update(&self, source: Option<&str>) -> bool {
        self.installed.as_ref().is_some_and(|item| {
            !item.requires_source_adoption
                && self
                    .offer(source)
                    .is_some_and(|offer| reviewable(offer) && can_update_from_offer(item, offer))
        })
    }

    pub(super) fn action(&self, source: Option<&str>) -> Step {
        let Some(installed) = &self.installed else {
            return if self.offer(source).is_some_and(reviewable) {
                Step::Install
            } else {
                Step::Manage
            };
        };
        if installed.requires_source_adoption
            || source.is_some_and(|id| {
                !id.is_empty() && id != installed.repository_id.as_deref().unwrap_or("local")
            })
        {
            return Step::Manage;
        }
        if self.is_update(source) {
            Step::Update
        } else if self.needs_setup() {
            Step::Setup
        } else if !installed.enabled && self.unmet_dependency.is_none() {
            Step::Enable
        } else {
            Step::Manage
        }
    }

    pub(super) fn needs_setup(&self) -> bool {
        self.missing_setting().is_some()
    }

    /// Check presence only. Executable validation and secret resolution belong
    /// to the server's readiness check, never to the browser.
    pub(super) fn missing_setting(&self) -> Option<&AddonSettingDefinition> {
        let installed = self.installed.as_ref()?;
        let manifest = &installed.manifest;
        manifest.settings.iter().find(|field| {
            if !field.required
                || manifest.is_jukebox_cooldown_setting(&field.key)
                || manifest.is_jukebox_graphics_setting(&field.key)
            {
                return false;
            }
            let saved = installed.settings.iter().find(|row| row.key == field.key);
            if field.kind == AddonSettingKind::SecretReference {
                return saved.is_none_or(|row| {
                    !matches!(row.reference_kind.as_deref(), Some("environment" | "file"))
                        || row.reference.as_deref().is_none_or(|s| s.trim().is_empty())
                });
            }
            saved
                .and_then(|row| row.value.as_deref())
                .or(field.default.as_deref())
                .is_none_or(str::is_empty)
        })
    }

    fn priority(&self) -> u8 {
        match self.action(None) {
            Step::Update => 0,
            Step::Setup => 1,
            _ if self.installed.is_none() => 4,
            _ if self.enabled() => 3,
            _ => 2,
        }
    }
}

pub(super) fn catalog(data: &AddonOverview) -> Vec<Entry> {
    let official = data
        .repositories
        .iter()
        .filter(|repo| repo.kind == "official")
        .map(|repo| repo.id.as_str())
        .collect::<BTreeSet<_>>();
    let enabled = data
        .installed
        .iter()
        .filter(|item| item.enabled)
        .map(|item| (item.addon_id.as_str(), &item.manifest.version))
        .collect::<BTreeMap<_, _>>();
    let mut groups = BTreeMap::<&str, (Option<&InstalledAddonRow>, Vec<AvailableAddonRow>)>::new();
    for item in &data.installed {
        groups.insert(&item.addon_id, (Some(item), Vec::new()));
    }
    for offer in &data.available {
        groups
            .entry(&offer.addon.id)
            .or_default()
            .1
            .push(offer.clone());
    }

    let mut entries = Vec::with_capacity(groups.len());
    for (id, (installed, mut offers)) in groups {
        // Only new installs use this default. An installed package keeps its
        // source, including when its old repository disappears.
        offers.sort_by(|a, b| {
            let priority = |item: &AvailableAddonRow| {
                (
                    !reviewable(item),
                    !official.contains(item.repository_id.as_str()),
                )
            };
            priority(a)
                .cmp(&priority(b))
                .then_with(|| b.addon.version.cmp(&a.addon.version))
                .then_with(|| a.repository_id.cmp(&b.repository_id))
        });
        let (name, summary, icon) = if let Some(item) = installed {
            (&item.manifest.name, &item.manifest.summary, &item.icon_url)
        } else if let Some(item) = offers.first() {
            (&item.addon.name, &item.addon.summary, &item.icon_url)
        } else {
            continue;
        };
        let unmet_dependency = installed.and_then(|item| {
            item.manifest
                .dependencies
                .iter()
                .find(|dep| {
                    !dep.optional
                        && enabled
                            .get(dep.id.as_str())
                            .is_none_or(|version| !dep.version.matches(version))
                })
                .map(|dep| dep.id.clone())
        });
        entries.push(Entry {
            id: id.to_owned(),
            name: localized(name),
            summary: localized(summary),
            icon_url: icon.clone(),
            installed: installed.cloned(),
            offers,
            unmet_dependency,
        });
    }
    entries.sort_by_cached_key(|entry| (entry.priority(), entry.name.to_lowercase()));
    entries
}

#[cfg(test)]
mod tests {
    use super::{catalog, AddonOverview, AvailableAddonRow, InstalledAddonRow, Step};
    use crate::admin::server_fns::addons::{AddonRepositoryRow, AddonSettingRow};
    use serde_json::json;

    fn package(id: &str, version: &str) -> serde_json::Value {
        json!({
            "id": id, "version": version, "name": {"en-US": id},
            "summary": {"en-US": "Example add-on"}, "license": "MIT",
            "source_url": "https://example.test/addon", "host_version": "*"
        })
    }

    fn offer(id: &str, source: &str, version: &str) -> AvailableAddonRow {
        let mut addon = package(id, version);
        addon["packages"] = json!({});
        AvailableAddonRow {
            repository_id: source.into(),
            review_token: Some("review".into()),
            addon: serde_json::from_value(addon).unwrap(),
            host_compatible: true,
            package_available: true,
            icon_url: None,
        }
    }

    fn installed(id: &str, enabled: bool) -> InstalledAddonRow {
        let mut manifest = package(id, "1.0.0");
        manifest["manifest_version"] = json!(1);
        manifest["entrypoints"] = json!({});
        serde_json::from_value(json!({
            "addon_id": id, "version": "1.0.0", "enabled": enabled, "content_sha256": "fixture",
            "repository_id": "original", "requires_source_adoption": false,
            "trust_tier": "local", "manifest": manifest, "settings": [],
            "tool_maintenance": [], "installed_at": "", "updated_at": ""
        }))
        .unwrap()
    }

    #[test]
    fn one_row_keeps_each_source_and_never_redirects_an_update() {
        let mut data = AddonOverview {
            available: vec![
                offer("example", "other", "3.0.0"),
                offer("example", "original", "2.0.0"),
            ],
            installed: vec![installed("example", true)],
            ..Default::default()
        };
        let rows = catalog(&data);
        assert_eq!(rows.len(), 1);
        let entry = &rows[0];
        assert_eq!(entry.offers.len(), 2);
        assert!(entry.matches_source("other"));
        assert_eq!(entry.action(None), Step::Update);
        assert_eq!(entry.offer(None).unwrap().repository_id, "original");
        assert_eq!(entry.offer(Some("other")).unwrap().repository_id, "other");
        assert_eq!(entry.action(Some("other")), Step::Manage);
        assert!(entry.offer(Some("removed")).is_none());

        data.installed[0].requires_source_adoption = true;
        assert_eq!(catalog(&data)[0].action(None), Step::Manage);
        data.installed[0].repository_id = None;
        let local = &catalog(&data)[0];
        assert!(local.matches_source("local"));
        assert!(local.offer(None).is_none());
        assert!(!local.is_update(Some("other")));
    }

    #[test]
    fn default_install_favors_reviewable_official_offers_and_respects_explicit_source() {
        let mut data = AddonOverview {
            available: vec![
                offer("example", "other", "3.0.0"),
                offer("example", "official", "1.0.0"),
            ],
            repositories: vec![AddonRepositoryRow {
                id: "official".into(),
                name: "Official".into(),
                kind: "official".into(),
                root_path: String::new(),
                last_scan: String::new(),
                last_error: None,
            }],
            ..Default::default()
        };
        let entry = &catalog(&data)[0];
        assert_eq!(entry.offer(None).unwrap().repository_id, "official");
        assert_eq!(entry.action(None), Step::Install);
        data.available[1].host_compatible = false;
        let entry = &catalog(&data)[0];
        assert_eq!(entry.offer(None).unwrap().repository_id, "other");
        assert_eq!(entry.action(Some("official")), Step::Manage);
        data.available[0].package_available = false;
        assert_eq!(catalog(&data)[0].action(None), Step::Manage);
        data.available[0].package_available = true;
        data.available[0].review_token = None;
        assert_eq!(catalog(&data)[0].action(None), Step::Manage);
    }

    #[test]
    fn setup_skips_defaults_and_requires_a_saved_secret_reference() {
        let mut item = installed("example", false);
        item.manifest.settings = serde_json::from_value(json!([
            {"key":"LABEL","kind":"string","label":{"en-US":"Label"},"required":true,"default":"Demo"},
            {"key":"ACCOUNT","kind":"secret_reference","label":{"en-US":"Account"},"required":true}
        ])).unwrap();
        let mut data = AddonOverview {
            installed: vec![item],
            ..Default::default()
        };
        let entry = &catalog(&data)[0];
        assert_eq!(entry.action(None), Step::Setup);
        assert_eq!(entry.missing_setting().unwrap().key, "ACCOUNT");
        data.installed[0].settings.push(AddonSettingRow {
            key: "ACCOUNT".into(),
            value: None,
            reference_kind: Some("environment".into()),
            reference: Some(" ".into()),
        });
        assert!(catalog(&data)[0].needs_setup());
        data.installed[0].settings[0].reference = Some("EXAMPLE_ACCOUNT".into());
        assert_eq!(catalog(&data)[0].action(None), Step::Enable);
        data.installed[0].settings.push(AddonSettingRow {
            key: "LABEL".into(),
            value: Some(String::new()),
            reference_kind: None,
            reference: None,
        });
        assert_eq!(catalog(&data)[0].missing_setting().unwrap().key, "LABEL");
    }

    #[test]
    fn required_dependency_must_be_enabled_and_match_the_version() {
        let mut item = installed("example", false);
        item.manifest.dependencies = serde_json::from_value(json!([
            {"id":"optional","version":"*","optional":true},
            {"id":"provider","version":"^1"}
        ]))
        .unwrap();
        let mut data = AddonOverview {
            installed: vec![item, installed("provider", false)],
            ..Default::default()
        };
        assert_eq!(
            catalog(&data)[0].unmet_dependency.as_deref(),
            Some("provider")
        );
        assert_eq!(catalog(&data)[0].action(None), Step::Manage);
        data.installed[1].enabled = true;
        assert_eq!(catalog(&data)[0].action(None), Step::Enable);
        data.installed[0].manifest.dependencies[1].version =
            semver::VersionReq::parse("^2").unwrap();
        assert_eq!(catalog(&data)[0].action(None), Step::Manage);
    }

    #[test]
    fn prioritizes_updates_then_configuration_then_disabled_installs() {
        let mut setup = installed("setup", false);
        setup.manifest.settings = serde_json::from_value(json!([
            {"key":"TOOL","kind":"executable","label":{"en-US":"Tool"},"required":true}
        ]))
        .unwrap();
        let entries = catalog(&AddonOverview {
            installed: vec![
                installed("active", true),
                installed("inactive", false),
                setup,
                installed("updated", true),
            ],
            available: vec![
                offer("available", "original", "1.0.0"),
                offer("updated", "original", "1.1.0"),
            ],
            ..Default::default()
        });
        let steps = entries
            .iter()
            .map(|item| item.action(None))
            .collect::<Vec<_>>();
        assert_eq!(
            steps,
            [
                Step::Update,
                Step::Setup,
                Step::Enable,
                Step::Manage,
                Step::Install
            ]
        );
    }
}
