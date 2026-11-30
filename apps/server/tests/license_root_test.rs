#![allow(clippy::unwrap_used)]

//! The Root ceremony from the CLI: shares stay in the KeyVault, the genesis file carries public keys only.

use sqlx::sqlite::SqlitePoolOptions;
use sqlx::SqlitePool;
use std::process::{Command, Output};
use tempfile::tempdir;

fn run(data_dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dlabs-server"))
        .args(args)
        .env("DLABS_DATA_DIR", data_dir)
        .env("DLABS_ROOT_PASSPHRASE", "correct horse battery staple")
        .output()
        .unwrap()
}

fn text_of(output: &Output) -> String {
    format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

async fn count(pool: &SqlitePool, sql: &str, action: &str) -> i64 {
    sqlx::query_scalar(sql)
        .bind(action)
        .fetch_one(pool)
        .await
        .unwrap_or_default()
}

#[test]
fn the_root_ceremony_issues_and_revokes_a_cert_with_two_of_three_shares() {
    let temp = tempdir().unwrap();
    let data_dir = temp.path().to_path_buf();
    let genesis = temp.path().join("genesis.json");

    // 1. Shares are generated locally; the genesis file lists public keys only.
    let out = run(&data_dir, &["license", "root-keygen", "--out", genesis.to_str().unwrap()]);
    assert!(out.status.success(), "root-keygen failed: {}", text_of(&out));
    let genesis_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&genesis).unwrap()).unwrap();
    assert_eq!(genesis_json["threshold"], 2);
    assert_eq!(genesis_json["root_keys"].as_array().unwrap().len(), 3);
    for index in 1..=3 {
        let envelope = data_dir
            .join("storage")
            .join("licensing/keys")
            .join(format!("root-{index}.envelope.json"));
        assert!(envelope.exists(), "share {index} stays in the KeyVault");
    }

    // 2. The policy is seeded from that file.
    let out = run(&data_dir, &["license", "seed-root-policy", "--file", genesis.to_str().unwrap(), "--force"]);
    assert!(out.status.success(), "seed failed: {}", text_of(&out));

    // 3. An operational cert is issued for a holder pubkey with the capabilities a seller needs.
    let holder = "ab".repeat(32);
    let out = run(
        &data_dir,
        &[
            "license", "cert-issue", "--type", "operational", "--cert-id", "cert-cli-seller", "--holder", &holder,
            "--capability", "catalog.publish", "--capability", "license.issue",
        ],
    );
    assert!(out.status.success(), "cert-issue failed: {}", text_of(&out));

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let summary = runtime.block_on(async {
        let db = data_dir.join("core.sqlite");
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect(&format!("sqlite:{}", db.display()))
            .await
            .unwrap();
        let issued = count(
            &pool,
            "SELECT COUNT(*) FROM license_authority_events WHERE action = ? AND status = 'valid'",
            "cert-issue",
        )
        .await;
        (pool, issued)
    });
    assert_eq!(summary.1, 1);

    // 4. Revoking it is another Root-authored event.
    let out = run(&data_dir, &["license", "cert-revoke", "--cert-id", "cert-cli-seller", "--reason", "rotated"]);
    assert!(out.status.success(), "cert-revoke failed: {}", text_of(&out));

    // 5. A second event continues the chain instead of restarting it.
    let out = run(
        &data_dir,
        &["license", "cert-issue", "--type", "operational", "--cert-id", "cert-cli-2", "--holder", &holder, "--capability", "catalog.publish"],
    );
    assert!(out.status.success(), "second cert failed: {}", text_of(&out));

    let (pool, _) = summary;
    runtime.block_on(async move {
        let revoked = count(
            &pool,
            "SELECT COUNT(*) FROM license_authority_events WHERE action = ? AND status = 'valid'",
            "cert-revoke",
        )
        .await;
        assert_eq!(revoked, 1);
        let sequences: Vec<i64> = sqlx::query_scalar("SELECT authority_sequence FROM license_authority_events ORDER BY authority_sequence")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(sequences, vec![1, 2, 3]);
    });
}
