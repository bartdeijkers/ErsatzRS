use leptos::prelude::*;
use leptos_router::hooks::use_location;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::layout::badges::{HealthBadge, PlayoutWarningBadge};
use crate::admin::ui::primitives::icon::{Icon, IconName};

use super::style;

#[component]
pub(super) fn NavDrawer() -> impl IntoView {
    view! {
        <aside id="admin-navigation-drawer" class=style::drawer data-nav-drawer data-stitch-surface>
            <nav class=style::drawer_nav aria-label=tr(TextKey::MainNavigation)>
                <NavLink href="/channels" match_prefix="/channels/" label=tr(TextKey::Channels) icon=IconName::Play/>
                <NavLink href="/epg" label=tr(TextKey::EpgPreview) icon=IconName::Calendar/>
                <NavLink href="/ffmpeg" match_prefix="/ffmpeg/" label=tr(TextKey::FfmpegProfiles) icon=IconName::Tune/>
                <NavLink href="/watermarks" match_prefix="/watermarks/" label=tr(TextKey::Watermarks) icon=IconName::Image/>
                <NavLink href="/graphics-elements" match_prefix="/graphics-elements/" label=tr(TextKey::GraphicsElements) icon=IconName::Copy/>
                <NavLink href="/teletext-elements" match_prefix="/teletext-elements/" label=tr(TextKey::TeletextElements) icon=IconName::Teletext/>
                <NavLink href="/element-groups" label=tr(TextKey::ElementGroups) icon=IconName::Layers/>

                <NavGroup storage_key="media-sources" label=tr(TextKey::MediaSources)>
                    <NavLink href="/media/sources/local" match_prefix="/media/sources/local/" label=tr(TextKey::Local) icon=IconName::Download/>
                    <NavLink href="/media/sources/emby" match_prefix="/media/sources/emby/" label="Emby" icon=IconName::Download/>
                    <NavLink href="/media/sources/jellyfin" match_prefix="/media/sources/jellyfin/" label="Jellyfin" icon=IconName::Download/>
                    <NavLink href="/media/sources/plex" match_prefix="/media/sources/plex/" label="Plex" icon=IconName::Download/>
                </NavGroup>

                <NavGroup storage_key="media" label=tr(TextKey::Media)>
                    <NavLink href="/media/libraries" label=tr(TextKey::Libraries) icon=IconName::Copy/>
                    <NavLink href="/media/trash" label=tr(TextKey::Trash) icon=IconName::Delete/>
                    <NavLink href="/media/tv/shows" label=tr(TextKey::TvShows) icon=IconName::Play/>
                    <NavLink href="/media/movies" label=tr(TextKey::Movies) icon=IconName::Play/>
                    <NavLink href="/media/music/artists" label=tr(TextKey::Music) icon=IconName::Play/>
                    <NavLink href="/media/other/videos" label=tr(TextKey::OtherVideos) icon=IconName::Play/>
                    <NavLink href="/media/music/songs" label=tr(TextKey::Songs) icon=IconName::Play/>
                    <NavLink href="/media/browser/images" label=tr(TextKey::Images) icon=IconName::Visibility/>
                    <NavLink href="/media/remote/streams" label=tr(TextKey::RemoteStreams) icon=IconName::Download/>
                </NavGroup>

                <NavGroup storage_key="lists" label=tr(TextKey::Lists)>
                    <NavLink href="/media/addon-lists" match_prefix="/media/addon-lists/" label=tr(TextKey::AddonMediaLists) icon=IconName::Download/>
                    <NavLink href="/media/collections" label=tr(TextKey::Collections) icon=IconName::Copy/>
                    <NavLink href="/collections/jukebox" label=tr(TextKey::JukeboxCollections) icon=IconName::MusicNote/>
                    <NavLink href="/media/smart-collections" label=tr(TextKey::SmartCollections) icon=IconName::Search/>
                    <NavLink href="/media/multi-collections" label=tr(TextKey::MultiCollections) icon=IconName::Copy/>
                    <NavLink href="/media/rerun-collections" label=tr(TextKey::RerunCollections) icon=IconName::Refresh/>
                    <NavLink href="/media/playlists" label=tr(TextKey::Playlists) icon=IconName::Play/>
                    <NavLink href="/media/filler/presets" label=tr(TextKey::FillerPresets) icon=IconName::Settings/>
                </NavGroup>

                <SchedulingNavGroup>
                    <NavLink href="/schedules" label=tr(TextKey::Schedules) icon=IconName::Settings/>
                    <NavLink href="/blocks" label=tr(TextKey::Blocks) icon=IconName::Copy/>
                    <NavLink href="/templates" label=tr(TextKey::Templates) icon=IconName::Copy/>
                    <NavLink href="/decos" label=tr(TextKey::Decorations) icon=IconName::Edit/>
                    <NavLink href="/deco-templates" label=tr(TextKey::DecoTemplates) icon=IconName::Copy/>
                    <NavLink href="/playouts" label=tr(TextKey::Playouts) icon=IconName::Play/>
                </SchedulingNavGroup>

                <div class=style::nav_footer>
                    <NavLink
                        href="/system/health"
                        label=tr(TextKey::Support)
                        icon=IconName::Check
                        match_prefix="/system/"
                    >
                        <HealthBadge/>
                    </NavLink>
                    <NavLink
                        href="/settings/ffmpeg"
                        label=tr(TextKey::Settings)
                        icon=IconName::Settings
                        match_prefix="/settings/"
                    />
                    <NextVersion/>
                </div>
            </nav>
        </aside>
    }
}

#[component]
fn NextVersion() -> impl IntoView {
    #[cfg(feature = "ssr")]
    let version = use_context::<crate::host::state::AppState>()
        .and_then(|state| state.next_version.get().cloned());
    #[cfg(not(feature = "ssr"))]
    let version: Option<String> = None;

    view! {
        <div class=style::next_version data-next-version>
            <span>{tr(TextKey::NextVersion)}</span>
            <span>{version.unwrap_or_else(|| tr(TextKey::NotAvailable).to_owned())}</span>
        </div>
    }
}

#[component]
fn SchedulingNavGroup(children: ChildrenFn) -> impl IntoView {
    view! {
        <details class=style::nav_group data-nav-group="scheduling">
            <summary class=style::nav_group_header>
                <span class=style::nav_group_header_left>
                    <span>{tr(TextKey::Scheduling)}</span>
                    <PlayoutWarningBadge/>
                </span>
                <Icon name=IconName::ChevronDown class=style::nav_group_chevron/>
            </summary>
            <div class=style::nav_group_children>
                {children()}
            </div>
        </details>
    }
}

#[component]
fn NavGroup(storage_key: &'static str, label: &'static str, children: ChildrenFn) -> impl IntoView {
    view! {
        <details class=style::nav_group data-nav-group=storage_key>
            <summary class=style::nav_group_header>
                <span>{label}</span>
                <Icon name=IconName::ChevronDown class=style::nav_group_chevron/>
            </summary>
            <div class=style::nav_group_children>
                {children()}
            </div>
        </details>
    }
}

#[component]
fn NavLink(
    href: &'static str,
    label: &'static str,
    icon: IconName,
    #[prop(optional)] match_prefix: Option<&'static str>,
    #[prop(optional)] children: Option<ChildrenFn>,
) -> impl IntoView {
    let location = use_location();
    let is_active = move || {
        let pathname = location.pathname.get();
        pathname == href || match_prefix.is_some_and(|prefix| pathname.starts_with(prefix))
    };

    let cls = move || {
        if is_active() {
            format!("{} {}", style::nav_link, style::nav_link_active)
        } else {
            style::nav_link.to_string()
        }
    };

    view! {
        <a href=href class=cls aria-current=move || is_active().then_some("page")>
            <Icon name=icon/>
            <span class=style::nav_link_text>{label}</span>
            {children.map(|children| view! {
                <span class=style::nav_link_trailing>{children()}</span>
            })}
        </a>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_prefix_does_not_match_system_routes() {
        let prefix = "/settings/";
        assert!("/settings/logging".starts_with(prefix));
        assert!(!"/system/logs".starts_with(prefix));
    }

    #[test]
    fn support_prefix_covers_every_page_the_support_group_used_to_list() {
        let prefix = "/system/";
        assert!("/system/health".starts_with(prefix));
        assert!("/system/logs".starts_with(prefix));
        assert!("/system/troubleshooting".starts_with(prefix));
        assert!("/system/troubleshooting/playback".starts_with(prefix));
        assert!(!"/settings/logging".starts_with(prefix));
    }
}
