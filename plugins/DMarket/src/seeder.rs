//! Demo catalog: the curated store entries a fresh node shows before any publisher exists.
//!
//! Every row is unsigned and carries a `seed-` signature, so a genuinely signed product of the same id always wins
//! (`catalog::purge_seed_rows` runs on each valid ingest).

use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

/// The demo publisher every seeded row names; it is not a reachable node, so its offers are browsing material only.
pub const SEED_CERT_ID: &str = "dlabs-official-catalog-v1";
pub const SEED_PUBKEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const SEED_ENC_PUBKEY: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub const SEED_ENDPOINT_ID: &str = "dlabs-official-store-node";
const VALIDITY_SECONDS: i64 = 365 * 86400 * 5;

struct Entry {
    product_id: &'static str,
    name: &'static str,
    category: &'static str,
    icon: &'static str,
    tagline: &'static str,
    description: &'static str,
    min_kernel: &'static str,
    price_annual: i64,
    price_lifetime: Option<i64>,
    original_annual: Option<i64>,
    bundle_items: &'static [&'static str],
    screenshots: &'static [&'static str],
    offer_note: Option<&'static str>,
}

const fn entry(
    product_id: &'static str,
    name: &'static str,
    category: &'static str,
    icon: &'static str,
    tagline: &'static str,
    description: &'static str,
    min_kernel: &'static str,
    price_annual: i64,
    price_lifetime: Option<i64>,
) -> Entry {
    Entry {
        product_id,
        name,
        category,
        icon,
        tagline,
        description,
        min_kernel,
        price_annual,
        price_lifetime,
        original_annual: None,
        bundle_items: &[],
        screenshots: &[],
        offer_note: None,
    }
}

/// The curated catalog, in store order: the bundle first, then the core activation, then the add-ons.
const ENTRIES: &[Entry] = &[
    Entry {
        bundle_items: &["dlabsos-core", "plugin:dspec", "plugin:dproject", "plugin:dcode"],
        screenshots: &["icon-bundle-pro.jpg", "store-hero-bundle.jpg"],
        original_annual: Some(2_500_000),
        offer_note: Some("Diskon 60% dari harga satuan Rp 2.500.000/tahun"),
        ..entry(
            "bundle:dlabs-pro-suite",
            "DLabs Pro Suite",
            "system",
            "layers",
            "Paket lengkap DLabsOS + DSpec + DProject + DCode (Hemat 60%)",
            "Bundling ekosistem utama DLabs untuk tim dan developer: DLabsOS Core, DSpec, DProject, dan DCode. Harga normal Rp 2.500.000/tahun.",
            "1.3.0",
            1_000_000,
            None,
        )
    },
    Entry {
        screenshots: &["icon-dlabsos-core.jpg", "store-hero-core.jpg"],
        offer_note: Some("Termasuk di paket DLabs Pro Suite"),
        ..entry(
            "dlabsos-core",
            "DLabsOS Core",
            "system",
            "cpu",
            "Aktivasi kernel desktop local-first, mesh P2P & semua aplikasi bawaan",
            "Lisensi aktivasi inti sistem operasi desktop DLabsOS beserta seluruh plugin & widget bawaan.",
            "1.3.0",
            750_000,
            Some(1_950_000),
        )
    },
    Entry {
        screenshots: &["icon.jpg", "banner.jpg", "preview.svg"],
        offer_note: Some("Termasuk di paket DLabs Pro Suite"),
        ..entry(
            "plugin:dspec",
            "DSpec",
            "development",
            "file-code",
            "Ruang spesifikasi proyek, ERD, diagram & dokumen tersegel P2P",
            "Ruang matang kebutuhan project: konsep, ERD, diagram arsitektur, dan dokumen spesifikasi di repo yang tersegel.",
            "1.5.0",
            600_000,
            Some(1_500_000),
        )
    },
    Entry {
        screenshots: &["icon.jpg", "banner.jpg", "preview.svg"],
        offer_note: Some("Termasuk di paket DLabs Pro Suite"),
        ..entry(
            "plugin:dproject",
            "DProject",
            "productivity",
            "list-checks",
            "Manajemen multi-proyek dengan Kanban, Gantt & kurva S",
            "Manajemen beberapa project dalam satu workspace: satu window per project, papan tugas Kanban, timeline Gantt, dan kurva S.",
            "1.6.0",
            550_000,
            Some(1_400_000),
        )
    },
    Entry {
        screenshots: &["icon.jpg", "banner.jpg", "preview.svg"],
        offer_note: Some("Termasuk di paket DLabs Pro Suite"),
        ..entry(
            "plugin:dcode",
            "DCode",
            "development",
            "code",
            "Code workbench: explorer, git graph & multi-terminal PTY",
            "Mini code workbench terintegrasi: file explorer, viewer, git graph + source control, serta multi-terminal PTY persisten.",
            "1.3.0",
            600_000,
            Some(1_500_000),
        )
    },
    Entry {
        screenshots: &["icon.jpg", "banner.jpg", "preview.svg"],
        ..entry(
            "plugin:dandroid",
            "DAndroid",
            "development",
            "smartphone",
            "Remote APK builder headless & orkestrasi aplikasi Android",
            "Manajer ekosistem Android DLabsOS: remote builder APK headless, konfigurasi shell, dan orkestrasi aplikasi mobile.",
            "1.3.0",
            500_000,
            Some(1_250_000),
        )
    },
    Entry {
        screenshots: &["icon.svg", "preview.svg"],
        ..entry(
            "plugin:datatracert",
            "DataTracert",
            "development",
            "route",
            "Telusuri jejak data & query plan lintas database SQL",
            "Telusuri jejak satu pengguna melintasi banyak database berelasi, lengkap dengan SQL final, bind, dan query plan.",
            "1.3.0",
            450_000,
            Some(1_100_000),
        )
    },
    Entry {
        ..entry(
            "plugin:dssh",
            "DSSH",
            "development",
            "server",
            "Klien SSH, terminal remote persisten, SFTP dua panel & tunnel",
            "Klien SSH modern dengan manajer host & kunci, terminal remote persisten, SFTP dua panel, dan port forwarding.",
            "1.3.0",
            300_000,
            Some(750_000),
        )
    },
    Entry {
        ..entry(
            "plugin:dtabula",
            "DTabula",
            "development",
            "database",
            "Klien database ringan untuk MariaDB & PostgreSQL",
            "Browse database MariaDB dan PostgreSQL dengan cepat: daftar tabel, struktur kolom, dan data dengan pagination.",
            "1.3.0",
            250_000,
            Some(600_000),
        )
    },
    Entry {
        ..entry(
            "plugin:dwebenv",
            "DWebEnv",
            "development",
            "globe",
            "Kelola workspace project, nginx extra locations & node graph",
            "Kelola Workspace/Project web lokal, konfigurasi nginx extra_locations, dan kanvas node-graph relasi akses antar-project.",
            "1.3.0",
            350_000,
            Some(850_000),
        )
    },
    Entry {
        ..entry(
            "plugin:dnetadmin",
            "DNetAdmin",
            "development",
            "network",
            "Pemindai LAN, port scanner & inspeksi gateway jaringan",
            "Pemindai LAN: lihat perangkat yang terhubung, scan port per host, dan periksa interface/gateway mesin.",
            "1.3.0",
            250_000,
            Some(600_000),
        )
    },
    Entry {
        screenshots: &["icon.svg", "preview.svg"],
        ..entry(
            "plugin:dvault",
            "DVault",
            "utilities",
            "lock",
            "Brankas password terenkripsi, TOTP & berbagi secret via P2P",
            "Brankas password & secret terenkripsi at-rest dengan generator password, authenticator TOTP, dan kirim kredensial via P2P.",
            "1.3.0",
            200_000,
            Some(500_000),
        )
    },
    Entry {
        ..entry(
            "plugin:simcard-manager",
            "SimCard Manager",
            "operations",
            "shield",
            "Manajer SaaS SimCard: pembayaran, Shared Root CA & APK queue",
            "Manajer operasional SaaS SimCard: verifikasi pembayaran, manajemen user, Shared Root CA, dan antrean APK Builder.",
            "1.5.0",
            1_200_000,
            None,
        )
    },
    Entry {
        ..entry(
            "plugin:simcard-backup",
            "SimCard Backup",
            "utilities",
            "hard-drive",
            "Penjelajah data backup client: Galeri, WhatsApp & Contacts",
            "Manajemen & penjelajah data backup client SimCard: Galeri, WhatsApp, Dokumen, Kontak, dan File Explorer.",
            "1.5.0",
            350_000,
            Some(850_000),
        )
    },
    Entry {
        ..entry(
            "plugin:dchitchat",
            "DChitChat",
            "communication",
            "sparkles",
            "Asisten AI berbasis DeepSeek dengan persona kustom",
            "Chat AI berbasis DeepSeek dengan persona custom, system prompt fleksibel, dan riwayat percakapan tersimpan lokal.",
            "1.3.0",
            180_000,
            Some(450_000),
        )
    },
    Entry {
        ..entry(
            "plugin:wachat",
            "WaChat",
            "communication",
            "message-square",
            "Klien desktop P2P terenkripsi E2E & kontrol Push Gateway",
            "Klien desktop WACHAT (chat P2P terenkripsi ujung-ke-ujung) dan panel kontrol Push Gateway & Mailbox.",
            "1.5.0",
            300_000,
            Some(750_000),
        )
    },
    Entry {
        offer_note: Some("Gratis — Ekosistem Inti"),
        ..entry(
            "plugin:dwallet",
            "DWallet",
            "productivity",
            "wallet",
            "Dompet digital & protokol ledger lokal DLabsOS",
            "Wallet holder DWallet untuk mengelola saldo aset & transaksi ledger P2P secara aman di node lokal.",
            "1.3.0",
            0,
            None,
        )
    },
];

/// Products a genuine row already covers are left alone: a demo entry never shadows a real one.
fn genuine_exists(product_id: &str) -> Result<bool, String> {
    Ok(crate::db::count(
        "SELECT COUNT(*) FROM dmarket_catalog_products WHERE product_id = ? AND signature NOT LIKE 'seed-%'",
        &[product_id],
    )? > 0)
}

/// Writes the demo rows; answers how many products and offers were written.
pub fn seed(now: i64) -> Result<Value, String> {
    let valid_until = now + VALIDITY_SECONDS;
    let stamp = crate::db::now_stamp();
    let terms_hash = "0".repeat(64);
    let binding_json = json!({ "seed": true }).to_string();
    let mut products = 0;
    let mut offers = 0;
    for item in ENTRIES {
        if genuine_exists(item.product_id)? {
            continue;
        }
        let content_hash = format!("seed-product:{}", item.product_id);
        db::execute(
            "INSERT OR REPLACE INTO dmarket_catalog_products \
               (content_hash, schema_version, network_id, product_id, display_name, description, available_kinds, \
                allowed_terms_days, min_kernel, max_kernel, terms_version, terms_hash, status, catalog_version, \
                published_at, publisher_cert_id, signature, verify_status, category, tagline, icon, bundle_items, \
                screenshots, created_at, updated_at) \
             VALUES (?, 1, ?, ?, ?, ?, ?, ?, ?, NULL, 'v1', ?, 'active', 1, ?, ?, ?, 'valid', ?, ?, ?, ?, ?, ?, ?)",
            &[
                &content_hash,
                dlabs_licensing::domain_separation::NETWORK_ID,
                item.product_id,
                item.name,
                item.description,
                &json!(if item.price_lifetime.is_some() {
                    vec!["subscription", "lifetime"]
                } else {
                    vec!["subscription"]
                })
                .to_string(),
                &json!([365]).to_string(),
                item.min_kernel,
                &terms_hash,
                &now.to_string(),
                SEED_CERT_ID,
                &format!("seed-signature-{}", item.product_id),
                item.category,
                item.tagline,
                item.icon,
                &json!(item.bundle_items).to_string(),
                &json!(item.screenshots).to_string(),
                &stamp,
                &stamp,
            ],
        )?;
        products += 1;
        db::execute(
            "DELETE FROM dmarket_catalog_offers WHERE product_id = ? AND signature LIKE 'seed-%'",
            &[item.product_id],
        )?;

        let annual_id = format!("offer-annual-{}", item.product_id);
        insert_offer(
            item,
            &annual_id,
            "subscription",
            Some(365),
            item.price_annual,
            item.original_annual,
            item.offer_note,
            now,
            valid_until,
            &binding_json,
            &stamp,
        )?;
        offers += 1;
        if let Some(lifetime) = item.price_lifetime {
            insert_offer(
                item,
                &format!("offer-lifetime-{}", item.product_id),
                "lifetime",
                None,
                lifetime,
                None,
                Some("Lisensi permanen untuk 1 node DLabsOS"),
                now,
                valid_until,
                &binding_json,
                &stamp,
            )?;
            offers += 1;
        }
    }
    Ok(json!({ "products": products, "offers": offers }))
}

#[allow(clippy::too_many_arguments)]
fn insert_offer(
    item: &Entry,
    offer_id: &str,
    kind: &str,
    term_days: Option<i64>,
    amount: i64,
    original: Option<i64>,
    note: Option<&str>,
    now: i64,
    valid_until: i64,
    binding_json: &str,
    stamp: &str,
) -> Result<(), String> {
    let term = term_days.map(|d| d.to_string()).unwrap_or_default();
    let original = original.map(|v| v.to_string()).unwrap_or_default();
    let content_hash = format!("seed-offer:{offer_id}");
    db::execute(
        "INSERT OR REPLACE INTO dmarket_catalog_offers \
           (content_hash, schema_version, network_id, offer_id, seller_signer_pubkey, seller_cert_id, \
            signer_endpoint_binding_hash, seller_endpoint_id, seller_encryption_pubkey, product_id, kind, term_days, \
            currency, amount_minor, valid_from, valid_until, note, signature, signer_endpoint_binding_json, \
            verify_status, original_amount_minor, created_at, updated_at) \
         VALUES (?, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), 'idr', ?, ?, ?, NULLIF(?, ''), ?, ?, 'valid', \
                 NULLIF(?, ''), ?, ?)",
        &[
            &content_hash,
            dlabs_licensing::domain_separation::NETWORK_ID,
            offer_id,
            SEED_PUBKEY,
            SEED_CERT_ID,
            &format!("seed-binding:{}", item.product_id),
            SEED_ENDPOINT_ID,
            SEED_ENC_PUBKEY,
            item.product_id,
            kind,
            &term,
            &amount.to_string(),
            &(now - 60).to_string(),
            &valid_until.to_string(),
            note.unwrap_or(""),
            &format!("seed-offer-sig:{offer_id}"),
            binding_json,
            &original,
            stamp,
            stamp,
        ],
    )?;
    Ok(())
}

/// Removes every demo row; a genuine row never matches.
pub fn purge() -> Result<Value, String> {
    let products = db::execute("DELETE FROM dmarket_catalog_products WHERE signature LIKE 'seed-%'", &[])?;
    let offers = db::execute("DELETE FROM dmarket_catalog_offers WHERE signature LIKE 'seed-%'", &[])?;
    Ok(json!({ "products": products, "offers": offers }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_seeded_product_is_a_known_shape() {
        for entry in ENTRIES {
            assert!(
                crate::storefront::normalize_assets(&[]).is_err(),
                "no assets in the demo catalog, so nothing references a missing blob"
            );
            assert!(entry.price_annual >= 0);
            assert!(entry.tagline.chars().count() <= 200, "{}", entry.product_id);
            assert!(entry.description.chars().count() <= 4000);
            assert!(
                entry.product_id.starts_with("plugin:") || entry.product_id == "dlabsos-core" || entry.product_id.starts_with("bundle:"),
                "{}",
                entry.product_id
            );
        }
        let ids: Vec<&str> = ENTRIES.iter().map(|e| e.product_id).collect();
        for id in &ids {
            assert_eq!(ids.iter().filter(|candidate| *candidate == id).count(), 1, "duplicate {id}");
        }
    }
}
