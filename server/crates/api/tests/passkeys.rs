//! SRV-031: passkeys, end to end through the router, with a software authenticator standing in for
//! a phone and its browser.
//!
//! The authenticator is written here from the WebAuthn and CTAP2 specs, with a P-256 key, rather
//! than taken from a library, for two reasons: it can say any origin and sign for any relying party,
//! as a hostile page would; and the libraries that offer one switch on `serde_json`'s
//! `preserve_order` for the whole workspace's tests, which reorders the API's own JSON.

mod common;

use axum::http::{HeaderMap, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use common::{App, OWNER_PASSWORD, assert_problem, token};
use mp_config::Layers;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SITE: &str = "https://media.example.com";

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(value: &Value) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(value.as_str().unwrap()).unwrap()
}

/// A CBOR byte string's header, for lengths up to 65535.
fn cbor_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    match bytes.len() {
        n if n < 24 => out.push(0x40 | n as u8),
        n if n < 256 => out.extend([0x58, n as u8]),
        n => out.extend([0x59, (n >> 8) as u8, n as u8]),
    }
    out.extend_from_slice(bytes);
}

/// A phone holding one passkey, in a browser at `origin`. It finds its person present and,
/// unless told otherwise, verified, as a face check would, and keeps a signature counter so the clone check has something
/// to check (synced passkeys send zero, which proves nothing).
struct Phone {
    origin: String,
    key: SigningKey,
    credential_id: [u8; 16],
    user_handle: Vec<u8>,
    counter: u32,
    /// Whether it checks who is holding it.
    verifies: bool,
    /// Whether the page asking is in another site's frame.
    in_a_frame: bool,
}

impl Phone {
    fn at(origin: &str) -> Self {
        let key = loop {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).unwrap();
            if let Ok(key) = SigningKey::from_bytes(&seed.into()) {
                break key;
            }
        };
        let mut credential_id = [0u8; 16];
        getrandom::fill(&mut credential_id).unwrap();
        Phone {
            origin: origin.to_string(),
            key,
            credential_id,
            user_handle: Vec::new(),
            counter: 0,
            verifies: true,
            in_a_frame: false,
        }
    }

    fn client_data(&self, kind: &str, options: &Value) -> Vec<u8> {
        json!({
            "type": kind,
            "challenge": options["challenge"],
            "origin": self.origin,
            "crossOrigin": self.in_a_frame,
        })
        .to_string()
        .into_bytes()
    }

    /// Authenticator data: the relying party ID's hash, flags, the counter, and anything after.
    fn authenticator_data(&self, rp_id: &str, flags: u8, after: &[u8]) -> Vec<u8> {
        let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
        data.push(flags);
        data.extend(self.counter.to_be_bytes());
        data.extend_from_slice(after);
        data
    }

    /// What `navigator.credentials.create()` then `toJSON()` would give, with no attestation.
    fn create(&mut self, options: &Value) -> Value {
        self.user_handle = unb64(&options["user"]["id"]);
        let point = self.key.verifying_key().to_sec1_point(false);
        // The public key as COSE: EC2, ES256, P-256, x, y.
        let mut cose = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
        cbor_bytes(&mut cose, point.x().unwrap());
        cose.push(0x22);
        cbor_bytes(&mut cose, point.y().unwrap());
        let mut attested = vec![0u8; 16]; // AAGUID
        attested.extend((self.credential_id.len() as u16).to_be_bytes());
        attested.extend(self.credential_id);
        attested.extend(cose);
        // User present, user verified, attested credential data.
        let rp_id = options["rp"]["id"].as_str().unwrap();
        let auth_data = self.authenticator_data(rp_id, 0x01 | 0x04 | 0x40, &attested);
        let mut attestation = vec![0xa3, 0x63];
        attestation.extend(b"fmt");
        attestation.push(0x64);
        attestation.extend(b"none");
        attestation.push(0x67);
        attestation.extend(b"attStmt");
        attestation.push(0xa0);
        attestation.push(0x68);
        attestation.extend(b"authData");
        cbor_bytes(&mut attestation, &auth_data);
        json!({
            "id": b64(&self.credential_id),
            "rawId": b64(&self.credential_id),
            "type": "public-key",
            "response": {
                "clientDataJSON": b64(&self.client_data("webauthn.create", options)),
                "attestationObject": b64(&attestation),
                "transports": ["internal", "hybrid"],
            },
            "authenticatorAttachment": "platform",
            "clientExtensionResults": {},
        })
    }

    /// What `navigator.credentials.get()` then `toJSON()` would give. The counter goes up first.
    fn get(&mut self, options: &Value) -> Value {
        self.counter += 1;
        let rp_id = options["rpId"].as_str().unwrap();
        let flags = if self.verifies { 0x01 | 0x04 } else { 0x01 };
        let auth_data = self.authenticator_data(rp_id, flags, &[]);
        let client_data = self.client_data("webauthn.get", options);
        let mut signed = auth_data.clone();
        signed.extend(Sha256::digest(&client_data));
        let signature: Signature = self.key.sign(&signed);
        json!({
            "id": b64(&self.credential_id),
            "rawId": b64(&self.credential_id),
            "type": "public-key",
            "response": {
                "clientDataJSON": b64(&client_data),
                "authenticatorData": b64(&auth_data),
                "signature": b64(signature.to_der().as_bytes()),
                "userHandle": b64(&self.user_handle),
            },
            "authenticatorAttachment": "platform",
            "clientExtensionResults": {},
        })
    }

    /// Sets the passkey's counter, as a copy of it made earlier would have it. The next sign-in
    /// sends one more than this.
    fn set_counter(&mut self, counter: u32) {
        self.counter = counter;
    }
}

fn served_at(url: &str, more: &str) -> Layers {
    Layers::default()
        .with_file_text(&format!("[server]\npublic_url = \"{url}\"\n{more}"))
        .unwrap()
}

async fn app_at(url: &str) -> App {
    common::claimed(served_at(url, "")).await
}

fn owner(app: &App) -> String {
    token(app.owner.as_ref().unwrap()).to_string()
}

async fn begin_registration(app: &App, bearer: &str) -> Value {
    let (status, _, begun) = app
        .send(
            "POST",
            "/api/v1/auth/passkeys/begin-registration",
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{begun}");
    begun
}

async fn finish_registration(
    app: &App,
    bearer: &str,
    begun: &Value,
    credential: &Value,
) -> (StatusCode, HeaderMap, Value) {
    app.send(
        "POST",
        "/api/v1/auth/passkeys/finish-registration",
        Some(json!({
            "ceremony_id": begun["ceremony_id"],
            "name": "Sam's phone",
            "credential": credential,
        })),
        Some(bearer),
    )
    .await
}

/// Adds the phone's passkey to the account behind `bearer`. Returns the stored passkey.
async fn register(app: &App, bearer: &str, phone: &mut Phone) -> Value {
    let begun = begin_registration(app, bearer).await;
    let credential = phone.create(&begun["public_key"]);
    let (status, _, added) = finish_registration(app, bearer, &begun, &credential).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    added
}

async fn begin_sign_in(app: &App, username: Option<&str>, address: Option<&str>) -> Value {
    let body = match username {
        Some(name) => json!({"username": name}),
        None => json!({}),
    };
    let (status, _, begun) = app
        .request(App::build(
            "POST",
            "/api/v1/auth/passkey/begin",
            Some(body),
            None,
            address,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{begun}");
    begun
}

async fn finish_sign_in(
    app: &App,
    ceremony_id: &Value,
    credential: &Value,
    address: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
    app.request(App::build(
        "POST",
        "/api/v1/auth/passkey/finish",
        Some(json!({
            "ceremony_id": ceremony_id,
            "credential": credential,
            "device_name": "Laptop",
            "platform": "web",
        })),
        None,
        address,
    ))
    .await
}

/// Signs in with the phone, with no username. Returns the answer.
async fn sign_in(app: &App, phone: &mut Phone) -> (StatusCode, HeaderMap, Value) {
    let begun = begin_sign_in(app, None, None).await;
    let credential = phone.get(&begun["public_key"]);
    finish_sign_in(app, &begun["ceremony_id"], &credential, None).await
}

async fn audit_actions(app: &App) -> Vec<(String, Option<String>, String)> {
    app.db
        .audit_page(None, 200)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.action, row.target_id, row.detail_json))
        .collect()
}

fn refused_because(headers: &HeaderMap, body: &Value, reason: &str) {
    assert_problem(
        headers,
        body,
        StatusCode::BAD_REQUEST,
        "AUTH.PASSKEY_REJECTED",
    );
    let detail = body["detail"].as_str().unwrap();
    assert!(detail.contains(reason), "{detail}");
}

#[tokio::test]
async fn a_passkey_is_added_and_signs_in_with_no_username_giving_the_same_tokens_as_a_password() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);

    let begun = begin_registration(&app, &bearer).await;
    assert_eq!(begun["expires_in_secs"], 120);
    assert_eq!(begun["public_key"]["rp"]["id"], "media.example.com");
    assert_eq!(begun["public_key"]["user"]["name"], "owner");
    assert_eq!(
        begun["public_key"]["authenticatorSelection"]["residentKey"], "required",
        "a passkey the browser can find by itself, for sign-in with no username"
    );
    assert_eq!(
        begun["public_key"]["authenticatorSelection"]["userVerification"],
        "required"
    );
    let credential = phone.create(&begun["public_key"]);
    let (status, _, added) = finish_registration(&app, &bearer, &begun, &credential).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert!(added["id"].as_str().unwrap().starts_with("pky_"));
    assert_eq!(added["name"], "Sam's phone");
    assert!(added.get("last_used_at").is_none());

    let (status, _, list) = app
        .send("GET", "/api/v1/auth/passkeys", None, Some(&bearer))
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["is_available"], true);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);

    // A second registration doesn't offer to make one on the same phone again.
    let again = begin_registration(&app, &bearer).await;
    assert_eq!(
        again["public_key"]["excludeCredentials"][0]["id"],
        credential["id"]
    );

    let begun = begin_sign_in(&app, None, None).await;
    assert_eq!(begun["public_key"]["rpId"], "media.example.com");
    assert_eq!(
        begun["public_key"]["allowCredentials"],
        json!([]),
        "any of this server's passkeys may answer"
    );
    let answer = phone.get(&begun["public_key"]);
    let (status, _, tokens) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    for field in [
        "access_token",
        "refresh_token",
        "device_id",
        "profile_id",
        "access_expires_in_secs",
    ] {
        assert!(tokens.get(field).is_some(), "{field}: {tokens}");
    }
    assert!(tokens.get("shared_computer").is_none());
    let (status, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&tokens)))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let principal = app.principal(&tokens).await;
    assert_eq!(
        principal.user_id,
        app.principal(app.owner.as_ref().unwrap()).await.user_id
    );
    assert!(
        principal.fresh_auth_at_ms.is_some(),
        "a passkey sign-in counts as a fresh check"
    );
    assert_eq!(session["device_access"], "full");

    let (_, _, list) = app
        .send("GET", "/api/v1/auth/passkeys", None, Some(&bearer))
        .await;
    assert!(list["items"][0]["last_used_at"].is_string(), "{list}");

    let actions = audit_actions(&app).await;
    let added_id = added["id"].as_str().unwrap();
    for action in ["passkey.registered", "auth.passkey_signed_in"] {
        assert!(
            actions
                .iter()
                .any(|(a, target, _)| a == action && target.as_deref() == Some(added_id)),
            "{action}: {actions:?}"
        );
    }
}

#[tokio::test]
async fn a_username_sign_in_offers_only_that_accounts_passkeys_and_hides_which_names_exist() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    register(&app, &bearer, &mut phone).await;
    let credential_id = {
        let begun = begin_registration(&app, &bearer).await;
        begun["public_key"]["excludeCredentials"][0]["id"].clone()
    };

    let begun = begin_sign_in(&app, Some(" Owner "), None).await;
    let allowed = begun["public_key"]["allowCredentials"].as_array().unwrap();
    assert_eq!(allowed.len(), 1);
    assert_eq!(allowed[0]["id"], credential_id);
    let answer = phone.get(&begun["public_key"]);
    let (status, _, tokens) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");

    // An unknown name gets one made-up passkey, the same each time, shaped like a real one.
    let first = begin_sign_in(&app, Some("nobody"), None).await;
    let second = begin_sign_in(&app, Some("nobody"), None).await;
    let made_up = &first["public_key"]["allowCredentials"];
    assert_eq!(made_up.as_array().unwrap().len(), 1);
    assert_eq!(made_up, &second["public_key"]["allowCredentials"]);
    assert_ne!(made_up[0]["id"], credential_id);
    let keys = |v: &Value| {
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&made_up[0]), keys(&allowed[0]));
    assert_eq!(
        keys(&first["public_key"]),
        keys(&begun["public_key"]),
        "the options look the same either way"
    );
}

#[tokio::test]
async fn a_finished_ceremony_cant_be_used_again_and_an_old_answer_fails_a_new_one() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);

    // Registration.
    let begun = begin_registration(&app, &bearer).await;
    let credential = phone.create(&begun["public_key"]);
    let (status, _, _) = finish_registration(&app, &bearer, &begun, &credential).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, headers, body) = finish_registration(&app, &bearer, &begun, &credential).await;
    assert_problem(&headers, &body, status, "AUTH.PASSKEY_CEREMONY_UNKNOWN");
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Sign-in: the same finish twice, then the old answer against a new ceremony.
    let begun = begin_sign_in(&app, None, None).await;
    let answer = phone.get(&begun["public_key"]);
    let (status, _, _) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "AUTH.PASSKEY_CEREMONY_UNKNOWN");
    let fresh = begin_sign_in(&app, None, None).await;
    let (_, headers, body) = finish_sign_in(&app, &fresh["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "challenge_mismatch");
    assert_eq!(
        app.auth.pending_passkey_ceremonies(),
        0,
        "every finish used its ceremony up"
    );
}

#[tokio::test]
async fn a_ceremony_is_finished_only_by_whoever_began_it() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);

    // A registration begun on one device can't be finished by another of the same account.
    let begun = begin_registration(&app, &bearer).await;
    let credential = phone.create(&begun["public_key"]);
    let (status, _, other) = app
        .send(
            "POST",
            "/api/v1/auth/password",
            Some(json!({
                "username": "owner",
                "password": OWNER_PASSWORD,
                "device_name": "Tablet",
                "platform": "ios",
            })),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) =
        finish_registration(&app, token(&other), &begun, &credential).await;
    assert_problem(&headers, &body, status, "AUTH.PASSKEY_CEREMONY_UNKNOWN");
    assert!(
        app.db
            .passkeys_of(&app.principal(&other).await.user_id)
            .await
            .unwrap()
            .is_empty()
    );

    // A sign-in begun from one address can't be finished from another.
    let mut phone = Phone::at(SITE);
    register(&app, &bearer, &mut phone).await;
    let begun = begin_sign_in(&app, None, Some("192.0.2.1")).await;
    let answer = phone.get(&begun["public_key"]);
    let (status, headers, body) =
        finish_sign_in(&app, &begun["ceremony_id"], &answer, Some("198.51.100.7")).await;
    assert_problem(&headers, &body, status, "AUTH.PASSKEY_CEREMONY_UNKNOWN");

    // An IPv6 address counts as its /64, as every limit does, so a phone that changes address within
    // its network still finishes.
    let begun = begin_sign_in(&app, None, Some("2001:db8::1")).await;
    let answer = phone.get(&begun["public_key"]);
    let (status, _, body) =
        finish_sign_in(&app, &begun["ceremony_id"], &answer, Some("2001:db8::99")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn an_answer_from_another_origin_is_refused() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);

    // A page on a subdomain may use this relying party ID as far as the browser goes, but the
    // server takes only its own origin.
    let mut elsewhere = Phone::at("https://evil.media.example.com");
    let begun = begin_registration(&app, &bearer).await;
    let credential = elsewhere.create(&begun["public_key"]);
    let (_, headers, body) = finish_registration(&app, &bearer, &begun, &credential).await;
    refused_because(&headers, &body, "origin_mismatch");

    let mut phone = Phone::at(SITE);
    let added = register(&app, &bearer, &mut phone).await;
    phone.origin = "https://evil.media.example.com".into();
    let (_, headers, body) = sign_in(&app, &mut phone).await;
    refused_because(&headers, &body, "origin_mismatch");
    let actions = audit_actions(&app).await;
    assert!(
        actions
            .iter()
            .any(|(a, target, detail)| a == "auth.passkey_refused"
                && target.as_deref() == added["id"].as_str()
                && detail.contains("origin_mismatch")),
        "{actions:?}"
    );

    // A port is part of the origin.
    phone.origin = "https://media.example.com:8443".into();
    let (_, headers, body) = sign_in(&app, &mut phone).await;
    refused_because(&headers, &body, "origin_mismatch");
}

#[tokio::test]
async fn a_passkey_for_another_relying_party_is_refused() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);

    // The page asks for a passkey for the parent domain, which a browser on this origin allows.
    let begun = begin_registration(&app, &bearer).await;
    let mut options = begun["public_key"].clone();
    options["rp"]["id"] = json!("example.com");
    let credential = phone.create(&options);
    let (_, headers, body) = finish_registration(&app, &bearer, &begun, &credential).await;
    refused_because(&headers, &body, "rp_id_mismatch");

    let mut phone = Phone::at(SITE);
    register(&app, &bearer, &mut phone).await;
    let begun = begin_sign_in(&app, None, None).await;
    let mut options = begun["public_key"].clone();
    options["rpId"] = json!("example.com");
    let answer = phone.get(&options);
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "rp_id_mismatch");
}

#[tokio::test]
async fn a_counter_that_goes_backwards_is_refused_as_a_possible_copy_and_audited() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    let added = register(&app, &bearer, &mut phone).await;
    for _ in 0..3 {
        let (status, _, body) = sign_in(&app, &mut phone).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    // A copy taken after the first sign-in.
    phone.set_counter(1);
    let (_, headers, body) = sign_in(&app, &mut phone).await;
    refused_because(&headers, &body, "signature_counter");
    let actions = audit_actions(&app).await;
    assert!(
        actions
            .iter()
            .any(|(a, target, detail)| a == "auth.passkey_refused"
                && target.as_deref() == added["id"].as_str()
                && detail.contains("signature_counter")),
        "{actions:?}"
    );
    // The same value again isn't enough either: it must go up.
    phone.set_counter(2);
    let (_, headers, body) = sign_in(&app, &mut phone).await;
    refused_because(&headers, &body, "signature_counter");
    // The real phone, ahead of the copy, still works.
    phone.set_counter(10);
    let (status, _, body) = sign_in(&app, &mut phone).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn the_last_way_to_sign_in_cant_be_removed() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    let mut tablet = Phone::at(SITE);
    let first = register(&app, &bearer, &mut phone).await;
    let second = register(&app, &bearer, &mut tablet).await;
    let remove = |id: &Value| {
        let uri = format!("/api/v1/auth/passkeys/{}", id.as_str().unwrap());
        let bearer = bearer.clone();
        let app = &app;
        async move { app.send("DELETE", &uri, None, Some(&bearer)).await }
    };

    // With a password, every passkey may go.
    let (status, _, body) = remove(&first["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let first = register(&app, &bearer, &mut Phone::at(SITE)).await;

    // Without one, one passkey has to stay.
    let user_id = app.principal(app.owner.as_ref().unwrap()).await.user_id;
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(&user_id)
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, _, body) = remove(&second["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, headers, body) = remove(&first["id"]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_problem(&headers, &body, status, "AUTH.LAST_SIGN_IN_METHOD");
    assert_eq!(app.db.passkeys_of(&user_id).await.unwrap().len(), 1);

    // Someone else's passkey, or one that doesn't exist, isn't there.
    let (status, _, _) = remove(&json!("pky_nothing")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (member, _) = app.user("sam", "member").await;
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/auth/passkeys/{}", first["id"].as_str().unwrap()),
            None,
            Some(token(&member)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let actions = audit_actions(&app).await;
    assert_eq!(
        actions
            .iter()
            .filter(|(a, _, _)| a == "passkey.removed")
            .count(),
        2,
        "{actions:?}"
    );
}

#[tokio::test]
async fn passkeys_are_off_without_a_secure_named_origin_and_say_why() {
    for (url, why) in [
        (None, "server.public_url"),
        (Some("http://192.168.1.20:8096"), "IP address"),
        (Some("https://192.168.1.20"), "IP address"),
        (Some("http://media.example.com"), "HTTPS"),
    ] {
        let app = match url {
            Some(url) => app_at(url).await,
            None => common::claimed(Layers::default()).await,
        };
        let bearer = owner(&app);
        let (status, _, discovery) = app.send("GET", "/.well-known/server", None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            discovery["auth_methods"],
            json!(["password", "device_code"])
        );
        for (method, uri, body, bearer) in [
            ("POST", "/api/v1/auth/passkey/begin", Some(json!({})), None),
            (
                "POST",
                "/api/v1/auth/passkey/finish",
                Some(json!({
                    "ceremony_id": "x",
                    "credential": {},
                    "device_name": "a",
                    "platform": "b",
                })),
                None,
            ),
            (
                "POST",
                "/api/v1/auth/passkeys/begin-registration",
                None,
                Some(bearer.as_str()),
            ),
        ] {
            let (status, headers, body) = app.send(method, uri, body, bearer).await;
            assert_eq!(status, StatusCode::CONFLICT, "{url:?} {uri}");
            assert_problem(&headers, &body, status, "AUTH.PASSKEYS_UNAVAILABLE");
            let detail = body["detail"].as_str().unwrap();
            assert!(detail.contains(why), "{url:?}: {detail}");
        }
        let (status, _, list) = app
            .send("GET", "/api/v1/auth/passkeys", None, Some(&bearer))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list["is_available"], false);
    }

    let app = app_at(SITE).await;
    let (_, _, discovery) = app.send("GET", "/.well-known/server", None, None).await;
    assert_eq!(
        discovery["auth_methods"],
        json!(["password", "device_code", "passkey"])
    );
}

#[tokio::test]
async fn a_passkey_works_over_plain_http_on_localhost() {
    let site = "http://localhost:8096";
    let app = app_at(site).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(site);
    let begun = begin_registration(&app, &bearer).await;
    assert_eq!(begun["public_key"]["rp"]["id"], "localhost");
    let credential = phone.create(&begun["public_key"]);
    let (status, _, body) = finish_registration(&app, &bearer, &begun, &credential).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, _, body) = sign_in(&app, &mut phone).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_passkey_sign_in_honours_the_shared_computer_choice() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    register(&app, &bearer, &mut phone).await;
    for (transport, shared) in [("cookie", false), ("session-cookie", true)] {
        let begun = begin_sign_in(&app, None, None).await;
        let answer = phone.get(&begun["public_key"]);
        let mut request = App::build(
            "POST",
            "/api/v1/auth/passkey/finish",
            Some(json!({
                "ceremony_id": begun["ceremony_id"],
                "credential": answer,
                "device_name": "Library computer",
                "platform": "web",
            })),
            None,
            None,
        );
        let headers = request.headers_mut();
        headers.insert("x-token-transport", transport.parse().unwrap());
        headers.insert("sec-fetch-site", "same-origin".parse().unwrap());
        let (status, headers, body) = app.request(request).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.get("refresh_token").is_none(), "{body}");
        assert_eq!(body["shared_computer"], shared);
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("HttpOnly"), "{cookie}");
        assert_eq!(!cookie.contains("Max-Age"), shared, "{cookie}");
    }

    // A cookie asked for from another site is refused before the ceremony is touched.
    let begun = begin_sign_in(&app, None, None).await;
    let mut request = App::build(
        "POST",
        "/api/v1/auth/passkey/finish",
        Some(json!({
            "ceremony_id": begun["ceremony_id"],
            "credential": {},
            "device_name": "x",
            "platform": "web",
        })),
        None,
        None,
    );
    let headers = request.headers_mut();
    headers.insert("x-token-transport", "cookie".parse().unwrap());
    headers.insert("sec-fetch-site", "cross-site".parse().unwrap());
    let (status, headers, body) = app.request(request).await;
    assert_problem(&headers, &body, status, "AUTH.COOKIE_REFUSED");
}

#[tokio::test]
async fn passkey_requests_are_limited_per_address_group_and_per_account() {
    let app = common::claimed(served_at(
        SITE,
        "[limits]\nwindow_secs = 60\npasskeys_per_address = 3\npasskeys_per_account = 2\n",
    ))
    .await;
    for _ in 0..3 {
        begin_sign_in(&app, None, Some("2001:db8::1")).await;
    }
    let (status, headers, body) = app
        .request(App::build(
            "POST",
            "/api/v1/auth/passkey/begin",
            Some(json!({})),
            None,
            Some("2001:db8::2"),
        ))
        .await;
    assert_problem(&headers, &body, status, "REQUEST.RATE_LIMITED");
    assert!(headers.contains_key(header::RETRY_AFTER));
    let (status, _, body) = app
        .request(App::build(
            "POST",
            "/api/v1/auth/passkey/finish",
            Some(json!({
                "ceremony_id": "x",
                "credential": {},
                "device_name": "a",
                "platform": "b",
            })),
            None,
            Some("2001:db8::3"),
        ))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    begin_sign_in(&app, None, Some("192.0.2.9")).await;

    // Naming a username counts against that name too, from any address.
    begin_sign_in(&app, Some("owner"), Some("192.0.2.10")).await;
    begin_sign_in(&app, Some("owner"), Some("192.0.2.11")).await;
    let (status, _, _) = app
        .request(App::build(
            "POST",
            "/api/v1/auth/passkey/begin",
            Some(json!({"username": "OWNER"})),
            None,
            Some("192.0.2.12"),
        ))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    // Registration counts per account.
    let bearer = owner(&app);
    begin_registration(&app, &bearer).await;
    begin_registration(&app, &bearer).await;
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/auth/passkeys/begin-registration",
            None,
            Some(&bearer),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn adding_or_removing_a_passkey_needs_a_fresh_check_and_a_full_device() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    let added = register(&app, &bearer, &mut phone).await;

    let device_id = app.principal(app.owner.as_ref().unwrap()).await.device_id;
    app.db.set_fresh_auth(&device_id, 0).await.unwrap();
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/auth/passkeys/begin-registration",
            None,
            Some(&bearer),
        )
        .await;
    assert_problem(&headers, &body, status, "AUTH.FRESH_CHECK_REQUIRED");
    let (status, headers, body) = app
        .send(
            "DELETE",
            &format!("/api/v1/auth/passkeys/{}", added["id"].as_str().unwrap()),
            None,
            Some(&bearer),
        )
        .await;
    assert_problem(&headers, &body, status, "AUTH.FRESH_CHECK_REQUIRED");

    // A TV paired by code can't see or change passkeys.
    let profile_id = app.principal(app.owner.as_ref().unwrap()).await.profile_id;
    let tv = app.pair(&bearer, &profile_id, false).await;
    let (status, headers, body) = app
        .send("GET", "/api/v1/auth/passkeys", None, Some(token(&tv)))
        .await;
    assert_problem(&headers, &body, status, "AUTH.FORBIDDEN");
}

#[tokio::test]
async fn a_password_lockout_leaves_passkey_sign_in_open() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    register(&app, &bearer, &mut phone).await;
    let address = "192.0.2.50";
    let mut last = StatusCode::OK;
    for _ in 0..11 {
        let (status, _, _) = app
            .request(App::build(
                "POST",
                "/api/v1/auth/password",
                Some(json!({
                    "username": "owner",
                    "password": "not the password at all",
                    "device_name": "x",
                    "platform": "x",
                })),
                None,
                Some(address),
            ))
            .await;
        last = status;
    }
    assert_eq!(
        last,
        StatusCode::TOO_MANY_REQUESTS,
        "the password is locked"
    );
    let begun = begin_sign_in(&app, Some("owner"), Some(address)).await;
    let answer = phone.get(&begun["public_key"]);
    let (status, _, body) =
        finish_sign_in(&app, &begun["ceremony_id"], &answer, Some(address)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// The library leaves whose passkey it is to its caller, and the rest is worth pinning now that it's
/// the library's: each answer here is a good one with one thing wrong.
#[tokio::test]
async fn an_answer_with_one_thing_wrong_is_refused() {
    let app = app_at(SITE).await;
    let bearer = owner(&app);
    let mut phone = Phone::at(SITE);
    let begun = begin_registration(&app, &bearer).await;
    phone.in_a_frame = true;
    let credential = phone.create(&begun["public_key"]);
    phone.in_a_frame = false;
    let (_, headers, body) = finish_registration(&app, &bearer, &begun, &credential).await;
    refused_because(&headers, &body, "cross_origin");
    register(&app, &bearer, &mut phone).await;
    let (sam, _) = app.user("sam", "member").await;
    let mut sams = Phone::at(SITE);
    register(&app, token(&sam), &mut sams).await;

    // With no username, only the user handle names the account, so it must be there and must match.
    let begun = begin_sign_in(&app, None, None).await;
    let mut answer = phone.get(&begun["public_key"]);
    answer["response"]["userHandle"] = Value::Null;
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "wrong_passkey");
    let begun = begin_sign_in(&app, None, None).await;
    let mut answer = phone.get(&begun["public_key"]);
    answer["response"]["userHandle"] = json!(b64(&sams.user_handle));
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "wrong_passkey");

    // With a username, another account's passkey doesn't do, and nor does any for an unknown name.
    for name in ["owner", "nobody"] {
        let begun = begin_sign_in(&app, Some(name), None).await;
        let answer = sams.get(&begun["public_key"]);
        let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
        refused_because(&headers, &body, "wrong_passkey");
    }
    // The handle may be left out then, as an older security key does.
    let begun = begin_sign_in(&app, Some("owner"), None).await;
    let mut answer = phone.get(&begun["public_key"]);
    answer["response"]["userHandle"] = Value::Null;
    let (status, _, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Signed with another key.
    let begun = begin_sign_in(&app, None, None).await;
    let mut answer = phone.get(&begun["public_key"]);
    answer["response"]["signature"] =
        sams.get(&begun["public_key"])["response"]["signature"].clone();
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "bad_signature");

    // Nobody checked who was holding the phone, or it was used inside another site's frame.
    let begun = begin_sign_in(&app, None, None).await;
    phone.verifies = false;
    let answer = phone.get(&begun["public_key"]);
    phone.verifies = true;
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "user_not_verified");
    let begun = begin_sign_in(&app, None, None).await;
    phone.in_a_frame = true;
    let answer = phone.get(&begun["public_key"]);
    phone.in_a_frame = false;
    let (_, headers, body) = finish_sign_in(&app, &begun["ceremony_id"], &answer, None).await;
    refused_because(&headers, &body, "cross_origin");

    // And with nothing wrong, it still signs in.
    let (status, _, body) = sign_in(&app, &mut phone).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}
