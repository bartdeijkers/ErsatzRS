//! Native channel teletext controls share the application's transactional CAS.

use std::collections::{BTreeMap, BTreeSet};

use axum::{
    extract::{Form, Multipart, Path, State},
    response::{IntoResponse, Redirect, Response},
};
use ersatzrs_app::ApplicationServices;
use ersatzrs_core::repositories::{
    ChannelTeletextBindingSave, TeletextProfileMutation, TeletextProfileRejection,
    TeletextProfileSave,
};
use ersatzrs_domain::{
    TeletextInstallationSnapshot, TeletextProfileSetting, TeletextProfileValue,
    TeletextSecretReferenceKind, MAX_TELETEXT_PROFILE_KEY_BYTES, MAX_TELETEXT_PROFILE_SETTINGS,
    MAX_TELETEXT_PROFILE_VALUE_BYTES,
};

use crate::{admin::server_fns::teletext::TeletextInstallationData, host::state::AppState};

/// Includes URL-encoding overhead for the existing bounded complete override bag.
pub const MAX_TELETEXT_FORM_BYTES: usize = 512 * 1024;
pub(crate) mod atlas;
mod guide;
pub use guide::setup_guide;

type Fields = BTreeMap<String, String>;
type Pairs = Vec<(String, String)>;
type ControlResult<T> = Result<T, &'static str>;

pub async fn save_profile(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    let result = guide_selection_fields(pairs).and_then(|(pairs, guide)| {
        profile_command(pairs)
            .and_then(|command| (command.0 == channel).then_some(command).ok_or("invalid"))
            .map(|command| (command, guide))
    });
    let result = match result {
        Ok(((channel, save), guide)) => {
            match save_profile_with_application(&state.application, channel, save).await {
                Ok(()) => match guide {
                    Some(ids) => save_guide_selection(&state.application, channel, ids).await,
                    None => Ok(()),
                },
                Err(code) => Err(code),
            }
        }
        Err(code) => Err(code),
    };
    respond(channel, "profile", result)
}

/// Turn an add-on on for one channel with the add-on's own defaults.
///
/// Creates a channel-named settings profile that inherits every value, or
/// reuses an existing undeleted profile with exactly that name, then selects
/// it for the channel. Both writes use the existing CAS-checked commands.
pub async fn enable_source(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    let result = match enable_command(pairs) {
        Ok(command) if command.channel_id == channel => {
            enable_with_application(&state.application, command).await
        }
        Ok(_) => Err("invalid"),
        Err(code) => Err(code),
    };
    respond(channel, "binding", result)
}

struct EnableCommand {
    channel_id: i64,
    addon_id: String,
    name: String,
    expected_installation: TeletextInstallationSnapshot,
    expected_binding_revision: Option<i64>,
}

fn enable_command(pairs: Pairs) -> ControlResult<EnableCommand> {
    let mut fields = fields(pairs)?;
    let (channel_id, addon_id) = owner(&mut fields)?;
    let name = take(&mut fields, "name")?;
    let expected_binding_revision =
        optional_positive(&take(&mut fields, "expected_binding_revision")?)?;
    let expected_installation = installation(&mut fields)?;
    if !fields.is_empty() {
        return Err("invalid");
    }
    ersatzrs_domain::validate_teletext_profile_values(&name, &[]).map_err(|_| "invalid")?;
    Ok(EnableCommand {
        channel_id,
        addon_id,
        name,
        expected_installation,
        expected_binding_revision,
    })
}

async fn enable_with_application(
    application: &ApplicationServices,
    command: EnableCommand,
) -> ControlResult<()> {
    if application
        .get_channel_editor(ersatzrs_app::queries::GetChannelEditor {
            channel_id: command.channel_id,
        })
        .await
        .map_err(|_| "storage")?
        .is_none()
    {
        return Err("invalid");
    }
    let existing = application
        .list_teletext_profiles(&command.addon_id)
        .await
        .map_err(|_| "storage")?
        .into_iter()
        .find(|read| !read.profile.deleted && read.profile.name == command.name)
        .map(|read| (read.profile.id, read.profile.revision));
    let (profile_id, profile_revision) = if let Some(found) = existing {
        found
    } else {
        let save = TeletextProfileSave {
            addon_id: command.addon_id.clone(),
            name: command.name.clone(),
            settings: Vec::new(),
            expected_installation: command.expected_installation.clone(),
            existing: None,
        };
        match application
            .save_teletext_profile(&save)
            .await
            .map_err(|_| "storage")?
        {
            TeletextProfileMutation::Saved(saved) => (saved.profile.id, saved.profile.revision),
            TeletextProfileMutation::Rejected(reason) => return Err(rejection(reason)),
        }
    };
    let channel_id = command.channel_id;
    mutation(
        application
            .save_channel_teletext_binding(&ChannelTeletextBindingSave {
                channel_id,
                addon_id: command.addon_id,
                profile_id,
                enabled: true,
                expected_installation: command.expected_installation,
                expected_profile_revision: profile_revision,
                expected_binding_revision: command.expected_binding_revision,
            })
            .await,
    )?;
    // A first enable starts the guide with this channel itself; an existing
    // saved choice (including an explicit empty one) is kept.
    if crate::host::teletext_authoring::guide_preparation_configured(application).await {
        let saved = application
            .get_optional_setting(
                crate::admin::server_fns::teletext::TELETEXT_GUIDE_SELECTION_SETTING,
            )
            .await
            .map_err(|_| "storage")?;
        let known = saved
            .as_deref()
            .map(crate::admin::server_fns::teletext::parse_guide_selection)
            .is_some_and(|map| map.contains_key(&channel_id));
        if !known {
            save_guide_selection(application, channel_id, vec![channel_id]).await?;
        }
    }
    Ok(())
}

/// Split the optional guide-source checkboxes from a settings form.
///
/// `guide_selection_present=1` marks that the form carried the checkbox list,
/// so an empty list is an explicit choice rather than an absent field.
fn guide_selection_fields(pairs: Pairs) -> ControlResult<(Pairs, Option<Vec<i64>>)> {
    let mut present = false;
    let mut other = Vec::with_capacity(pairs.len());
    let mut channels = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, value) in pairs {
        match key.as_str() {
            "guide_selection_present" if value == "1" && !present => present = true,
            "guide_selection_present" => return Err("invalid"),
            "guide_selection_id" => {
                if channels.len() >= ersatzrs_addon_contract::MAX_TELETEXT_PAGES_CHANNELS {
                    return Err("limit");
                }
                let id = positive(&value)?;
                if !seen.insert(id) {
                    return Err("invalid");
                }
                channels.push(id);
            }
            _ => other.push((key, value)),
        }
    }
    if !present && !channels.is_empty() {
        return Err("invalid");
    }
    Ok((other, present.then_some(channels)))
}

async fn save_guide_selection(
    application: &ApplicationServices,
    channel: i64,
    ids: Vec<i64>,
) -> ControlResult<()> {
    use crate::admin::server_fns::teletext::{
        parse_guide_selection, TELETEXT_GUIDE_SELECTION_SETTING,
    };
    let known: BTreeSet<i64> = application
        .list_channel_numbers()
        .await
        .map_err(|_| "storage")?
        .into_iter()
        .map(|row| row.id)
        .collect();
    if ids.iter().any(|id| !known.contains(id)) {
        return Err("invalid");
    }
    let raw = application
        .get_optional_setting(TELETEXT_GUIDE_SELECTION_SETTING)
        .await
        .map_err(|_| "storage")?;
    let mut map = raw.as_deref().map_or_default(parse_guide_selection);
    // Drop entries for channels that no longer exist so the map stays bounded.
    map.retain(|channel, _| known.contains(channel));
    map.insert(channel, ids);
    let value = serde_json::to_string(
        &map.into_iter()
            .map(|(channel, ids)| (channel.to_string(), ids))
            .collect::<BTreeMap<_, _>>(),
    )
    .map_err(|_| "storage")?;
    application
        .set_admin_setting(ersatzrs_app::commands::SetAdminSetting {
            key: TELETEXT_GUIDE_SELECTION_SETTING,
            value,
        })
        .await
        .map_err(|_| "storage")
}

pub async fn save_binding(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    let result = match binding_command(pairs) {
        Ok(save) => mutation(state.application.save_channel_teletext_binding(&save).await),
        Err(code) => Err(code),
    };
    respond(channel, "binding", result)
}

pub async fn off(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    let result = match off_command(pairs) {
        Ok((channel, addon, revision)) => mutation(
            state
                .application
                .disable_channel_teletext_binding(channel, &addon, revision)
                .await,
        ),
        Err(code) => Err(code),
    };
    respond(channel, "off", result)
}

/// Queue an exact reviewed origin. This form cannot publish or change bindings.
pub async fn recheck_guide(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    use crate::host::teletext_runtime_policy::{
        parse_native_teletext_runtime_policy, NATIVE_TELETEXT_RUNTIME_POLICY_SETTING,
    };
    let channel = redirect_channel(&pairs);
    let work = async {
        let mut fields = fields(pairs)?;
        let channel = positive(&take(&mut fields, "channel_id")?)?;
        let seed = positive(&take(&mut fields, "seed_id")?)?;
        let revision = positive(&take(&mut fields, "revision")?)?;
        if !fields.is_empty() {
            return Err("invalid");
        }
        let raw = state
            .application
            .get_optional_setting(NATIVE_TELETEXT_RUNTIME_POLICY_SETTING)
            .await
            .map_err(|_| "unavailable")?
            .ok_or("unavailable")?;
        let policy = parse_native_teletext_runtime_policy(&raw).map_err(|_| "invalid-output")?;
        if !policy.guide_refresh {
            return Err("invalid-output");
        }
        state
            .application
            .recheck_guide_refresh(
                channel,
                seed,
                revision,
                ersatzrs_time::Utc::now(),
                policy.design.max_serialized_bytes,
            )
            .await
            .map_err(|_| "storage")?
            .then_some(())
            .ok_or("conflict")
    };
    let result = match tokio::time::timeout(std::time::Duration::from_secs(5), work).await {
        Ok(outcome) => outcome,
        Err(_) => Err("unavailable"),
    };
    respond(channel, "recheck", result)
}

/// Apply a reviewed capacity profile to the two global teletext policies.
///
/// The form must confirm that the change applies to every teletext channel.
/// A valid hand-tuned policy is replaced only with the separate `replace`
/// confirmation; validation precedes every write.
pub async fn apply_capacity(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    let result = match capacity_command(pairs) {
        Ok((_, profile, replace)) => {
            crate::host::teletext_capacity::apply_profile(&state.application, &profile, replace)
                .await
        }
        Err(code) => Err(code),
    };
    respond(channel, "capacity", result)
}

/// Import both capacity documents through the same validators as named profiles.
pub async fn import_capacity(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    mut multipart: Multipart,
) -> Response {
    let result = async {
        if channel <= 0 {
            return Err("invalid");
        }
        let mut fields = Fields::new();
        while let Some(field) = multipart.next_field().await.map_err(|_| "invalid")? {
            let name = field.name().ok_or("invalid")?.to_owned();
            let error = match name.as_str() {
                "authoring" => "invalid-authoring",
                "output" => "invalid-output",
                "confirm_scope" | "replace" => "invalid",
                _ => return Err("invalid"),
            };
            let bytes = field.bytes().await.map_err(|_| error)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| error)?;
            if fields
                .insert(name, text.trim_start_matches('\u{feff}').to_owned())
                .is_some()
            {
                return Err("invalid");
            }
        }
        let authoring = fields.remove("authoring").ok_or("invalid-authoring")?;
        let output = fields.remove("output").ok_or("invalid-output")?;
        let replace = capacity_confirmation(fields)?;
        crate::host::teletext_capacity::apply_pair(&state.application, &authoring, &output, replace)
            .await
    }
    .await;
    respond(channel, "capacity", result)
}

fn capacity_command(pairs: Pairs) -> ControlResult<(i64, String, bool)> {
    let mut fields = fields(pairs)?;
    let channel = positive(&take(&mut fields, "channel_id")?)?;
    let profile = take(&mut fields, "profile")?;
    Ok((channel, profile, capacity_confirmation(fields)?))
}

fn capacity_confirmation(mut fields: Fields) -> ControlResult<bool> {
    if fields.remove("confirm_scope").as_deref() != Some("1") {
        return Err("scope-unconfirmed");
    }
    let replace = match fields.remove("replace").as_deref() {
        None => false,
        Some("1") => true,
        Some(_) => return Err("invalid"),
    };
    if !fields.is_empty() {
        return Err("invalid");
    }
    Ok(replace)
}

/// Validate selected static producers and save a new original draft. Publication
/// is never part of this action, including when a subsequent preview fails.
pub async fn prepare_design(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    let channel = redirect_channel(&pairs);
    // Establish the original budget before parsing or reading host policy.
    let deadline = std::time::Instant::now()
        .checked_add(ersatzrs_app::teletext_channel_documents::PREPARATION_TIMEOUT);
    let parsed = prepare_command(pairs);
    let (request, owner) = match parsed {
        Ok(value) => value,
        Err(code) => return respond(channel, "draft", Err(code)),
    };
    let Some(deadline) = deadline else {
        return respond(channel, "draft", Err("expired"));
    };
    prepare_response(&state, request, owner, deadline, false).await
}

async fn prepare_response(
    state: &AppState,
    request: crate::host::teletext_authoring::TeletextAuthoringPrepare,
    owner: Option<ersatzrs_domain::TeletextPageAddress>,
    deadline: std::time::Instant,
    guided: bool,
) -> Response {
    use crate::host::teletext_authoring::prepare_teletext_design;
    let channel = request.channel_id;
    match prepare_teletext_design(state, request, deadline).await {
        Ok(saved) => {
            let identity = saved.identity;
            let mut query = format!(
                "saved=draft&design_id={}&revision={}{}",
                identity.design_id,
                identity.revision,
                preview_destination(owner),
            );
            if guided {
                query.push_str("&guide_setup=1");
            }
            if let Err(error) = &saved.preview {
                query.push_str(&authoring_error_query(error));
            }
            Redirect::to(&format!("/channels/{channel}/teletext?{query}")).into_response()
        }
        Err(error) => {
            let query = authoring_error_query(&error);
            Redirect::to(&format!(
                "/channels/{channel}/teletext?{}",
                query.trim_start_matches('&')
            ))
            .into_response()
        }
    }
}

/// Requesting intent and selecting output are separate explicit native actions.
pub async fn request_publication(
    State(state): State<AppState>,
    Form(pairs): Form<Pairs>,
) -> Response {
    publication_action(&state, pairs, PublicationAction::Request).await
}

pub async fn publish_design(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    publication_action(&state, pairs, PublicationAction::Publish).await
}

/// One explicit confirmation of the exact guide revision shown in the preview.
pub async fn publish_guide(State(state): State<AppState>, Form(pairs): Form<Pairs>) -> Response {
    publication_action(&state, pairs, PublicationAction::RequestAndPublish).await
}

#[derive(Clone, Copy)]
enum PublicationAction {
    Request,
    Publish,
    RequestAndPublish,
}

struct PublicationCommand {
    target: crate::host::teletext_authoring::TeletextAuthoringPublicationTarget,
    expected_generation_id: Option<i64>,
    owner: Option<ersatzrs_domain::TeletextPageAddress>,
}

async fn publication_action(state: &AppState, pairs: Pairs, action: PublicationAction) -> Response {
    use crate::host::teletext_authoring::{
        publish_teletext_generation, request_teletext_publication, TeletextAuthoringPublishTarget,
    };
    let channel = redirect_channel(&pairs);
    let deadline = std::time::Instant::now()
        .checked_add(ersatzrs_app::teletext_channel_documents::PREPARATION_TIMEOUT);
    let command = match publication_command(pairs, action) {
        Ok(command) => command,
        Err(code) => return respond(channel, "publication", Err(code)),
    };
    let Some(deadline) = deadline else {
        return respond(channel, "publication", Err("expired"));
    };
    let identity = command.target.identity;
    let mut target = command.target;
    let result = match action {
        PublicationAction::Request => request_teletext_publication(state, target, deadline)
            .await
            .map(|_| "publication-requested"),
        PublicationAction::Publish => publish_teletext_generation(
            state,
            TeletextAuthoringPublishTarget {
                publication: target,
                expected_generation_id: command.expected_generation_id,
            },
            deadline,
        )
        .await
        .map(|_| "publication-selected"),
        PublicationAction::RequestAndPublish => {
            match request_teletext_publication(state, target.clone(), deadline).await {
                Ok(pending) => {
                    target.expected_request_id = Some(pending.request_id);
                    publish_teletext_generation(
                        state,
                        TeletextAuthoringPublishTarget {
                            publication: target,
                            expected_generation_id: command.expected_generation_id,
                        },
                        deadline,
                    )
                    .await
                    .map(|_| "publication-selected")
                }
                Err(error) => Err(error),
            }
        }
    };
    let mut query = format!(
        "design_id={}&revision={}{}",
        identity.design_id,
        identity.revision,
        preview_destination(command.owner),
    );
    if matches!(action, PublicationAction::RequestAndPublish) {
        query.push_str("&guide_setup=1");
    }
    match result {
        Ok(code) => {
            query.push_str("&saved=");
            query.push_str(code);
        }
        Err(error) if error.code() == "conflict" => {
            query.push_str("&error=publication-conflict");
        }
        Err(error) => query.push_str(&authoring_error_query(&error)),
    }
    Redirect::to(&format!("/channels/{channel}/teletext?{query}")).into_response()
}

fn publication_command(
    pairs: Pairs,
    action: PublicationAction,
) -> ControlResult<PublicationCommand> {
    use crate::host::teletext_authoring::{
        TeletextAuthoringIdentity, TeletextAuthoringPublicationTarget,
    };
    use ersatzrs_domain::{TeletextPageAddress, TeletextPageNumber, TeletextSubcode};
    let mut fields = fields(pairs)?;
    let identity = TeletextAuthoringIdentity {
        channel_id: positive(&take(&mut fields, "channel_id")?)?,
        design_id: positive(&take(&mut fields, "design_id")?)?,
        revision: positive(&take(&mut fields, "revision")?)?,
    };
    let digest = take(&mut fields, "digest")?;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("invalid-input");
    }
    let expected_design_head = positive(&take(&mut fields, "expected_design_head")?)?;
    let expected_request_id = optional_positive(&take(&mut fields, "expected_request_id")?)?;
    let expected_generation_id = match action {
        PublicationAction::Request => None,
        PublicationAction::Publish | PublicationAction::RequestAndPublish => {
            optional_positive(&take(&mut fields, "expected_generation_id")?)?
        }
    };
    let owner = match fields.remove("preview_absence").as_deref() {
        Some("1") => None,
        Some(_) => return Err("invalid-input"),
        None => {
            let page = take(&mut fields, "preview_page")?
                .parse::<u16>()
                .map_err(|_| "invalid-input")?;
            let subcode = take(&mut fields, "preview_subcode")?;
            if subcode.len() != 4 || !subcode.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("invalid-input");
            }
            Some(TeletextPageAddress {
                page: TeletextPageNumber::new(page).map_err(|_| "invalid-input")?,
                subcode: TeletextSubcode::new(
                    u16::from_str_radix(&subcode, 16).map_err(|_| "invalid-input")?,
                )
                .map_err(|_| "invalid-input")?,
            })
        }
    };
    if !fields.is_empty() {
        return Err("invalid-input");
    }
    Ok(PublicationCommand {
        target: TeletextAuthoringPublicationTarget {
            identity,
            digest,
            expected_design_head,
            expected_request_id,
        },
        expected_generation_id,
        owner,
    })
}

fn prepare_command(
    pairs: Pairs,
) -> ControlResult<(
    crate::host::teletext_authoring::TeletextAuthoringPrepare,
    Option<ersatzrs_domain::TeletextPageAddress>,
)> {
    use crate::host::teletext_authoring::TeletextAuthoringScope;
    use ersatzrs_domain::{TeletextPageAddress, TeletextPageNumber, TeletextSubcode};
    let (pairs, guide_channel_ids) = guide_channel_fields(pairs)?;
    let mut fields = fields(pairs)?;
    let channel_id = positive(&take(&mut fields, "channel_id")?)?;
    let selection_digest = take(&mut fields, "selection_digest")?;
    if selection_digest.len() != 64
        || !selection_digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("invalid-input");
    }
    let name = take(&mut fields, "name")?;
    let scope = match fields.remove("scope").as_deref() {
        None | Some("base") => TeletextAuthoringScope::Base,
        Some("effective") => TeletextAuthoringScope::Effective,
        _ => return Err("invalid-input"),
    };
    if scope == TeletextAuthoringScope::Effective
        && fields.is_empty()
        && guide_channel_ids.is_empty()
    {
        return Ok((
            crate::host::teletext_authoring::TeletextAuthoringPrepare {
                scope,
                channel_id,
                selection_digest,
                input_json: String::new(),
                name,
            },
            None,
        ));
    }

    let addon = take(&mut fields, "entry_addon_id")?;
    ersatzrs_addon_contract::validate_addon_id(&addon).map_err(|_| "invalid-input")?;
    let page = take(&mut fields, "entry_page")?
        .parse::<u16>()
        .map_err(|_| "invalid-input")?;
    let subcode = take(&mut fields, "entry_subcode")?;
    if subcode.is_empty() || subcode.len() > 4 {
        return Err("invalid-input");
    }
    let subcode = u16::from_str_radix(&subcode, 16).map_err(|_| "invalid-input")?;
    let owner = TeletextPageAddress {
        page: TeletextPageNumber::new(page).map_err(|_| "invalid-input")?,
        subcode: TeletextSubcode::new(subcode).map_err(|_| "invalid-input")?,
    };
    let region = take(&mut fields, "v1_region")?;
    let lifecycle = take(&mut fields, "resource_transmissions")?;
    if lifecycle.len() > 65_536 {
        return Err("limit");
    }
    if !fields.is_empty() {
        return Err("invalid-input");
    }
    let mut input = serde_json::json!({
        "input_version": 1, "channel_id": channel_id, "entry_addon_id": addon,
        "entry": owner, "v1_region": region,
    });
    if !guide_channel_ids.is_empty() {
        input["input_version"] = serde_json::json!(2);
        input["guide_channel_ids"] = serde_json::json!(guide_channel_ids);
    }
    let mut input_json = serde_json::to_string(&input).map_err(|_| "invalid-input")?;
    // Keep the submitted JSON untouched until the closed typed parser checks it;
    // a Value round-trip would silently discard duplicate lifecycle fields.
    input_json.pop();
    input_json.push_str(",\"resource_transmissions\":");
    input_json.push_str(&lifecycle);
    input_json.push('}');
    Ok((
        crate::host::teletext_authoring::TeletextAuthoringPrepare {
            scope,
            channel_id,
            selection_digest,
            input_json,
            name,
        },
        Some(owner),
    ))
}

fn guide_channel_fields(pairs: Pairs) -> ControlResult<(Pairs, Vec<i64>)> {
    let mut other = Vec::with_capacity(pairs.len());
    let mut channels = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, value) in pairs {
        if key != "guide_channel_id" {
            other.push((key, value));
            continue;
        }
        if channels.len() >= ersatzrs_addon_contract::MAX_TELETEXT_PAGES_CHANNELS {
            return Err("limit");
        }
        let id = positive(&value).map_err(|_| "invalid-input")?;
        if !seen.insert(id) {
            return Err("invalid-input");
        }
        channels.push(id);
    }
    Ok((other, channels))
}

fn preview_destination(owner: Option<ersatzrs_domain::TeletextPageAddress>) -> String {
    owner.map_or_else(
        || "&absence=1".to_owned(),
        |owner| format!("&page={}&subcode={:04x}", owner.page, owner.subcode.get()),
    )
}

fn authoring_error_query(
    error: &crate::host::teletext_authoring::TeletextAuthoringError,
) -> String {
    format!("&error={}{}", error.code(), authoring_error_location(error))
}

pub(super) fn authoring_error_location(
    error: &crate::host::teletext_authoring::TeletextAuthoringError,
) -> String {
    use std::fmt::Write as _;
    let mut query = String::new();
    if let Some(location) = &error.location {
        if let Some(resource) = location.resource {
            if let Ok(raw) = serde_json::to_string(&resource) {
                query.push_str("&error_resource=");
                query.push_str(&urlencoding::encode(&raw));
            }
        }
        if let Some(owner) = location.owner {
            let _ = write!(
                query,
                "&error_page={}&error_subcode={:04x}",
                owner.page,
                owner.subcode.get()
            );
        }
        if let Some((row, column)) = location.position {
            let _ = write!(query, "&error_row={row}&error_column={column}");
        }
    }
    query
}

fn respond(channel: i64, action: &str, result: ControlResult<()>) -> Response {
    let target = if channel > 0 {
        format!("/channels/{channel}/teletext")
    } else {
        "/channels".to_owned()
    };
    let query = match result {
        Ok(()) => format!("saved={action}"),
        Err(code) => format!("error={code}"),
    };
    Redirect::to(&format!("{target}?{query}")).into_response()
}

fn redirect_channel(pairs: &Pairs) -> i64 {
    pairs
        .iter()
        .find(|(key, _)| key == "channel_id")
        .and_then(|(_, value)| positive(value).ok())
        .unwrap_or(0)
}

fn fields(pairs: Pairs) -> ControlResult<Fields> {
    if pairs.len() > MAX_TELETEXT_PROFILE_SETTINGS * 5 + 7 {
        return Err("limit");
    }
    let mut fields = Fields::new();
    let mut bytes = 0_usize;
    for (key, value) in pairs {
        bytes = bytes.saturating_add(key.len()).saturating_add(value.len());
        if bytes > MAX_TELETEXT_FORM_BYTES || key.len() > 256 || value.contains('\0') {
            return Err("invalid");
        }
        if fields.insert(key, value).is_some() {
            return Err("invalid");
        }
    }
    Ok(fields)
}

fn take(fields: &mut Fields, key: &str) -> ControlResult<String> {
    fields.remove(key).ok_or("invalid")
}

fn positive(value: &str) -> ControlResult<i64> {
    value
        .parse::<i64>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or("invalid")
}

fn optional_positive(value: &str) -> ControlResult<Option<i64>> {
    if value.is_empty() {
        Ok(None)
    } else {
        positive(value).map(Some)
    }
}

fn owner(fields: &mut Fields) -> ControlResult<(i64, String)> {
    let channel = positive(&take(fields, "channel_id")?)?;
    let addon = take(fields, "addon_id")?;
    ersatzrs_addon_contract::validate_addon_id(&addon).map_err(|_| "invalid")?;
    Ok((channel, addon))
}

fn installation(fields: &mut Fields) -> ControlResult<TeletextInstallationSnapshot> {
    let raw = take(fields, "expected_installation")?;
    if raw.len() > 8192 {
        return Err("limit");
    }
    let token: TeletextInstallationData = serde_json::from_str(&raw).map_err(|_| "invalid")?;
    Ok(token.into())
}

fn profile_command(pairs: Pairs) -> ControlResult<(i64, TeletextProfileSave)> {
    let mut fields = fields(pairs)?;
    let (channel, addon_id) = owner(&mut fields)?;
    let name = take(&mut fields, "name")?;
    let profile = optional_positive(&take(&mut fields, "profile_id")?)?;
    let revision = optional_positive(&take(&mut fields, "expected_profile_revision")?)?;
    let existing = match (profile, revision) {
        (None, None) => None,
        (Some(id), Some(revision)) => Some((id, revision)),
        _ => return Err("invalid"),
    };
    let expected_installation = installation(&mut fields)?;
    let count = take(&mut fields, "setting_count")?
        .parse::<usize>()
        .map_err(|_| "invalid")?;
    if count > MAX_TELETEXT_PROFILE_SETTINGS {
        return Err("limit");
    }
    let settings = settings(&mut fields, count)?;
    if !fields.is_empty() {
        return Err("invalid");
    }
    ersatzrs_domain::validate_teletext_profile_values(&name, &settings).map_err(|_| "invalid")?;
    Ok((
        channel,
        TeletextProfileSave {
            addon_id,
            name,
            settings,
            expected_installation,
            existing,
        },
    ))
}

fn settings(fields: &mut Fields, count: usize) -> ControlResult<Vec<TeletextProfileSetting>> {
    let mut settings = Vec::with_capacity(count);
    let mut keys = BTreeSet::new();
    for index in 0..count {
        let prefix = format!("setting.{index}");
        let key = take(fields, &format!("{prefix}.key"))?;
        if key.is_empty() || key.len() > MAX_TELETEXT_PROFILE_KEY_BYTES || !keys.insert(key.clone())
        {
            return Err("invalid");
        }
        let mode = take(fields, &format!("{prefix}.mode"))?;
        let value = take(fields, &format!("{prefix}.value"))?;
        let kind = take(fields, &format!("{prefix}.reference_kind"))?;
        let reference = take(fields, &format!("{prefix}.reference"))?;
        if value.len() > MAX_TELETEXT_PROFILE_VALUE_BYTES
            || reference.len() > MAX_TELETEXT_PROFILE_VALUE_BYTES
        {
            return Err("limit");
        }
        let value = match mode.as_str() {
            "inherit" => continue,
            "literal" => TeletextProfileValue::Literal(value),
            "reference" => TeletextProfileValue::SecretReference {
                kind: match kind.as_str() {
                    "environment" => TeletextSecretReferenceKind::Environment,
                    "file" => TeletextSecretReferenceKind::File,
                    _ => return Err("invalid"),
                },
                reference,
            },
            _ => return Err("invalid"),
        };
        settings.push(TeletextProfileSetting { key, value });
    }
    Ok(settings)
}

fn binding_command(pairs: Pairs) -> ControlResult<ChannelTeletextBindingSave> {
    let mut fields = fields(pairs)?;
    let (channel_id, addon_id) = owner(&mut fields)?;
    let choice = take(&mut fields, "profile_choice")?;
    let (id, revision) = choice.split_once(':').ok_or("invalid")?;
    let profile_id = positive(id)?;
    let expected_profile_revision = positive(revision)?;
    let expected_binding_revision =
        optional_positive(&take(&mut fields, "expected_binding_revision")?)?;
    let expected_installation = installation(&mut fields)?;
    if !fields.is_empty() {
        return Err("invalid");
    }
    Ok(ChannelTeletextBindingSave {
        channel_id,
        addon_id,
        profile_id,
        enabled: true,
        expected_installation,
        expected_profile_revision,
        expected_binding_revision,
    })
}

fn off_command(pairs: Pairs) -> ControlResult<(i64, String, i64)> {
    let mut fields = fields(pairs)?;
    let (channel, addon) = owner(&mut fields)?;
    let revision = positive(&take(&mut fields, "expected_binding_revision")?)?;
    if !fields.is_empty() {
        return Err("invalid");
    }
    Ok((channel, addon, revision))
}

async fn save_profile_with_application(
    application: &ApplicationServices,
    channel: i64,
    save: TeletextProfileSave,
) -> ControlResult<()> {
    // Profiles are shared; the page channel is validated without saving it.
    if application
        .get_channel_editor(ersatzrs_app::queries::GetChannelEditor {
            channel_id: channel,
        })
        .await
        .map_err(|_| "storage")?
        .is_none()
    {
        return Err("invalid");
    }
    supported_edit(application, &save).await?;
    mutation(application.save_teletext_profile(&save).await)
}

fn mutation<T>(
    result: ersatzrs_core::repositories::Result<TeletextProfileMutation<T>>,
) -> ControlResult<()> {
    match result.map_err(|_| "storage")? {
        TeletextProfileMutation::Saved(_) => Ok(()),
        TeletextProfileMutation::Rejected(reason) => Err(rejection(reason)),
    }
}

fn rejection(reason: TeletextProfileRejection) -> &'static str {
    use TeletextProfileRejection as R;
    match reason {
        R::Conflict | R::NameConflict => "conflict",
        R::InstallationUnavailable => "unavailable",
        R::WrongAddon => "wrong-addon",
        R::MissingProfile => "missing-profile",
        R::DeletedProfile => "deleted-profile",
        R::BindingLimit | R::RevisionLimit => "limit",
        R::MissingChannel
        | R::MissingBinding
        | R::DisabledBinding
        | R::InvalidSettings
        | R::InvalidValues => "invalid",
    }
}

async fn supported_edit(
    application: &ApplicationServices,
    save: &TeletextProfileSave,
) -> ControlResult<()> {
    let Some((id, revision)) = save.existing else {
        return Ok(());
    };
    let profiles = application
        .list_teletext_profiles(&save.addon_id)
        .await
        .map_err(|_| "storage")?;
    let Some(profile) = profiles.iter().find(|read| read.profile.id == id) else {
        // The transaction distinguishes absent profiles from foreign ownership.
        return Ok(());
    };
    if profile.profile.deleted {
        return Err("deleted-profile");
    }
    if profile.profile.revision != revision {
        return Err("conflict");
    }
    let overview = application
        .addon_overview()
        .await
        .map_err(|_| "unavailable")?;
    let installed = overview
        .installed
        .iter()
        .find(|addon| addon.addon_id == save.addon_id)
        .ok_or("unavailable")?;
    for setting in &profile.profile.settings {
        let Some(definition) = installed
            .manifest
            .settings
            .iter()
            .find(|item| item.key == setting.key)
        else {
            return Err("invalid");
        };
        let supported = match &setting.value {
            TeletextProfileValue::Literal(_) => {
                definition.kind != ersatzrs_addon_contract::AddonSettingKind::SecretReference
            }
            TeletextProfileValue::SecretReference { .. } => {
                definition.kind == ersatzrs_addon_contract::AddonSettingKind::SecretReference
            }
        };
        if !supported {
            return Err("invalid");
        }
    }
    Ok(())
}

#[cfg(test)]
mod guide_prepare_tests {
    use super::*;

    fn prepared_fields() -> Pairs {
        [
            ("channel_id", "44".to_owned()),
            ("selection_digest", "a".repeat(64)),
            ("name", "Synthetic guide draft".to_owned()),
            ("entry_addon_id", "org.example.guide".to_owned()),
            ("entry_page", "200".to_owned()),
            ("entry_subcode", "0000".to_owned()),
            ("v1_region", "western_latin".to_owned()),
            ("resource_transmissions", "[]".to_owned()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
    }

    #[test]
    fn guide_source_form_is_explicit_and_retains_the_static_version_one_shape() {
        let (request, _) = prepare_command(prepared_fields()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&request.input_json).unwrap();
        assert_eq!(value["input_version"], 1);
        assert!(value.get("guide_channel_ids").is_none());
        let mut fields = prepared_fields();
        fields.extend([
            ("guide_channel_id".to_owned(), "12".to_owned()),
            ("guide_channel_id".to_owned(), "2".to_owned()),
        ]);
        let lifecycle = r#"[{"page":100,"page":101}]"#;
        fields
            .iter_mut()
            .find(|(key, _)| key == "resource_transmissions")
            .unwrap()
            .1 = lifecycle.to_owned();
        let (request, _) = prepare_command(fields).unwrap();
        assert!(request
            .input_json
            .ends_with(&format!("\"resource_transmissions\":{lifecycle}}}")));
        let value: serde_json::Value = serde_json::from_str(&request.input_json).unwrap();
        assert_eq!(value["input_version"], 2);
        assert_eq!(value["guide_channel_ids"], serde_json::json!([12, 2]));
        assert_eq!(value["channel_id"], 44);
    }

    #[test]
    fn guide_source_form_rejects_bad_repeated_ids_without_relaxing_closed_fields() {
        for value in ["", "0", "-1", "x", "9223372036854775808"] {
            assert!(
                guide_channel_fields(vec![("guide_channel_id".to_owned(), value.to_owned())])
                    .is_err()
            );
        }
        assert!(guide_channel_fields(vec![
            ("guide_channel_id".to_owned(), "1".to_owned()),
            ("guide_channel_id".to_owned(), "01".to_owned()),
        ])
        .is_err());
        let fields: Pairs = (1..=ersatzrs_addon_contract::MAX_TELETEXT_PAGES_CHANNELS)
            .map(|id| ("guide_channel_id".to_owned(), id.to_string()))
            .collect();
        assert!(guide_channel_fields(fields.clone()).is_ok());
        let mut excessive = fields;
        excessive.push(("guide_channel_id".to_owned(), "99999".to_owned()));
        assert!(matches!(guide_channel_fields(excessive), Err("limit")));
        for (key, value) in [("guide_channel_ids", "[1]"), ("entry_page", "201")] {
            let mut fields = prepared_fields();
            fields.push((key.to_owned(), value.to_owned()));
            assert!(prepare_command(fields).is_err());
        }
    }

    #[test]
    fn effective_off_never_accepts_unexamined_guide_sources() {
        let mut fields: Pairs = [
            ("channel_id", "44".to_owned()),
            ("selection_digest", "a".repeat(64)),
            ("name", "Synthetic Off draft".to_owned()),
            ("scope", "effective".to_owned()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
        let (request, owner) = prepare_command(fields.clone()).unwrap();
        assert!(request.input_json.is_empty());
        assert!(owner.is_none());
        fields.push(("guide_channel_id".to_owned(), "12".to_owned()));
        assert!(prepare_command(fields).is_err());
    }
}
