//! Optional browser authentication for the management listener (ADR 0155).
//! Pending logins and sessions are opaque, bounded and local to this process.

use axum::{
    extract::{Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use jsonwebtoken::{
    jwk::{JwkSet, KeyAlgorithm, KeyOperations, PublicKeyUse},
    Algorithm, DecodingKey, Validation,
};
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

const LOGIN: &str = "__Host-ers-login";
const SESSION: &str = "__Host-ers-session";
const MAX_LOGINS: usize = 1024;
const MAX_SESSIONS: usize = 4096;

struct Pending {
    binding: String,
    nonce: String,
    verifier: String,
    destination: String,
    expires: Instant,
}

#[derive(Default)]
struct Store {
    pending: HashMap<String, Pending>,
    sessions: HashMap<String, Instant>,
}

pub(super) struct Identity {
    issuer: String,
    client_id: String,
    secret: String,
    authorization: Url,
    token: Url,
    token_auth: TokenAuth,
    require_callback_issuer: bool,
    signing: Signing,
    http: reqwest::Client,
    logout: Option<String>,
    origin: String,
    store: Mutex<Store>,
}

fn https(raw: &str) -> Result<reqwest::Url, &'static str> {
    let url = reqwest::Url::parse(raw).map_err(|_| "invalid OIDC URL")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("OIDC URLs require HTTPS and no credentials or fragments");
    }
    Ok(url)
}

pub(super) async fn configured() -> Result<Option<Arc<Identity>>, &'static str> {
    let read = |key: &str| {
        ersatzrs_infra::startup_config::oidc_setting(key)
            .map(|s| s.into_string().map_err(|_| "invalid OIDC configuration"))
            .transpose()
    };
    let settings = [
        read("Authority")?,
        read("ClientId")?,
        read("ClientSecret")?,
        read("PublicOrigin")?,
        read("LogoutUri")?,
    ];
    if settings.iter().all(Option::is_none) {
        return Ok(None);
    }
    let [Some(issuer), Some(id), Some(secret), Some(origin), logout] = settings else {
        return Err("OIDC requires Authority, ClientId, ClientSecret and PublicOrigin");
    };
    let origin = https(&origin)?;
    if origin.path() != "/"
        || origin.query().is_some()
        || id.trim().is_empty()
        || secret.trim().is_empty()
    {
        return Err("invalid OIDC credentials or public origin");
    }
    let origin = origin.origin().ascii_serialization();
    if https(&issuer)?.query().is_some() {
        return Err("invalid OIDC issuer");
    }
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "OIDC client unavailable")?;
    let metadata: Discovery = read_json(http.get(format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    )))
    .await
    .ok_or("OIDC discovery failed")?;
    if metadata.issuer != issuer {
        return Err("unexpected OIDC issuer");
    }
    let authorization = https(&metadata.authorization_endpoint)?;
    let token = https(&metadata.token_endpoint)?;
    let token_auth =
        TokenAuth::discover(metadata.token_endpoint_auth_methods_supported.as_deref())?;
    let signing = if metadata
        .id_token_signing_alg_values_supported
        .iter()
        .any(|a| a == "RS256")
    {
        Signing::Rsa(https(&metadata.jwks_uri)?)
    } else if metadata.id_token_signing_alg_values_supported == ["HS256"] && secret.len() >= 32 {
        Signing::Hmac
    } else {
        return Err("OIDC provider needs RS256 or a dedicated HS256 configuration");
    };
    let logout = match logout.filter(|value| !value.is_empty()) {
        Some(url) => Some(https(&url)?.to_string()),
        None => metadata
            .end_session_endpoint
            .as_deref()
            .map(|url| {
                https(url).map(|mut u| {
                    u.query_pairs_mut().append_pair("client_id", &id);
                    u.to_string()
                })
            })
            .transpose()?,
    };
    Ok(Some(Arc::new(Identity {
        issuer,
        client_id: id,
        secret,
        authorization,
        token,
        token_auth,
        require_callback_issuer: metadata.authorization_response_iss_parameter_supported,
        signing,
        http,
        origin,
        logout,
        store: Mutex::default(),
    })))
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
    jwks_uri: String,
    id_token_signing_alg_values_supported: Vec<String>,
    end_session_endpoint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenAuth {
    Basic,
    Post,
}

impl TokenAuth {
    fn discover(methods: Option<&[String]>) -> Result<Self, &'static str> {
        // Discovery defaults to client_secret_basic. Never retry a consumed
        // authorization code using a different authentication method.
        match methods {
            None => Ok(Self::Basic),
            Some(methods) if methods.iter().any(|m| m == "client_secret_basic") => Ok(Self::Basic),
            Some(methods) if methods.iter().any(|m| m == "client_secret_post") => Ok(Self::Post),
            Some(_) => Err("OIDC token endpoint does not support client secret authentication"),
        }
    }
}

enum Signing {
    Rsa(Url),
    Hmac,
}

async fn read_json<T: serde::de::DeserializeOwned>(request: reqwest::RequestBuilder) -> Option<T> {
    let mut response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len() + chunk.len() > 1024 * 1024 {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}

fn random() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    iat: u64,
    exp: u64,
    nonce: String,
    iss: String,
    aud: serde_json::Value,
    azp: Option<String>,
}

impl Identity {
    async fn authenticate_code(&self, code: &str, pending: &Pending) -> Option<u64> {
        #[derive(Deserialize)]
        struct Tokens {
            id_token: String,
        }
        let redirect = format!("{}/callback", self.origin);
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", pending.verifier.as_str()),
        ];
        let request = self.http.post(self.token.clone());
        let request = match self.token_auth {
            TokenAuth::Basic => {
                // RFC 6749 section 2.3.1 requires form encoding before Basic authentication.
                let credentials =
                    serde_urlencoded::to_string([(&self.client_id, &self.secret)]).ok()?;
                let (username, password) = credentials.split_once('=')?;
                request.basic_auth(username, Some(password))
            }
            TokenAuth::Post => {
                form.push(("client_id", self.client_id.as_str()));
                form.push(("client_secret", self.secret.as_str()));
                request
            }
        };
        let tokens: Tokens = read_json(request.form(&form)).await?;
        let header = jsonwebtoken::decode_header(&tokens.id_token).ok()?;
        // Never accept the token's choice of algorithm, key URL or embedded key.
        let (algorithm, key) = match &self.signing {
            Signing::Hmac => (
                Algorithm::HS256,
                DecodingKey::from_secret(self.secret.as_bytes()).ok()?,
            ),
            Signing::Rsa(uri) => {
                let set: JwkSet = read_json(self.http.get(uri.clone())).await?;
                let mut keys = set.keys.iter().filter(|jwk| {
                    let k = &jwk.common;
                    header
                        .kid
                        .as_ref()
                        .is_none_or(|id| k.key_id.as_ref() == Some(id))
                        && matches!(k.public_key_use, None | Some(PublicKeyUse::Signature))
                        && k.key_operations
                            .as_ref()
                            .is_none_or(|ops| ops.contains(&KeyOperations::Verify))
                        && matches!(k.key_algorithm, None | Some(KeyAlgorithm::RS256))
                        && matches!(
                            jwk.algorithm,
                            jsonwebtoken::jwk::AlgorithmParameters::RSA(_)
                        )
                });
                let key = DecodingKey::from_jwk(keys.next()?).ok()?;
                if keys.next().is_some() {
                    return None;
                }
                (Algorithm::RS256, key)
            }
        };
        let mut policy = Validation::new(algorithm);
        policy.set_audience(&[&self.client_id]);
        policy.set_issuer(&[&self.issuer]);
        policy.set_required_spec_claims(&["sub", "exp", "iss", "aud"]);
        policy.validate_nbf = true;
        policy.leeway = 0;
        let claims = jsonwebtoken::decode::<Claims>(&tokens.id_token, &key, &policy)
            .ok()?
            .claims;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_secs();
        if claims.iss != self.issuer
            || claims.nonce != pending.nonce
            || claims.sub.is_empty()
            || claims.iat > now + 60
            || claims.iat >= claims.exp
            || claims.azp.as_ref().is_some_and(|id| id != &self.client_id)
            || claims.aud.as_array().is_some_and(|aud| aud.len() != 1)
        {
            return None;
        }
        Some(claims.exp.saturating_sub(now).min(28_800))
    }
}

pub(super) fn protect(router: Router, identity: Arc<Identity>) -> Router {
    // The callback must stay outside request tracing, including on errors.
    let account = Router::new()
        .route("/callback", get(callback))
        .route("/account/logout", post(logout))
        .with_state(identity.clone());
    router
        .layer(middleware::from_fn_with_state(identity, authenticate))
        .merge(account)
}

fn cookie<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    let mut values = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(|(k, v)| (k == key && !v.is_empty()).then_some(v));
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

fn set_cookie(response: &mut Response, key: &str, value: &str, age: u64) {
    let mut header = HeaderValue::from_str(&format!(
        "{key}={value}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Lax"
    ))
    .expect("generated base64url cookie");
    header.set_sensitive(true);
    response.headers_mut().append(header::SET_COOKIE, header);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

fn public(path: &str) -> bool {
    super::api_security::machine_path(path)
        || path.starts_with("/iptv/")
        || path.starts_with("/jukebox/watch/")
        || path.starts_with("/jukebox/v1/")
        || matches!(
            path,
            "/healthz"
                | "/favicon.ico"
                | "/device.xml"
                | "/discover.json"
                | "/lineup_status.json"
                | "/lineup.json"
        )
}

fn same_site(identity: &Identity, headers: &HeaderMap) -> bool {
    headers
        .get(header::ORIGIN)
        .is_some_and(|o| o == identity.origin.as_str())
        && headers
            .get("sec-fetch-site")
            .is_none_or(|v| v == "same-origin" || v == "none")
}

async fn authenticate(
    State(identity): State<Arc<Identity>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if public(path) {
        return next.run(request).await;
    }
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    let authorized = cookie(request.headers(), SESSION).is_some_and(|id| {
        identity
            .store
            .lock()
            .expect("OIDC store")
            .sessions
            .get(id)
            .is_some_and(|t| *t > Instant::now())
    });
    if authorized {
        if !safe && !same_site(&identity, request.headers()) {
            return StatusCode::FORBIDDEN.into_response();
        }
        let mut response = next.run(request).await;
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        return response;
    }
    if !safe || path.starts_with("/admin-api/") || path.starts_with("/api/") {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let destination = request.uri().path_and_query().map_or("/", |v| v.as_str());
    if !destination.starts_with('/')
        || destination.starts_with("//")
        || destination.contains('\\')
        || destination.len() > 4096
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let verifier = random();
    let state = random();
    let nonce = random();
    let mut url = identity.authorization.clone();
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", identity.client_id.as_str()),
        ("scope", "openid"),
        ("redirect_uri", &format!("{}/callback", identity.origin)),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &challenge(&verifier)),
        ("code_challenge_method", "S256"),
    ]);
    let binding = random();
    let mut store = identity.store.lock().expect("OIDC store");
    let now = Instant::now();
    store.pending.retain(|_, p| p.expires > now);
    if store.pending.len() >= MAX_LOGINS {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    store.pending.insert(
        state,
        Pending {
            binding: binding.clone(),
            nonce,
            verifier,
            destination: destination.into(),
            expires: now + Duration::from_secs(300),
        },
    );
    let mut response = Redirect::to(url.as_str()).into_response();
    set_cookie(&mut response, LOGIN, &binding, 300);
    response
}

#[derive(serde::Deserialize)]
struct Callback {
    state: String,
    code: String,
    iss: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(identity): State<Arc<Identity>>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response, StatusCode> {
    let denied = StatusCode::UNAUTHORIZED;
    let binding = cookie(&headers, LOGIN).ok_or(denied)?;
    // Validate the authorization response issuer before exchanging the code
    // (RFC 9207). The ID token issuer is checked separately after exchange.
    let valid_issuer = match query.iss {
        Some(issuer) => issuer == identity.issuer,
        None => !identity.require_callback_issuer,
    };
    if !valid_issuer || query.error.is_some() || query.code.is_empty() {
        return Err(denied);
    }
    let pending = {
        let mut store = identity.store.lock().map_err(|_| denied)?;
        if !store
            .pending
            .get(&query.state)
            .is_some_and(|p| p.binding == binding && p.expires > Instant::now())
        {
            return Err(denied);
        }
        store.pending.remove(&query.state).ok_or(denied)?
    };
    let age = identity
        .authenticate_code(&query.code, &pending)
        .await
        .ok_or(denied)?;
    if age == 0 {
        return Err(denied);
    }
    let id = random();
    let mut store = identity.store.lock().map_err(|_| denied)?;
    let now = Instant::now();
    store.sessions.retain(|_, t| *t > now);
    if let Some(old) = cookie(&headers, SESSION) {
        store.sessions.remove(old);
    }
    if store.sessions.len() >= MAX_SESSIONS {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    store
        .sessions
        .insert(id.clone(), now + Duration::from_secs(age));
    let mut response = Redirect::to(&pending.destination).into_response();
    set_cookie(&mut response, LOGIN, "", 0);
    set_cookie(&mut response, SESSION, &id, age);
    Ok(response)
}

async fn logout(
    State(identity): State<Arc<Identity>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if !same_site(&identity, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(id) = cookie(&headers, SESSION) {
        identity
            .store
            .lock()
            .expect("OIDC store")
            .sessions
            .remove(id);
    }
    let mut response = identity.logout.as_deref().map_or_else(
        || {
            use crate::admin::i18n::{text, TextKey, UiLanguage};
            let lang = UiLanguage::from_config(params.get("lang").map_or("en-us",String::as_str));
            axum::response::Html(format!(r#"<!doctype html><html lang="{}"><meta charset="utf-8"><title>{}</title><p>{}</p><a href="/">{}</a></html>"#,
                lang.code(),text(lang,TextKey::SignedOut),text(lang,TextKey::SignedOut),text(lang,TextKey::SignIn))).into_response()
        },|uri|Redirect::to(uri).into_response());
    set_cookie(&mut response, SESSION, "", 0);
    response
}

#[cfg(test)]
mod tests;
