//! Iteration 13: passkeys, against a small software authenticator (P-256,
//! "none" attestation) that answers the server's options as a browser would.

mod common;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use common::*;
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_cbor_2::Value as Cbor;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Authenticator {
    key: SigningKey,
    cred_id: Vec<u8>,
    user_handle: Vec<u8>,
    count: u32,
    origin: String,
}

const UP: u8 = 0x01;
const UV: u8 = 0x04;
const BE: u8 = 0x08;
const BS: u8 = 0x10;
const AT: u8 = 0x40;

fn b64(s: &str) -> Vec<u8> {
    B64.decode(s.trim_end_matches('=')).expect("base64url")
}

fn client_data(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
    serde_json::to_vec(
        &json!({"type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false}),
    )
    .unwrap()
}

fn cbor(v: &Cbor) -> Vec<u8> {
    serde_cbor_2::to_vec(v).unwrap()
}

impl Authenticator {
    fn new(seed: u8) -> Self {
        Self {
            key: SigningKey::from_slice(&[seed; 32]).unwrap(),
            cred_id: vec![seed; 32],
            user_handle: vec![],
            count: 0,
            origin: ORIGIN.into(),
        }
    }

    fn rp_hash(opts: &Value, path: &str) -> Vec<u8> {
        Sha256::digest(
            opts.pointer(path)
                .and_then(Value::as_str)
                .unwrap()
                .as_bytes(),
        )
        .to_vec()
    }

    /// `navigator.credentials.create` with the server's options.
    fn create(&mut self, opts: &Value) -> Value {
        let pk = &opts["publicKey"];
        assert_eq!(pk["authenticatorSelection"]["residentKey"], "required");
        assert_eq!(pk["authenticatorSelection"]["userVerification"], "required");
        self.user_handle = b64(pk["user"]["id"].as_str().unwrap());
        let point = self.key.verifying_key().to_sec1_point(false);
        let (x, y) = (point.x().unwrap().to_vec(), point.y().unwrap().to_vec());
        let cose = Cbor::Map(
            [
                (Cbor::Integer(1), Cbor::Integer(2)),
                (Cbor::Integer(3), Cbor::Integer(-7)),
                (Cbor::Integer(-1), Cbor::Integer(1)),
                (Cbor::Integer(-2), Cbor::Bytes(x)),
                (Cbor::Integer(-3), Cbor::Bytes(y)),
            ]
            .into_iter()
            .collect(),
        );
        let mut auth = Self::rp_hash(opts, "/publicKey/rp/id");
        auth.push(UP | UV | BE | BS | AT);
        auth.extend(self.count.to_be_bytes());
        auth.extend([0u8; 16]);
        auth.extend((self.cred_id.len() as u16).to_be_bytes());
        auth.extend(&self.cred_id);
        auth.extend(cbor(&cose));
        let att = Cbor::Map(
            [
                (Cbor::Text("fmt".into()), Cbor::Text("none".into())),
                (Cbor::Text("attStmt".into()), Cbor::Map(Default::default())),
                (Cbor::Text("authData".into()), Cbor::Bytes(auth)),
            ]
            .into_iter()
            .collect(),
        );
        let cd = client_data(
            "webauthn.create",
            pk["challenge"].as_str().unwrap(),
            &self.origin,
        );
        json!({
            "id": B64.encode(&self.cred_id), "rawId": B64.encode(&self.cred_id), "type": "public-key",
            "response": {"attestationObject": B64.encode(cbor(&att)), "clientDataJSON": B64.encode(cd)},
            "extensions": {}
        })
    }

    /// `navigator.credentials.get` with the server's options, signed by `key`.
    fn get_with(&mut self, opts: &Value, key: &SigningKey) -> Value {
        let pk = &opts["publicKey"];
        assert_eq!(
            pk["allowCredentials"],
            json!([]),
            "discoverable: no list of keys"
        );
        self.count += 1;
        let mut auth = Self::rp_hash(opts, "/publicKey/rpId");
        auth.push(UP | UV | BE | BS);
        auth.extend(self.count.to_be_bytes());
        let cd = client_data(
            "webauthn.get",
            pk["challenge"].as_str().unwrap(),
            &self.origin,
        );
        let mut signed = auth.clone();
        signed.extend(Sha256::digest(&cd));
        let sig: Signature = key.sign(&signed);
        json!({
            "id": B64.encode(&self.cred_id), "rawId": B64.encode(&self.cred_id), "type": "public-key",
            "response": {
                "authenticatorData": B64.encode(&auth), "clientDataJSON": B64.encode(&cd),
                "signature": B64.encode(sig.to_der().as_bytes()), "userHandle": B64.encode(&self.user_handle)
            },
            "extensions": {}
        })
    }

    fn get(&mut self, opts: &Value) -> Value {
        let key = self.key.clone();
        self.get_with(opts, &key)
    }
}

async fn register(t: &T, cookie: &str, a: &mut Authenticator, name: &str) -> (u16, Value) {
    let (s, ch, _) = req("POST", "/api/v1/auth/passkeys/register/start")
        .cookie(cookie)
        .json(json!({"name": name}))
        .send(t)
        .await;
    assert_eq!(s, 200, "{ch}");
    let cred = a.create(&ch["options"]);
    let (s, b, _) = req("POST", "/api/v1/auth/passkeys/register/finish")
        .cookie(cookie)
        .json(json!({"challenge_id": ch["challenge_id"], "credential": cred}))
        .send(t)
        .await;
    (s, b)
}

async fn start_login(t: &T) -> Value {
    let (s, ch, _) = req("POST", "/api/v1/auth/passkeys/login/start")
        .send(t)
        .await;
    assert_eq!(s, 200, "{ch}");
    ch
}

async fn finish_login(t: &T, ch: &Value, cred: Value) -> (u16, Value, Option<String>) {
    let (s, b, resp) = req("POST", "/api/v1/auth/passkeys/login/finish")
        .json(json!({"challenge_id": ch["challenge_id"], "credential": cred}))
        .send(t)
        .await;
    let cookie = (s == 200).then(|| session_cookie(&resp));
    (s, b, cookie)
}

#[tokio::test]
async fn register_then_sign_in_with_a_passkey() {
    let Some(t) = setup().await else { return };
    let (s, m, _) = req("GET", "/api/v1/auth/methods").send(&t).await;
    assert_eq!(
        (s, m),
        (
            200,
            json!({"password": true, "passkeys": true, "oidc": null})
        )
    );
    let admin = login(&t, "admin", ADMIN_PW).await;

    // Signed-in only, and a name is needed.
    let (s, _, _) = req("POST", "/api/v1/auth/passkeys/register/start")
        .json(json!({"name": "x"}))
        .send(&t)
        .await;
    assert_eq!(s, 401);
    let (s, b, _) = req("POST", "/api/v1/auth/passkeys/register/start")
        .cookie(&admin)
        .json(json!({"name": "  "}))
        .send(&t)
        .await;
    assert_eq!(
        (s, b["error"]["details"]["fields"]["name"].is_string()),
        (422, true)
    );

    let mut phone = Authenticator::new(7);
    let (s, info) = register(&t, &admin, &mut phone, " Sam's phone ").await;
    assert_eq!(s, 201, "{info}");
    assert_eq!(info["name"], "Sam's phone");
    assert!(info["last_used_at"].is_null());
    assert_eq!(
        phone.user_handle.len(),
        16,
        "the user handle is the user's id"
    );

    // The same authenticator again: excluded in the options, refused if it answers anyway.
    let (s, ch, _) = req("POST", "/api/v1/auth/passkeys/register/start")
        .cookie(&admin)
        .json(json!({"name": "again"}))
        .send(&t)
        .await;
    assert_eq!(s, 200);
    assert_eq!(
        ch["options"]["publicKey"]["excludeCredentials"][0]["id"]
            .as_str()
            .map(b64),
        Some(phone.cred_id.clone())
    );
    let (s, b) = register(&t, &admin, &mut phone, "again").await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (409, Some("passkey_exists"))
    );

    // Sign in with no name or password.
    let ch = start_login(&t).await;
    let (s, user, cookie) = finish_login(&t, &ch, phone.get(&ch["options"])).await;
    assert_eq!(
        (s, user["username"].as_str()),
        (200, Some("admin")),
        "{user}"
    );
    let (s, me, _) = req("GET", "/api/v1/auth/me")
        .cookie(&cookie.unwrap())
        .send(&t)
        .await;
    assert_eq!((s, me["username"].as_str()), (200, Some("admin")));
    let (_, list, _) = req("GET", "/api/v1/auth/passkeys")
        .cookie(&admin)
        .send(&t)
        .await;
    assert!(list[0]["last_used_at"].is_string());
    let count: i64 = sqlx::query_scalar("SELECT (passkey->'cred'->>'counter')::int8 FROM passkeys")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "the sign count is saved");

    // A challenge answers once.
    let (s, b, _) = finish_login(&t, &ch, phone.get(&ch["options"])).await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (401, Some("passkey_failed"))
    );

    // A second sign-in works and the counter moves on.
    let ch = start_login(&t).await;
    assert_eq!(
        finish_login(&t, &ch, phone.get(&ch["options"])).await.0,
        200
    );

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action || coalesce(':' || (details->>'method'), '') FROM audit_log ORDER BY id",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    for a in [
        "login:password",
        "passkey_added",
        "login:passkey",
        "login_failed:passkey",
    ] {
        assert!(actions.contains(&a.to_string()), "{a} in {actions:?}");
    }
}

#[tokio::test]
async fn forged_and_removed_passkeys_are_refused() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let mut phone = Authenticator::new(9);
    let (s, info) = register(&t, &admin, &mut phone, "Phone").await;
    assert_eq!(s, 201);

    // Signed by a different key.
    let ch = start_login(&t).await;
    let other = SigningKey::from_slice(&[3; 32]).unwrap();
    assert_eq!(
        finish_login(&t, &ch, phone.get_with(&ch["options"], &other))
            .await
            .0,
        401
    );
    // From another site.
    phone.origin = "https://evil.test".into();
    let ch = start_login(&t).await;
    assert_eq!(
        finish_login(&t, &ch, phone.get(&ch["options"])).await.0,
        401
    );
    phone.origin = ORIGIN.into();
    // An answer for a made-up challenge.
    let ch = start_login(&t).await;
    let fake = json!({"challenge_id": uuid::Uuid::new_v4(), "options": ch["options"].clone()});
    assert_eq!(
        finish_login(&t, &fake, phone.get(&ch["options"])).await.0,
        401
    );
    // Someone else's registration challenge can't be finished by another user.
    let (s, _, _) = req("POST", "/api/v1/users")
        .cookie(&admin)
        .json(
            json!({"username": "sam", "display_name": "Sam", "password": "another long password"}),
        )
        .send(&t)
        .await;
    assert_eq!(s, 201);
    let sam = login(&t, "sam", "another long password").await;
    let (_, ch, _) = req("POST", "/api/v1/auth/passkeys/register/start")
        .cookie(&admin)
        .json(json!({"name": "x"}))
        .send(&t)
        .await;
    let mut key2 = Authenticator::new(11);
    let (s, _, _) = req("POST", "/api/v1/auth/passkeys/register/finish")
        .cookie(&sam)
        .json(
            json!({"challenge_id": ch["challenge_id"], "credential": key2.create(&ch["options"])}),
        )
        .send(&t)
        .await;
    assert_eq!(s, 401);

    // Only the owner removes it; then it no longer signs in.
    let id = info["id"].as_str().unwrap();
    let (s, _, _) = req("DELETE", format!("/api/v1/auth/passkeys/{id}"))
        .cookie(&sam)
        .send(&t)
        .await;
    assert_eq!(s, 404);
    let (_, sams, _) = req("GET", "/api/v1/auth/passkeys")
        .cookie(&sam)
        .send(&t)
        .await;
    assert_eq!(sams, json!([]));
    let (s, _, _) = req("DELETE", format!("/api/v1/auth/passkeys/{id}"))
        .cookie(&admin)
        .send(&t)
        .await;
    assert_eq!(s, 204);
    let ch = start_login(&t).await;
    assert_eq!(
        finish_login(&t, &ch, phone.get(&ch["options"])).await.0,
        401
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'login_failed' AND details->>'method' = 'passkey'")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(n, 4);
}

#[tokio::test]
async fn passkeys_are_off_when_the_origin_cannot_be_a_relying_party() {
    let Some(t) = setup().await else { return };
    let mut config = baby_tracker::config::Config::for_tests("not a url");
    config.static_dir = std::env::temp_dir();
    let state = baby_tracker::AppState::new(t.pool.clone(), config);
    assert!(state.passkeys.is_none());
}

#[tokio::test]
async fn a_disabled_persons_passkey_is_refused() {
    let Some(t) = setup().await else { return };
    let admin = login(&t, "admin", ADMIN_PW).await;
    let (s, v, _) = req("POST", "/api/v1/users")
        .cookie(&admin)
        .json(json!({"username": "carol", "display_name": "Carol", "password": "carol long password"}))
        .send(&t)
        .await;
    assert_eq!(s, 201, "{v}");
    let carol = login(&t, "carol", "carol long password").await;
    let mut phone = Authenticator::new(11);
    let (s, info) = register(&t, &carol, &mut phone, "phone").await;
    assert_eq!(s, 201, "{info}");
    let (s, _, _) = req(
        "PATCH",
        format!("/api/v1/users/{}", v["id"].as_str().unwrap()),
    )
    .cookie(&admin)
    .json(json!({"disabled": true}))
    .send(&t)
    .await;
    assert_eq!(s, 200);
    let ch = start_login(&t).await;
    let (s, b, _) = finish_login(&t, &ch, phone.get(&ch["options"])).await;
    assert_eq!(
        (s, b["error"]["code"].as_str()),
        (401, Some("passkey_failed")),
        "{b}"
    );
}
