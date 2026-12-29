use serde_json::{json, Value};

use crate::{models::OldCopilotSignIn, protocol::Secret};

fn taken_over(file: &Value, keychain: Option<&str>) -> Option<Value> {
    let keychain = keychain.map(|text| Secret::new(text.into()));
    let credential = OldCopilotSignIn::read(&file.to_string())?.credential(keychain.as_ref())?;
    Some(serde_json::from_str(credential.reveal()).expect("it is JSON"))
}

fn file(more: &[(&str, Value)]) -> Value {
    let mut file = json!({ "format": "rusty-copilot-oauth-v1", "host": "github.com",
        "login": "octocat", "oauth_client_id": "app" });
    for (name, value) in more {
        file[*name] = value.clone();
    }
    file
}

fn credential(access: &str, refresh: &Value, ends: &Value) -> Option<Value> {
    Some(
        json!({ "host": "github.com", "account": "octocat", "client_id": "app",
        "access_token": access, "refresh_token": refresh, "expires_at": ends }),
    )
}

#[test]
fn an_old_sign_in_still_works() {
    let on_a_mac = file(&[("keychain", json!(true)), ("expires_at", json!(9))]);
    let both = r#"{"access_token":"t1","refresh_token":"r1"}"#;
    let expected = credential("t1", &json!("r1"), &json!(9));
    assert_eq!(taken_over(&on_a_mac, Some(both)), expected);
    let forever = file(&[("keychain", json!(true))]);
    let expected = credential("gho_1", &json!(null), &json!(null));
    assert_eq!(taken_over(&forever, Some("gho_1")), expected);
    let elsewhere = file(&[
        ("oauth_token", json!("t2")),
        ("oauth_refresh_token", json!("r2")),
    ]);
    let expected = credential("t2", &json!("r2"), &json!(null));
    assert_eq!(taken_over(&elsewhere, None), expected);
}

#[test]
fn an_incomplete_one_needs_a_new_sign_in() {
    assert_eq!(taken_over(&file(&[]), None), None);
    assert_eq!(taken_over(&file(&[]), Some("")), None);
    assert_eq!(taken_over(&json!({ "oauth_token": "t" }), None), None);
}

/// The file and the entry in the Keychain after a renewal.
fn renewed(file: &Value, credential: &Value) -> Option<(Value, Option<Value>)> {
    let old = OldCopilotSignIn::read(&file.to_string())?;
    let new = old.renewed(&Secret::new(credential.to_string()))?;
    let read = |text: &Secret| serde_json::from_str(text.reveal()).expect("it is JSON");
    Some((read(&new.file), new.keychain.as_ref().map(read)))
}

#[test]
fn a_renewal_is_saved_where_the_old_core_finds_it() {
    let new = credential("t2", &json!("r2"), &json!(50)).expect("a credential");
    let times = [("expires_at", json!(9)), ("refresh_expires_at", json!(99))];
    let mut on_a_mac = file(&times);
    on_a_mac["keychain"] = json!(true);
    on_a_mac["of a newer version"] = json!(1);
    let (saved, keychain) = renewed(&on_a_mac, &new).expect("the same account");
    on_a_mac["expires_at"] = json!(50);
    on_a_mac["refresh_expires_at"] = json!(null);
    assert_eq!(saved, on_a_mac);
    let tokens = json!({ "access_token": "t2", "refresh_token": "r2" });
    assert_eq!(keychain, Some(tokens.clone()));
    assert_eq!(
        taken_over(&saved, Some(&tokens.to_string())),
        Some(new.clone())
    );

    let (saved, keychain) = renewed(&file(&times), &new).expect("the same account");
    assert_eq!(keychain, None);
    assert_eq!(taken_over(&saved, None), Some(new));
}

#[test]
fn a_renewal_never_reaches_another_account() {
    for part in ["host", "account"] {
        let mut new = credential("t2", &json!("r2"), &json!(50)).expect("a credential");
        new[part] = json!("other");
        assert_eq!(renewed(&file(&[]), &new), None);
    }
}

#[test]
fn the_entry_in_the_keychain_is_found() {
    let account = |file: &Value| OldCopilotSignIn::read(&file.to_string())?.keychain_account();
    let on_a_mac = file(&[("keychain", json!(true))]);
    let expected = "https://github.com:octocat";
    assert_eq!(account(&on_a_mac).as_deref(), Some(expected));
    assert_eq!(account(&file(&[])), None);
}
