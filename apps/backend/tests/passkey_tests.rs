//! Simulated passkey: register, reject a bad assertion, revoke the session on logout.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use exchange_test_utils::TestServer;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::SigningKey;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[tokio::test]
async fn simulated_passkey_opens_a_session_rejects_a_bad_assertion_and_logout_revokes_it() {
    let server = TestServer::start().await.expect("server");
    let rp = backend::passkey::relying_party();
    let key = SigningKey::random(&mut rand::thread_rng());
    let point = key.verifying_key().to_encoded_point(false);
    let credential_id = b"soft-passkey-1".to_vec();
    let client = reqwest::Client::new();

    let options = post_json(
        &client,
        &server.url("/api/passkey/register/options"),
        &json!({}),
    )
    .await;
    assert_eq!(options["rp_id"], rp.rp_id);
    let client_data = client_data(
        "webauthn.create",
        options["challenge"].as_str().unwrap(),
        &rp.origin,
    );
    let auth_data = register_auth_data(
        &rp.rp_id,
        &credential_id,
        point.x().unwrap(),
        point.y().unwrap(),
        0,
    );
    let register_body = json!({
        "credential_id": URL_SAFE_NO_PAD.encode(&credential_id),
        "client_data_json": URL_SAFE_NO_PAD.encode(&client_data),
        "attestation_object": URL_SAFE_NO_PAD.encode(&attestation(&auth_data)),
    });
    let registered = post_json(
        &client,
        &server.url("/api/passkey/register"),
        &register_body,
    )
    .await;
    let token = registered["token"].as_str().expect("token").to_string();
    let signing_address = registered["signing_address"].as_str().expect("address");
    assert!(signing_address.starts_with("passkey:"));
    assert!(registered.get("private_key").is_none());
    assert_eq!(balances(&client, &server, &token).await, 200);

    let replay = client
        .post(server.url("/api/passkey/register"))
        .json(&register_body)
        .send()
        .await
        .expect("replay register");
    assert_eq!(replay.status(), 401);

    let revoked = client
        .delete(server.url("/api/session"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("logout");
    assert_eq!(revoked.status(), 200);
    assert_eq!(balances(&client, &server, &token).await, 401);

    let login = login_body(
        &client,
        &server,
        &key,
        &credential_id,
        &rp.rp_id,
        &rp.origin,
        1,
        false,
    )
    .await;
    let logged_in = post_json(&client, &server.url("/api/passkey/login"), &login).await;
    let next = logged_in["token"]
        .as_str()
        .expect("login token")
        .to_string();
    assert_eq!(balances(&client, &server, &next).await, 200);
    let replay_login = client
        .post(server.url("/api/passkey/login"))
        .json(&login)
        .send()
        .await
        .expect("replay login");
    assert_eq!(replay_login.status(), 401);

    let bad = login_body(
        &client,
        &server,
        &key,
        &credential_id,
        &rp.rp_id,
        &rp.origin,
        2,
        true,
    )
    .await;
    let rejected = client
        .post(server.url("/api/passkey/login"))
        .json(&bad)
        .send()
        .await
        .expect("bad assertion");
    assert_eq!(rejected.status(), 401);
    let body: Value = rejected.json().await.expect("error json");
    assert_eq!(body["code"], "BAD_SIGNATURE");
}

async fn balances(client: &reqwest::Client, server: &TestServer, token: &str) -> u16 {
    client
        .post(server.url("/api/user"))
        .bearer_auth(token)
        .json(&json!({ "type": "balances" }))
        .send()
        .await
        .expect("balances")
        .status()
        .as_u16()
}

async fn post_json(client: &reqwest::Client, url: &str, body: &Value) -> Value {
    let response = client.post(url).json(body).send().await.expect("post");
    let status = response.status();
    let text = response.text().await.expect("body");
    assert!(status.is_success(), "{status}: {text}");
    serde_json::from_str(&text).expect("json")
}

async fn login_body(
    client: &reqwest::Client,
    server: &TestServer,
    key: &SigningKey,
    credential_id: &[u8],
    rp_id: &str,
    origin: &str,
    sign_count: u32,
    flip_signature: bool,
) -> Value {
    let options = post_json(
        client,
        &server.url("/api/passkey/login/options"),
        &json!({}),
    )
    .await;
    let client_data = client_data(
        "webauthn.get",
        options["challenge"].as_str().unwrap(),
        origin,
    );
    let auth_data = assertion_auth_data(rp_id, sign_count);
    let mut signature = sign(key, &auth_data, &client_data);
    if flip_signature {
        let last = signature.len() - 1;
        signature[last] ^= 0x01;
    }
    json!({
        "credential_id": URL_SAFE_NO_PAD.encode(credential_id),
        "authenticator_data": URL_SAFE_NO_PAD.encode(&auth_data),
        "client_data_json": URL_SAFE_NO_PAD.encode(&client_data),
        "signature": URL_SAFE_NO_PAD.encode(&signature),
    })
}

fn client_data(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "type": kind,
        "challenge": challenge,
        "origin": origin,
        "crossOrigin": false
    }))
    .unwrap()
}

fn register_auth_data(
    rp_id: &str,
    credential_id: &[u8],
    x: &[u8],
    y: &[u8],
    sign_count: u32,
) -> Vec<u8> {
    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    data.push(0x45); // UP + UV + AT
    data.extend(sign_count.to_be_bytes());
    data.extend([0u8; 16]);
    data.extend((credential_id.len() as u16).to_be_bytes());
    data.extend(credential_id);
    data.extend(cose_p256(x, y));
    data
}

fn assertion_auth_data(rp_id: &str, sign_count: u32) -> Vec<u8> {
    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    data.push(0x01);
    data.extend(sign_count.to_be_bytes());
    data
}

fn cose_p256(x: &[u8], y: &[u8]) -> Vec<u8> {
    use ciborium::value::{Integer, Value};
    let int = |n: i64| Value::Integer(Integer::try_from(n).unwrap());
    let map = Value::Map(vec![
        (int(1), int(2)),
        (int(3), int(-7)),
        (int(-1), int(1)),
        (int(-2), Value::Bytes(x.to_vec())),
        (int(-3), Value::Bytes(y.to_vec())),
    ]);
    let mut out = Vec::new();
    ciborium::into_writer(&map, &mut out).unwrap();
    out
}

fn attestation(auth_data: &[u8]) -> Vec<u8> {
    use ciborium::Value;
    let object = Value::Map(vec![
        (Value::Text("fmt".into()), Value::Text("none".into())),
        (Value::Text("attStmt".into()), Value::Map(vec![])),
        (
            Value::Text("authData".into()),
            Value::Bytes(auth_data.to_vec()),
        ),
    ]);
    let mut out = Vec::new();
    ciborium::into_writer(&object, &mut out).unwrap();
    out
}

fn sign(key: &SigningKey, auth_data: &[u8], client_data: &[u8]) -> Vec<u8> {
    let mut message = auth_data.to_vec();
    message.extend(Sha256::digest(client_data));
    let signature: p256::ecdsa::Signature = key.sign(&message);
    signature.to_der().as_bytes().to_vec()
}
