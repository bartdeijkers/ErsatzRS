use super::*;
use axum::{body::Body, Form, Json};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::{json, Value};
use std::time::SystemTime;
use tower::ServiceExt as _;

const ISSUER: &str = "https://issuer.example";
const ORIGIN: &str = "https://admin.example";
const CLIENT: &str = "test:client+web";
const SECRET: &str = "synthetic+client/symbols=% for test only";

#[test]
fn pkce_challenge_matches_rfc_7636_appendix_b() {
    assert_eq!(
        super::challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

// The synthetic code carries the expected nonce and PKCE challenge, so this
// loopback provider needs no shared state with the application under test.
async fn token(
    State(auth): State<TokenAuth>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Result<Json<Value>, StatusCode> {
    // RFC 6749 section 2.3.1 applies form encoding to each credential before Basic.
    let encoded = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        "test%3Aclient%2Bweb:synthetic%2Bclient%2Fsymbols%3D%25+for+test+only",
    );
    let authenticated = match auth {
        TokenAuth::Basic => {
            headers
                .get(header::AUTHORIZATION)
                .is_some_and(|h| h == format!("Basic {encoded}").as_str())
                && !form.contains_key("client_secret")
        }
        TokenAuth::Post => {
            !headers.contains_key(header::AUTHORIZATION)
                && form.get("client_id").is_some_and(|v| v == CLIENT)
                && form.get("client_secret").is_some_and(|v| v == SECRET)
        }
    };
    if !authenticated {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let (nonce, remainder) = form["code"]
        .split_once('.')
        .ok_or(StatusCode::BAD_REQUEST)?;
    let (expected, variant) = remainder.split_once('.').unwrap_or((remainder, ""));
    if super::challenge(&form["code_verifier"]) != expected
        || form["redirect_uri"] != format!("{ORIGIN}/callback")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut claims = json!({
        "iss": ISSUER,
        "aud": CLIENT,
        "iat": now,
        "exp": now + 600,
        "sub": "test-user",
        "nonce": nonce,
    });
    match variant {
        "expired" => claims["exp"] = json!(now - 120),
        "issuer" => claims["iss"] = json!("https://other.example"),
        "audience" => claims["aud"] = json!("unrelated-client"),
        "multiple" => claims["aud"] = json!([CLIENT, "unrelated-client"]),
        "party" => claims["azp"] = json!("unrelated-client"),
        "future" => claims["iat"] = json!(now + 300),
        "not-yet" => claims["nbf"] = json!(now + 300),
        _ => {}
    }
    let key = if variant == "signature" {
        "unrelated-synthetic-client-secret-for-test-only"
    } else {
        SECRET
    };
    let id_token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(key.as_bytes()).unwrap(),
    )
    .unwrap();
    Ok(Json(json!({
        "id_token": id_token,
        "token_type": "Bearer",
        "access_token": "fixture"
    })))
}

fn test_identity(
    address: std::net::SocketAddr,
    client_id: &str,
    provider_logout: bool,
    signing: Signing,
) -> Identity {
    Identity {
        issuer: ISSUER.into(),
        client_id: client_id.into(),
        secret: SECRET.into(),
        authorization: reqwest::Url::parse(&format!("{ISSUER}/authorize")).unwrap(),
        token: reqwest::Url::parse(&format!("http://{address}/token")).unwrap(),
        token_auth: TokenAuth::Basic,
        require_callback_issuer: false,
        signing,
        http: reqwest::Client::builder().no_proxy().build().unwrap(),
        logout: provider_logout.then(|| format!("{ISSUER}/logout")),
        origin: ORIGIN.into(),
        store: Mutex::default(),
    }
}

// Signed once using an ephemeral 2048-bit RSA key. Only the public modulus
// and signature are retained. The claims expire in 2100 and test the 8h cap.
const PUBLIC_MODULUS: &str = "2X2SjYuSvybmqIS3lnLs-BduVxNYrzESBRbP1Bn_M7YXEFUCpGxBwwQO8bPgw-TTwCFElF8NKHMyUbOJuJaRN14vlkFGx2rkCRAoH0gC-9KusHuwCz_Alb095JrPs3U1J625yvrr6Sv_9l2deMbZKSfbZxI6bewZocin8SSM0qD0S4rcwAZL321QUZ4tL033PYC7F3B77cAnWe2chJ6ymquXA15NTF1vp0OjlIrqAxLY61yuMf8KWbyBIZfuTzo2zB_IJwxYxwcvFDtnRA1BhZZ-YIzMQTBRX8DIHpEQ8blTHNpgrp-gIIv3hC7Qv46NLTHUim9uQ2q5laYwJlzIrw";

async fn rsa_token(Form(form): Form<HashMap<String, String>>) -> Json<Value> {
    const SIGNATURE: &str = "WRF4PmtODojUzJtlceVnFS7LucIh-kPM4_sHaRu4bPsXdweRa6Lu1eGHT9_o71tctis-kDdbrTqVq1w9a3vxzOpFfG7P778aBxdsSbsDuBPGMrWOnw5bgfH3f8raiBSsi7-Ra9j5BF6pKotUF9EPLn3D0GOdEzAk2MuUy3PX6NiNUIaepe2yL-Wg77fC_IG7J9p-Pubjq6U5VXP9-AX_YIcEVMBZC470gvzjyxSbvSsHoMGh8kL6pLWPlFd0JB-_mX3eT60ShG8rA2F2KaIbFciI_GkyZ6dpdOLZctNwmNGIDJRJuOym6D5ilDA2wbPhH0BuWjETxhtFAtOxktRbvg";
    let header = base64::Engine::encode(&URL_SAFE_NO_PAD, r#"{"alg":"RS256","kid":"active"}"#);
    let mut claims = r#"{"iss":"https://issuer.example","aud":"test-client","iat":1704067200,"exp":4102444800,"sub":"test-user","nonce":"fixture"}"#.to_owned();
    if form["code"] == "tampered" {
        claims = claims.replace("test-user", "another-user");
    }
    let body = base64::Engine::encode(&URL_SAFE_NO_PAD, claims);
    Json(json!({"id_token": format!("{header}.{body}.{SIGNATURE}")}))
}

#[tokio::test]
async fn rsa_login_requires_a_unique_matching_jwks_signing_key_and_valid_signature() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let active = json!({"kid":"active", "kty":"RSA", "alg":"RS256", "use":"sig",
        "key_ops":["verify"], "n":PUBLIC_MODULUS, "e":"AQAB"});
    let mut retired = active.clone();
    retired["kid"] = json!("retired");
    let keys = Arc::new(Mutex::new(json!([retired, active])));
    let published = keys.clone();
    let provider = Router::new().route("/token", post(rsa_token)).route(
        "/keys",
        get(move || async move { Json(json!({"keys": *published.lock().unwrap()})) }),
    );
    tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let jwks = Url::parse(&format!("http://{address}/keys")).unwrap();
    let identity = test_identity(address, "test-client", false, Signing::Rsa(jwks));
    let pending = Pending {
        binding: random(),
        nonce: "fixture".into(),
        verifier: random(),
        destination: "/".into(),
        expires: Instant::now() + Duration::from_secs(60),
    };
    assert_eq!(
        identity.authenticate_code("valid", &pending).await,
        Some(28_800)
    );
    assert_eq!(identity.authenticate_code("tampered", &pending).await, None);
    let mut encryption = active.clone();
    encryption["use"] = json!("enc");
    let mut signing_only = active.clone();
    signing_only["key_ops"] = json!(["sign"]);
    for rejected in [
        json!([retired]),
        json!([active, active]),
        json!([encryption]),
        json!([signing_only]),
    ] {
        *keys.lock().unwrap() = rejected;
        assert_eq!(identity.authenticate_code("valid", &pending).await, None);
    }
}

async fn fixture(provider_logout: bool) -> (Arc<Identity>, Router) {
    provider_fixture(provider_logout, TokenAuth::Basic, false).await
}

async fn provider_fixture(
    provider_logout: bool,
    token_auth: TokenAuth,
    require_callback_issuer: bool,
) -> (Arc<Identity>, Router) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/token", post(token))
                .with_state(token_auth),
        )
        .await
        .unwrap();
    });
    let identity = Arc::new(Identity {
        token_auth,
        require_callback_issuer,
        ..test_identity(address, CLIENT, provider_logout, Signing::Hmac)
    });
    let routes =
        Router::new()
            .fallback(|| async { StatusCode::OK })
            .layer(middleware::from_fn_with_state(
                None::<ersatzrs_infra::api_security::ApiKey>,
                crate::host::api_security::authenticate,
            ));
    let app = protect(routes, identity.clone());
    (identity, app)
}

async fn request(app: &Router, path: &str, cookies: &str, origin: Option<&str>) -> Response {
    let mut request = axum::http::Request::builder()
        .uri(path)
        .header(header::COOKIE, cookies);
    if let Some(origin) = origin {
        request = request.method(Method::POST).header(header::ORIGIN, origin);
    }
    app.clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

fn browser_cookie(response: &Response, name: &str) -> String {
    let cookie = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .find(|v| v.to_str().unwrap().starts_with(&format!("{name}=")))
        .unwrap();
    assert!(cookie.is_sensitive());
    let text = cookie.to_str().unwrap();
    for attribute in ["Path=/", "Secure", "HttpOnly", "SameSite=Lax"] {
        assert!(text.split("; ").any(|part| part == attribute));
    }
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    text.split(';').next().unwrap().to_owned()
}

async fn login(app: &Router) -> (String, HashMap<String, String>) {
    let start = request(app, "/admin?tab=guide", "", None).await;
    assert_eq!(start.status(), StatusCode::SEE_OTHER);
    let url = reqwest::Url::parse(start.headers()[header::LOCATION].to_str().unwrap()).unwrap();
    let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["scope"], "openid");
    (browser_cookie(&start, LOGIN), params)
}

fn callback_path(params: &HashMap<String, String>) -> String {
    format!(
        "/callback?state={}&code={}.{}",
        params["state"], params["nonce"], params["code_challenge"]
    )
}

#[tokio::test]
async fn provider_can_require_post_authentication_and_callback_issuer() {
    assert_eq!(TokenAuth::discover(None), Ok(TokenAuth::Basic));
    assert_eq!(
        TokenAuth::discover(Some(&[
            "client_secret_post".into(),
            "client_secret_basic".into()
        ])),
        Ok(TokenAuth::Basic)
    );
    assert!(TokenAuth::discover(Some(&["private_key_jwt".into()])).is_err());
    let auth = TokenAuth::discover(Some(&["client_secret_post".into()])).unwrap();
    assert_eq!(auth, TokenAuth::Post);
    let (identity, app) = provider_fixture(false, auth, true).await;
    let (cookie, params) = login(&app).await;
    let path = callback_path(&params);
    for suffix in [
        "",
        "&iss=https%3A%2F%2Fother.example",
        "&iss=https%3A%2F%2Fissuer.example&error=access_denied",
    ] {
        let response = request(&app, &format!("{path}{suffix}"), &cookie, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(identity
            .store
            .lock()
            .unwrap()
            .pending
            .contains_key(&params["state"]));
    }
    let valid = format!("{path}&iss=https%3A%2F%2Fissuer.example");
    let response = request(&app, &valid, &cookie, None).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/admin?tab=guide");
}

#[tokio::test]
async fn signed_login_is_bound_to_browser_and_single_use_then_logout_revokes_it() {
    let (_identity, app) = fixture(true).await;
    let (binding, params) = login(&app).await;
    let path = callback_path(&params);
    let (other, _) = login(&app).await;
    for wrong in ["", &other, &format!("{binding}; {other}")] {
        assert_eq!(
            request(&app, &path, wrong, None).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let response = request(&app, &path, &binding, None).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/admin?tab=guide");
    assert_eq!(browser_cookie(&response, LOGIN), format!("{LOGIN}="));
    let session = browser_cookie(&response, SESSION);
    assert_eq!(
        request(&app, &path, &binding, None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, "/api/sessions", &session, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    for path in ["/admin-api/edit", "/account/logout"] {
        assert_eq!(
            request(&app, path, &session, Some("https://other.example"))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let admin = request(&app, "/admin-api/edit", &session, Some(ORIGIN)).await;
    assert_eq!(admin.status(), StatusCode::OK);
    assert_eq!(admin.headers()[header::CACHE_CONTROL], "private, no-store");
    let logout = request(&app, "/account/logout", &session, Some(ORIGIN)).await;
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        logout.headers()[header::LOCATION],
        format!("{ISSUER}/logout")
    );
    assert_eq!(browser_cookie(&logout, SESSION), format!("{SESSION}="));
    assert_eq!(
        request(&app, "/admin-api/edit", &session, Some(ORIGIN))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn local_logout_replaces_the_private_page_with_a_localized_confirmation() {
    let (_identity, app) = fixture(false).await;
    for (path, label) in [
        ("/account/logout?lang=nl", "Aanmelden"),
        ("/account/logout", "Sign in"),
    ] {
        let response = request(&app, path, "", Some(ORIGIN)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(browser_cookie(&response, SESSION), format!("{SESSION}="));
        let body = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(label));
        assert!(html.contains(r#"href="/""#));
    }
}

#[tokio::test]
async fn invalid_token_claims_or_signature_never_create_a_session() {
    let (identity, app) = fixture(true).await;
    for variant in [
        "expired",
        "issuer",
        "audience",
        "multiple",
        "party",
        "future",
        "not-yet",
        "signature",
    ] {
        let (cookie, params) = login(&app).await;
        let path = format!("{}.{variant}", callback_path(&params));
        let response = request(&app, &path, &cookie, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{variant}");
        assert!(identity.store.lock().unwrap().sessions.is_empty());
    }
}

#[tokio::test]
async fn wrong_state_or_nonce_and_expired_logins_or_sessions_are_rejected() {
    let (identity, app) = fixture(true).await;
    let (cookie, mut params) = login(&app).await;
    let state = params.insert("state".into(), "wrong".into()).unwrap();
    assert_eq!(
        request(&app, &callback_path(&params), &cookie, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    params.insert("state".into(), state);
    params.insert("nonce".into(), "wrong".into());
    assert_eq!(
        request(&app, &callback_path(&params), &cookie, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(identity.store.lock().unwrap().sessions.is_empty());

    let (cookie, params) = login(&app).await;
    identity
        .store
        .lock()
        .unwrap()
        .pending
        .get_mut(&params["state"])
        .unwrap()
        .expires = Instant::now();
    assert_eq!(
        request(&app, &callback_path(&params), &cookie, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    identity
        .store
        .lock()
        .unwrap()
        .sessions
        .insert("expired".into(), Instant::now());
    assert_eq!(
        request(&app, "/admin-api/edit", &format!("{SESSION}=expired"), None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn unauthenticated_streams_and_probes_stay_public_but_admin_calls_do_not_redirect() {
    let (_identity, app) = fixture(true).await;
    for path in [
        "/iptv/channels.m3u",
        "/discover.json",
        "/lineup.json",
        "/healthz",
        "/jukebox/watch/1",
        "/jukebox/v1/channels/1/catalog",
    ] {
        assert_eq!(request(&app, path, "", None).await.status(), StatusCode::OK);
    }
    for path in ["/api/sessions", "/admin-api/list", "/api/troubleshoot/test"] {
        assert_eq!(
            request(&app, path, "", None).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(&app, "//other.example/", "", None).await.status(),
        StatusCode::BAD_REQUEST
    );
}
