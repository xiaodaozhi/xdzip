// crates/xdzip-update/src/tests.rs

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};

fn candidate() -> Value {
    let version = "0.1.0-alpha.7";
    let mut assets = Vec::new();
    for (platform, architecture, package_type) in [
        ("windows", "x86_64", "zip"),
        ("windows", "x86_64", "exe"),
        ("macos", "arm64", "app.zip"),
        ("macos", "arm64", "dmg"),
        ("linux", "x86_64", "tar.gz"),
        ("linux", "x86_64", "deb"),
    ] {
        let (suffix, requirements) = target(platform, architecture, package_type, false).unwrap();
        let filename = format!("xdzip-{version}-{suffix}");
        assets.push(json!({"filename":filename,"platform":platform,"architecture":architecture,"package_type":package_type,
            "minimum_system":requirements,"bytes":12,"sha256":"ab".repeat(32),
            "url":format!("https://github.com/{REPOSITORY}/releases/download/v{version}/{filename}")}));
    }
    json!({"schema_version":1,"product":"xdzip","version":version,"channel":"alpha","build":20,
        "tag":format!("v{version}"),"commit":"a".repeat(40),"repository":REPOSITORY,"assets":assets,
        "macos_appcast_url":format!("https://github.com/{REPOSITORY}/releases/download/v{version}/appcast.xml")})
}

fn inspect(value: &Value) -> Inspection {
    inspect_release(
        &value.to_string(),
        "0.1.0-alpha.6",
        19,
        "alpha",
        "windows",
        "x86_64",
        "exe",
    )
}

#[test]
fn semantic_and_channel_progression() {
    assert_eq!(compare_versions("0.1.0-alpha.9", "0.1.0-alpha.10"), -1);
    assert_eq!(compare_versions("0.1.0-dev.99", "0.1.0-alpha.1"), -1);
    assert_eq!(compare_versions("0.1.0-rc.1", "0.1.0"), -1);
    for invalid in [
        "v0.1.0",
        "0.1.0-alpha.0",
        "0.1.0-alpha.01",
        "0.1.0-alpha.1+metadata",
        "0.1.0-preview.1",
        "65536.0.0",
    ] {
        assert_eq!(compare_versions(invalid, "0.1.0"), 2, "{invalid}");
    }
    for (current, channel, tag, expected) in [
        ("0.1.0-alpha.6", "alpha", "v0.1.0-beta.1", true),
        ("0.1.0-beta.1", "beta", "v0.2.0-alpha.1", false),
        ("0.1.0-rc.1", "rc", "v0.2.0-beta.1", false),
        ("0.1.0", "stable", "v0.2.0-rc.1", false),
        ("0.1.0", "stable", "v0.2.0", true),
        ("0.1.0-dev.99", "development", "v0.1.0-alpha.1", true),
        ("0.1.0-alpha.6", "stable", "v0.1.0", false),
    ] {
        assert_eq!(
            release_tag_eligible(tag, current, channel),
            expected,
            "{current}/{channel}/{tag}"
        );
    }
}

#[test]
fn shared_python_rust_selection_vectors() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/update/selection-cases.json"
    ))
    .unwrap();
    for row in cases["comparisons"].as_array().unwrap() {
        assert_eq!(
            compare_versions(row[0].as_str().unwrap(), row[1].as_str().unwrap()),
            row[2].as_i64().unwrap() as i32
        );
    }
    for row in cases["eligibility"].as_array().unwrap() {
        assert_eq!(
            release_tag_eligible(
                row[0].as_str().unwrap(),
                row[1].as_str().unwrap(),
                row[2].as_str().unwrap()
            ),
            row[3].as_bool().unwrap()
        );
    }
}

#[test]
fn complete_candidate_and_native_build_are_bound() {
    let value = candidate();
    let result = inspect(&value);
    assert!(result.valid && result.newer);
    assert!(result.filename.ends_with("-setup.exe"));
    assert!(result.appcast_url.ends_with("/v0.1.0-alpha.7/appcast.xml"));
    assert!(
        !inspect_release(
            &value.to_string(),
            "0.1.0-alpha.7",
            20,
            "alpha",
            "windows",
            "x86_64",
            "exe"
        )
        .newer
    );
    assert_eq!(
        inspect_release(
            &value.to_string(),
            "0.1.0-alpha.6",
            20,
            "alpha",
            "windows",
            "x86_64",
            "exe"
        )
        .error,
        "non_monotonic_build"
    );
    assert_eq!(
        inspect_release(
            &value.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "windows",
            "arm64",
            "exe"
        )
        .error,
        "unsupported_installation"
    );
}

#[test]
fn installed_alpha7_recognizes_alpha8_only_with_a_newer_build() {
    let text = candidate()
        .to_string()
        .replace("0.1.0-alpha.7", "0.1.0-alpha.8");
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value["build"] = json!(21);
    for (platform, architecture, package_type) in [
        ("windows", "x86_64", "exe"),
        ("macos", "arm64", "app.zip"),
        ("linux", "x86_64", "deb"),
    ] {
        let result = inspect_release(
            &value.to_string(),
            "0.1.0-alpha.7",
            20,
            "alpha",
            platform,
            architecture,
            package_type,
        );
        assert!(result.valid && result.newer, "{platform}: {result:?}");
    }
    value["build"] = json!(20);
    let result = inspect_release(
        &value.to_string(),
        "0.1.0-alpha.7",
        20,
        "alpha",
        "windows",
        "x86_64",
        "exe",
    );
    assert!(!result.valid);
    assert_eq!(result.error, "non_monotonic_build");
}

#[test]
fn installed_alpha8_recognizes_alpha9_only_with_a_newer_build() {
    let text = candidate()
        .to_string()
        .replace("0.1.0-alpha.7", "0.1.0-alpha.9");
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value["build"] = json!(22);
    let inspect_new = |value: &Value| {
        inspect_release(
            &value.to_string(),
            "0.1.0-alpha.8",
            21,
            "alpha",
            "windows",
            "x86_64",
            "exe",
        )
    };
    let result = inspect_new(&value);
    assert!(result.valid && result.newer, "{result:?}");
    value["build"] = json!(21);
    let result = inspect_new(&value);
    assert!(!result.valid);
    assert_eq!(result.error, "non_monotonic_build");
}

#[test]
fn metadata_mutations_fail_closed() {
    let original = candidate();
    let mut mutations = Vec::new();
    let mut v = original.clone();
    v["assets"].as_array_mut().unwrap().pop();
    mutations.push(v);
    let mut v = original.clone();
    v["repository"] = json!("attacker/xdzip");
    mutations.push(v);
    let mut v = original.clone();
    v["assets"][0]["url"] = json!("https://example.com/package");
    mutations.push(v);
    let mut v = original.clone();
    v["assets"][0]["bytes"] = json!(true);
    mutations.push(v);
    let mut v = original.clone();
    v["assets"][0]["minimum_system"]["windows"] = json!("10");
    mutations.push(v);
    let mut v = original.clone();
    v["assets"][0]["sha256"] = json!("AB".repeat(32));
    mutations.push(v);
    let mut v = original.clone();
    v["assets"][1] = v["assets"][0].clone();
    mutations.push(v);
    let mut v = original.clone();
    v["channel"] = json!("beta");
    mutations.push(v);
    let mut v = original.clone();
    v["macos_appcast_url"] =
        json!("https://github.com/xiaodaozhi/xdzip/releases/latest/download/appcast.xml");
    mutations.push(v);
    for v in mutations {
        assert!(!inspect(&v).valid, "{v}");
    }
    let duplicate = original
        .to_string()
        .replacen("\"build\":20", "\"build\":20,\"build\":21", 1);
    assert!(
        !inspect_release(
            &duplicate,
            "0.1.0-alpha.6",
            19,
            "alpha",
            "windows",
            "x86_64",
            "exe"
        )
        .valid
    );
    assert!(
        !inspect_release(
            &" ".repeat(MANIFEST_LIMIT + 1),
            "0.1.0",
            1,
            "stable",
            "windows",
            "x86_64",
            "exe"
        )
        .valid
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn publisher_signature_authenticates_exact_bytes_and_local_key() {
    // This deterministic key exists only inside unit tests, never production resources.
    let key = SigningKey::from_bytes(&[42; 32]);
    let bytes = candidate().to_string().into_bytes();
    let envelope = json!({"schema_version":1,"algorithm":"ed25519","key_id":"fixture-only",
        "signature":hex(&key.sign(&bytes).to_bytes())})
    .to_string();
    let keyring = json!({"schema_version":1,"keys":[{"key_id":"fixture-only","public_key":hex(key.verifying_key().as_bytes())}]}).to_string();
    assert_eq!(verify_manifest(&bytes, &envelope, &keyring), "");
    let mut changed = bytes.clone();
    changed.push(b' ');
    assert_eq!(
        verify_manifest(&changed, &envelope, &keyring),
        "signature_mismatch"
    );
    assert_eq!(
        verify_manifest(&bytes, &envelope, "{\"schema_version\":1,\"keys\":[]}"),
        "untrusted_signing_key"
    );
    let mut duplicate: Value = serde_json::from_str(&keyring).unwrap();
    let first = duplicate["keys"][0].clone();
    duplicate["keys"].as_array_mut().unwrap().push(first);
    assert_eq!(
        verify_manifest(&bytes, &envelope, &duplicate.to_string()),
        "invalid_trust_keyring"
    );
    assert!(!verify_manifest(&bytes, &envelope.replace("ed25519", "other"), &keyring).is_empty());
    let weak =
        json!({"schema_version":1,"keys":[{"key_id":"fixture-only","public_key":"00".repeat(32)}]});
    assert_eq!(
        verify_manifest(&bytes, &envelope, &weak.to_string()),
        "invalid_trust_keyring"
    );
}

#[test]
fn cli_signature_targets_and_legacy_desktop_contract_remain_separate() {
    let mut cli = candidate();
    cli.as_object_mut().unwrap().remove("macos_appcast_url");
    cli["component"] = json!("cli");
    let mut assets = vec![];
    for (platform, architecture, package_type) in [
        ("windows", "x86_64", "zip"),
        ("linux", "x86_64", "tar.gz"),
        ("macos", "arm64", "tar.gz"),
    ] {
        let (suffix, requirements) = target(platform, architecture, package_type, true).unwrap();
        let filename = format!("xdzip-cli-0.1.0-alpha.7-{suffix}");
        assets.push(json!({"filename":filename,"platform":platform,"architecture":architecture,"package_type":package_type,"minimum_system":requirements,"bytes":12,"sha256":"ab".repeat(32),"url":format!("https://github.com/{REPOSITORY}/releases/download/v0.1.0-alpha.7/{filename}")}));
    }
    cli["assets"] = json!(assets);
    let inspect = |value: &Value| {
        inspect_cli_release(
            &value.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "macos",
            "arm64",
        )
    };
    assert!(inspect(&cli).newer);
    assert!(
        !super::inspect_release(
            &cli.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "macos",
            "arm64",
            "app.zip"
        )
        .valid
    );
    assert!(!inspect(&candidate()).valid);
    let key = SigningKey::from_bytes(&[71; 32]);
    let bytes = cli.to_string().into_bytes();
    let envelope = json!({"schema_version":1,"algorithm":"ed25519","key_id":"cli-fixture","signature":hex(&key.sign(&bytes).to_bytes())}).to_string();
    let keys = json!({"schema_version":1,"keys":[{"key_id":"cli-fixture","public_key":hex(key.verifying_key().as_bytes())}]}).to_string();
    assert_eq!(verify_cli_manifest(&bytes, &envelope, &keys), "");
    assert!(!verify_manifest(&bytes, &envelope, &keys).is_empty());
    let mut changed = bytes.clone();
    changed.push(b' ');
    assert_eq!(
        verify_cli_manifest(&changed, &envelope, &keys),
        "signature_mismatch"
    );
    assert_eq!(
        verify_cli_manifest(&bytes, &envelope, "{\"schema_version\":1,\"keys\":[]}"),
        "untrusted_signing_key"
    );
    let mut incomplete = cli.clone();
    incomplete["assets"].as_array_mut().unwrap().pop();
    assert!(!inspect(&incomplete).valid);
    let mut wrong = cli.clone();
    wrong["assets"][0]["filename"] = json!("../xdzip.exe");
    assert!(!inspect(&wrong).valid);
    assert!(
        !inspect_cli_release(
            &cli.to_string(),
            "0.1.0-alpha.6",
            20,
            "alpha",
            "macos",
            "arm64"
        )
        .valid
    );
}

#[test]
fn intel_manifest_keeps_targets_and_feed_architecture_bound() {
    let mut value = candidate();
    for asset in value["assets"].as_array_mut().unwrap() {
        if asset["platform"] == "macos" {
            asset["architecture"] = json!("x86_64");
            let kind = asset["package_type"].as_str().unwrap();
            let name = format!("xdzip-0.1.0-alpha.7-macos-x86_64.{kind}");
            asset["filename"] = json!(name);
            asset["url"] = json!(format!(
                "https://github.com/{REPOSITORY}/releases/download/v0.1.0-alpha.7/{name}"
            ));
        }
    }
    value["macos_appcast_url"] = json!(format!(
        "https://github.com/{REPOSITORY}/releases/download/v0.1.0-alpha.7/appcast-intel.xml"
    ));
    let result = inspect_release(
        &value.to_string(),
        "0.1.0-alpha.6",
        19,
        "alpha",
        "macos",
        "x86_64",
        "app.zip",
    );
    assert!(result.valid && result.newer, "{}", result.error);
    assert_eq!(result.filename, "xdzip-0.1.0-alpha.7-macos-x86_64.app.zip");
    let mut mixed = value.clone();
    let arm_asset = candidate()["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["platform"] == "macos" && a["package_type"] == "app.zip")
        .unwrap()
        .clone();
    let assets = mixed["assets"].as_array_mut().unwrap();
    let linux = assets
        .iter()
        .position(|a| a["platform"] == "linux")
        .unwrap();
    assets[linux] = arm_asset;
    assert!(
        !inspect_release(
            &mixed.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "macos",
            "x86_64",
            "app.zip"
        )
        .valid
    );
    value["macos_appcast_url"] = json!(format!(
        "https://github.com/{REPOSITORY}/releases/download/v0.1.0-alpha.7/appcast.xml"
    ));
    assert!(
        !inspect_release(
            &value.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "macos",
            "x86_64",
            "app.zip"
        )
        .valid
    );
}
#[test]
fn windows_x86_manifest_accepts_only_the_complete_32_bit_inventory() {
    let mut value = candidate();
    value.as_object_mut().unwrap().remove("macos_appcast_url");
    let assets = value["assets"].as_array_mut().unwrap();
    assets.retain(|asset| asset["platform"] == "windows");
    for asset in assets {
        asset["architecture"] = json!("x86");
        for field in ["filename", "url"] {
            asset[field] = json!(
                asset[field]
                    .as_str()
                    .unwrap()
                    .replace("windows-x86_64", "windows-x86")
            );
        }
    }
    let inspect = |variant: &serde_json::Value, architecture| {
        inspect_release(
            &variant.to_string(),
            "0.1.0-alpha.6",
            19,
            "alpha",
            "windows",
            architecture,
            "exe",
        )
    };
    let x86 = inspect(&value, "x86");
    assert!(x86.valid && x86.newer);
    assert!(x86.filename.ends_with("-windows-x86-setup.exe"));
    assert!(!inspect(&value, "x86_64").newer);
    value["assets"].as_array_mut().unwrap().pop();
    assert!(!inspect(&value, "x86").valid);
}
