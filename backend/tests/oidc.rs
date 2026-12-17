//! Iteration 12: OpenID Connect, against a mock provider served on localhost
//! (discovery, ES256 keys, and a token endpoint that checks PKCE).

mod common;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    Form, Json, Router,
    extract::State,
    http::{StatusCode, header},
    routing::{get, post},
};
use baby_tracker::config::{Config, OidcConfig};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use common::*;
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const CLIENT: &str = "baby-tracker";

#[derive(Clone)]
struct Provider {
    issuer: String,
    key: SigningKey,
    /// code → (PKCE challenge, ID token claims)
    codes: Arc<Mutex<HashMap<String, (String, Value)>>>,
}

impl Provider {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let p = Provider {
            issuer,
            key: SigningKey::from_slice(&[5; 32]).unwrap(),
            codes: Arc::default(),
        };
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/token", post(token))
            .with_state(p.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        p
    }

    fn sign(&self, claims: &Value, key: &SigningKey) -> String {
        let head = B64.encode(json!({"alg": "ES256", "typ": "JWT", "kid": "k1"}).to_string());
        let body = B64.encode(claims.to_string());
        let input = format!("{head}.{body}");
        let sig: Signature = key.sign(input.as_bytes());
        format!("{input}.{}", B64.encode(sig.to_bytes()))
    }
}

async fn discovery(State(p): State<Provider>) -> Json<Value> {
    let i = &p.issuer;
    Json(json!({
        "issuer": i, "authorization_endpoint": format!("{i}/authorize"), "token_endpoint": format!("{i}/token"),
        "jwks_uri": format!("{i}/jwks"), "response_types_supported": ["code"], "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["ES256"]
    }))
}

async fn jwks(State(p): State<Provider>) -> Json<Value> {
    let point = p.key.verifying_key().to_sec1_point(false);
    Json(json!({"keys": [{
        "kty": "EC", "crv": "P-256", "kid": "k1", "use": "sig", "alg": "ES256",
        "x": B64.encode(point.x().unwrap()), "y": B64.encode(point.y().unwrap())
    }]}))
}

async fn token(
    State(p): State<Provider>,
    Form(f): Form<HashMap<String, String>>,
) -> (StatusCode, Json<Value>) {
    let bad = (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": "invalid_grant"})),
    );
    let Some((challenge, claims)) = p.codes.lock().unwrap().remove(&f["code"]) else {
        return bad;
    };
    let verifier = f.get("code_verifier").cloned().unwrap_or_default();
    if B64.encode(Sha256::digest(verifier.as_bytes())) != challenge {
        return bad;
    }
    let key = match claims.get("_sign_with") {
        Some(_) => SigningKey::from_slice(&[6; 32]).unwrap(),
        None => p.key.clone(),
    };
    let id_token = p.sign(&claims, &key);
    (
        StatusCode::OK,
        Json(
            json!({"access_token": "at", "token_type": "Bearer", "expires_in": 300, "id_token": id_token}),
        ),
    )
}

fn oidc_config(p: &Provider) -> OidcConfig {
    OidcConfig {
        issuer_url: p.issuer.clone(),
        client_id: CLIENT.into(),
        client_secret: Some("shh".into()),
        redirect_url: format!("{ORIGIN}/api/v1/auth/oidc/callback"),
        display_name: "Home sign-in".into(),
        auto_create_users: false,
        admin_group: Some("parents".into()),
        disable_password: false,
    }
}

/// The usual test app, with OIDC set to `oidc`.
async fn with_oidc(oidc: OidcConfig) -> Option<T> {
    let t = setup().await?;
    let mut config = Config::for_tests(ORIGIN);
    config.static_dir = std::env::temp_dir();
    config.oidc = Some(oidc);
    let state = baby_tracker::AppState::new(t.pool.clone(), config);
    Some(T {
        router: baby_tracker::app(state.clone()),
        pool: t.pool,
        owner: t.owner,
        state,
    })
}

fn cookie_named(resp: &axum::http::Response<axum::body::Body>, name: &str) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap().to_owned())
        .find(|c| c.starts_with(&format!("{name}=")) && c.len() > name.len() + 1)
}

fn location(resp: &axum::http::Response<axum::body::Body>) -> String {
    resp.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned()
}

struct Started {
    state: String,
    nonce: String,
    challenge: String,
    cookie: String,
}

/// Follow the app to the provider; check what it asks for.
async fn start(t: &T) -> Started {
    let (s, _, resp) = req("GET", "/api/v1/auth/oidc/start")
        .origin(None)
        .send(t)
        .await;
    assert_eq!(s, 303);
    started(
        &location(&resp),
        cookie_named(&resp, "__Host-oidc").expect("pending cookie"),
    )
}

fn started(url: &str, cookie: String) -> Started {
    let url = openidconnect::url::Url::parse(url).unwrap();
    let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert!(url.path().ends_with("/authorize"));
    assert_eq!(
        (q["response_type"].as_str(), q["client_id"].as_str()),
        ("code", CLIENT)
    );
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(
        q["redirect_uri"],
        format!("{ORIGIN}/api/v1/auth/oidc/callback")
    );
    assert!(q["scope"].split(' ').any(|s| s == "openid"));
    Started {
        state: q["state"].clone(),
        nonce: q["nonce"].clone(),
        challenge: q["code_challenge"].clone(),
        cookie,
    }
}

fn claims(p: &Provider, s: &Started, extra: Value) -> Value {
    let now = jiff::Timestamp::now().as_second();
    let mut c = json!({"iss": p.issuer, "aud": CLIENT, "sub": "sub-1", "iat": now, "exp": now + 300, "nonce": s.nonce});
    c.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    c
}

/// The provider issues a code for `claims`; the browser comes back with it.
/// Returns where the app sends the browser, and the session cookie if any.
async fn finish(t: &T, p: &Provider, s: &Started, claims: Value) -> (String, Option<String>) {
    p.codes
        .lock()
        .unwrap()
        .insert("code-1".into(), (s.challenge.clone(), claims));
    let path = format!("/api/v1/auth/oidc/callback?code=code-1&state={}", s.state);
    let (st, _, resp) = req("GET", path)
        .origin(None)
        .cookie(&s.cookie)
        .send(t)
        .await;
    assert_eq!(st, 303);
    (location(&resp), cookie_named(&resp, "__Host-session"))
}

async fn me(t: &T, cookie: &str) -> Value {
    req("GET", "/api/v1/auth/me").cookie(cookie).send(t).await.1
}

async fn add_user(t: &T, admin: &str, name: &str, email: Option<&str>) {
    let (s, b, _) = req("POST", "/api/v1/users")
        .cookie(admin)
        .json(json!({"username": name, "display_name": name, "password": "another long password", "email": email}))
        .send(t)
        .await;
    assert_eq!(s, 201, "{b}");
}

#[tokio::test]
async fn hidden_until_configured() {
    let Some(t) = setup().await else { return };
    let (_, m, _) = req("GET", "/api/v1/auth/methods").send(&t).await;
    assert_eq!(
        (m["oidc"].clone(), m["password"].clone()),
        (Value::Null, json!(true))
    );
    let (s, _, _) = req("GET", "/api/v1/auth/oidc/start")
        .origin(None)
        .send(&t)
        .await;
    assert_eq!(s, 404);
}

#[tokio::test]
async fn first_sign_in_links_by_username_or_verified_email() {
    let p = Provider::start().await;
    let Some(t) = with_oidc(oidc_config(&p)).await else {
        return;
    };
    let (_, m, _) = req("GET", "/api/v1/auth/methods").send(&t).await;
    assert_eq!(m["oidc"], "Home sign-in");
    let admin = login(&t, "admin", ADMIN_PW).await;
    add_user(&t, &admin, "sam", Some("Sam@Example.org")).await;

    // An unverified email links nobody.
    let s = start(&t).await;
    let (to, cookie) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "sam-sub", "email": "sam@example.org", "email_verified": false}),
        ),
    )
    .await;
    assert_eq!((to.as_str(), cookie), ("/login?oidc_error=unknown", None));

    // A verified one does (case-insensitive), and the identity is remembered.
    let s = start(&t).await;
    let (to, cookie) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "sam-sub", "email": "sam@example.org", "email_verified": true}),
        ),
    )
    .await;
    assert_eq!(to, "/");
    assert_eq!(me(&t, &cookie.unwrap()).await["username"], "sam");
    let s = start(&t).await;
    let (_, cookie) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "sam-sub", "preferred_username": "someone-else"}),
        ),
    )
    .await;
    assert_eq!(
        me(&t, &cookie.unwrap()).await["username"],
        "sam",
        "linked by subject from now on"
    );

    // A matching username links; the admin group makes an admin.
    add_user(&t, &admin, "alex", None).await;
    let s = start(&t).await;
    let (_, cookie) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "alex-sub", "preferred_username": "Alex", "groups": ["parents", "x"]}),
        ),
    )
    .await;
    let alex = me(&t, &cookie.unwrap()).await;
    assert_eq!(
        (alex["username"].as_str(), alex["is_admin"].as_bool()),
        (Some("alex"), Some(true))
    );

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action || ':' || coalesce(details->>'method', details->>'how', details->>'via', '') FROM audit_log ORDER BY id",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    for a in [
        "login_failed:oidc",
        "oidc_linked:email",
        "login:oidc",
        "oidc_linked:username",
        "admin_granted:oidc_group",
    ] {
        assert!(actions.contains(&a.to_string()), "{a} in {actions:?}");
    }
}

#[tokio::test]
async fn state_nonce_pkce_and_signature_are_checked() {
    let p = Provider::start().await;
    let Some(t) = with_oidc(oidc_config(&p)).await else {
        return;
    };
    let ok = json!({"preferred_username": "admin"});

    // Wrong state.
    let s = start(&t).await;
    p.codes.lock().unwrap().insert(
        "code-1".into(),
        (s.challenge.clone(), claims(&p, &s, ok.clone())),
    );
    let (_, _, resp) = req("GET", "/api/v1/auth/oidc/callback?code=code-1&state=forged")
        .origin(None)
        .cookie(&s.cookie)
        .send(&t)
        .await;
    assert_eq!(location(&resp), "/login?oidc_error=expired");
    // The right state but no cookie (another browser).
    let s = start(&t).await;
    let (_, _, resp) = req(
        "GET",
        format!("/api/v1/auth/oidc/callback?code=code-1&state={}", s.state),
    )
    .origin(None)
    .send(&t)
    .await;
    assert_eq!(location(&resp), "/login?oidc_error=expired");
    // Used once: the same callback again is refused.
    let s = start(&t).await;
    assert_eq!(finish(&t, &p, &s, claims(&p, &s, ok.clone())).await.0, "/");
    assert_eq!(
        finish(&t, &p, &s, claims(&p, &s, ok.clone())).await.0,
        "/login?oidc_error=expired"
    );

    // The provider refuses the code when the PKCE verifier doesn't match the challenge.
    let s = start(&t).await;
    let other = Started {
        challenge: B64.encode(Sha256::digest(b"not the verifier")),
        ..s
    };
    assert_eq!(
        finish(&t, &p, &other, claims(&p, &other, ok.clone()))
            .await
            .0,
        "/login?oidc_error=rejected"
    );

    // ID tokens: wrong nonce, wrong audience, wrong issuer, expired, another key.
    let now = jiff::Timestamp::now().as_second();
    for bad in [
        json!({"nonce": "replayed"}),
        json!({"aud": "another-app"}),
        json!({"iss": "http://evil.test"}),
        json!({"exp": now - 60, "iat": now - 400}),
        json!({"_sign_with": "other key"}),
    ] {
        let s = start(&t).await;
        let mut c = claims(&p, &s, ok.clone());
        c.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let (to, cookie) = finish(&t, &p, &s, c).await;
        assert_eq!(
            (to.as_str(), cookie),
            ("/login?oidc_error=rejected", None),
            "{bad}"
        );
    }
    // The person cancelled at the provider.
    let s = start(&t).await;
    let (_, _, resp) = req(
        "GET",
        format!(
            "/api/v1/auth/oidc/callback?error=access_denied&state={}",
            s.state
        ),
    )
    .origin(None)
    .cookie(&s.cookie)
    .send(&t)
    .await;
    assert_eq!(location(&resp), "/login?oidc_error=cancelled");
}

#[tokio::test]
async fn auto_create_and_password_switch_off() {
    let p = Provider::start().await;
    let Some(t) = with_oidc(OidcConfig {
        auto_create_users: true,
        disable_password: true,
        ..oidc_config(&p)
    })
    .await
    else {
        return;
    };
    let (_, m, _) = req("GET", "/api/v1/auth/methods").send(&t).await;
    assert_eq!(m["password"], false);

    // An unknown identity gets an account with no password.
    let s = start(&t).await;
    let (to, cookie) = finish(&t, &p, &s, claims(&p, &s, json!({"sub": "new", "preferred_username": "Jo Smith!", "name": "Jo Smith", "email": "jo@example.org", "email_verified": true}))).await;
    assert_eq!(to, "/");
    let jo = me(&t, &cookie.clone().unwrap()).await;
    assert_eq!(
        (
            jo["username"].as_str(),
            jo["display_name"].as_str(),
            jo["is_admin"].as_bool()
        ),
        (Some("josmith"), Some("Jo Smith"), Some(false))
    );
    let hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'josmith'")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert!(hash.is_none());

    // Its only way in can't be unlinked.
    let (_, ids, _) = req("GET", "/api/v1/auth/oidc/identities")
        .cookie(&cookie.clone().unwrap())
        .send(&t)
        .await;
    let id = ids[0]["id"].as_str().unwrap();
    let (s, b, _) = req("DELETE", format!("/api/v1/auth/oidc/identities/{id}"))
        .cookie(&cookie.unwrap())
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (409, Some("last_sign_in_method"))
    );

    // Passwords are off, except the first admin's.
    let admin = login(&t, "admin", ADMIN_PW).await;
    add_user(&t, &admin, "sam", None).await;
    let (s, b, _) = req("POST", "/api/v1/auth/login")
        .json(json!({"username": "sam", "password": "another long password"}))
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (403, Some("password_disabled"))
    );
    // A wrong password still says wrong, not "disabled".
    let (s, _, _) = req("POST", "/api/v1/auth/login")
        .json(json!({"username": "sam", "password": "wrong password here"}))
        .send(&t)
        .await;
    assert_eq!(s, 401);
}

#[tokio::test]
async fn link_and_unlink_from_settings() {
    let p = Provider::start().await;
    let Some(t) = with_oidc(oidc_config(&p)).await else {
        return;
    };
    let admin = login(&t, "admin", ADMIN_PW).await;
    // Linking needs a session and the Origin check (it's a POST).
    let (s, _, _) = req("POST", "/api/v1/auth/oidc/link").send(&t).await;
    assert_eq!(s, 401);
    let (s, _, _) = req("POST", "/api/v1/auth/oidc/link")
        .cookie(&admin)
        .origin(None)
        .send(&t)
        .await;
    assert_eq!(s, 403);
    let (s, b, resp) = req("POST", "/api/v1/auth/oidc/link")
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 200, "{b}");
    let st = started(
        b["url"].as_str().unwrap(),
        cookie_named(&resp, "__Host-oidc").unwrap(),
    );
    let (to, cookie) = finish(
        &t,
        &p,
        &st,
        claims(
            &p,
            &st,
            json!({"sub": "admin-at-idp", "preferred_username": "someone"}),
        ),
    )
    .await;
    assert_eq!(
        (to.as_str(), cookie),
        ("/settings?oidc=linked#sign-in-with", None)
    );
    let (_, ids, _) = req("GET", "/api/v1/auth/oidc/identities")
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(ids.as_array().unwrap().len(), 1);
    assert_eq!(ids[0]["issuer"], p.issuer);

    // Now it signs in as admin.
    let s = start(&t).await;
    let (_, cookie) = finish(&t, &p, &s, claims(&p, &s, json!({"sub": "admin-at-idp"}))).await;
    assert_eq!(me(&t, &cookie.unwrap()).await["username"], "admin");

    // Someone else can't link the same identity.
    add_user(&t, &admin, "sam", None).await;
    let sam = login(&t, "sam", "another long password").await;
    let (_, b, resp) = req("POST", "/api/v1/auth/oidc/link")
        .cookie(&sam)
        .send(&t)
        .await;
    let st = started(
        b["url"].as_str().unwrap(),
        cookie_named(&resp, "__Host-oidc").unwrap(),
    );
    let (to, _) = finish(&t, &p, &st, claims(&p, &st, json!({"sub": "admin-at-idp"}))).await;
    assert_eq!(to, "/settings?oidc_error=taken#sign-in-with");

    // Admin has a password, so unlinking is fine; then it no longer signs in.
    let id = ids[0]["id"].as_str().unwrap();
    let (s, _, _) = req("DELETE", format!("/api/v1/auth/oidc/identities/{id}"))
        .cookie(&sam)
        .send(&t)
        .await;
    assert_eq!(s, 404, "not sam's identity");
    let (s, _, _) = req("DELETE", format!("/api/v1/auth/oidc/identities/{id}"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let s = start(&t).await;
    assert_eq!(
        finish(&t, &p, &s, claims(&p, &s, json!({"sub": "admin-at-idp"})))
            .await
            .0,
        "/login?oidc_error=unknown"
    );
}

#[tokio::test]
async fn an_unreachable_provider_only_affects_its_button() {
    let Some(t) = with_oidc(OidcConfig {
        issuer_url: "http://127.0.0.1:9".into(),
        ..oidc_config(&Provider::start().await)
    })
    .await
    else {
        return;
    };
    let (s, _, resp) = req("GET", "/api/v1/auth/oidc/start")
        .origin(None)
        .send(&t)
        .await;
    assert_eq!(
        (s, location(&resp).as_str()),
        (303, "/login?oidc_error=provider")
    );
    let admin = login(&t, "admin", ADMIN_PW).await;
    let (s, b, _) = req("POST", "/api/v1/auth/oidc/link")
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (503, Some("oidc_unavailable"))
    );
}

#[tokio::test]
async fn a_disabled_person_cant_sign_in_through_the_provider() {
    let p = Provider::start().await;
    let Some(t) = with_oidc(oidc_config(&p)).await else {
        return;
    };
    let admin = login(&t, "admin", ADMIN_PW).await;
    add_user(&t, &admin, "sam", None).await;
    let s = start(&t).await;
    let (to, _) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "sam-sub", "preferred_username": "sam"}),
        ),
    )
    .await;
    assert_eq!(to, "/");
    let (_, users, _) = req("GET", "/api/v1/users").cookie(&admin).send(&t).await;
    let sam = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "sam")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (st, _, _) = req("PATCH", format!("/api/v1/users/{sam}"))
        .cookie(&admin)
        .json(json!({"disabled": true}))
        .send(&t)
        .await;
    assert_eq!(st, 200);
    let s = start(&t).await;
    let (to, cookie) = finish(
        &t,
        &p,
        &s,
        claims(
            &p,
            &s,
            json!({"sub": "sam-sub", "preferred_username": "sam"}),
        ),
    )
    .await;
    assert_eq!((to.as_str(), cookie), ("/login?oidc_error=disabled", None));
}
