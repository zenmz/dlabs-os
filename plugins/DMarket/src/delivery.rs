//! Buyer-pull delivery of purchased artifact bytes: fetch from the seller or mirrors, verify, record on the order.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::NETWORK_ID;
use dlabs_plugin_sdk::capabilities::{p2p, settings};
use serde_json::{Value, json};

use crate::host::HostInfo;
use crate::order::{OrderRecord, OrderRecords, merged_fulfillment};
use crate::package::{ArtifactVerifier, PackageRelease, PackageStore};
use crate::trust::Trust;

pub const STATE_PENDING: &str = "pending";
pub const STATE_VERIFIED: &str = "verified";
pub const STATE_FAILED: &str = "failed";
const FULFILLMENT_KEY: &str = "package";

/// Source label for "bytes already on this node".
pub const SOURCE_LOCAL: &str = "lokal";

/// Byte delivery record kept in the order's `fulfillment_json`, deliberately not an order status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageDelivery {
    pub state: String,
    /// A failure worth retrying later (source unreachable), not a verdict.
    pub retryable: bool,
    pub release_id: Option<String>,
    pub artifact_hash: Option<String>,
    pub version: Option<String>,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub attempts: Vec<String>,
    pub updated_at: Option<i64>,
}

impl PackageDelivery {
    pub fn to_array(&self) -> Value {
        json!({
            "state": self.state,
            "retryable": self.retryable,
            "release_id": self.release_id,
            "artifact_hash": self.artifact_hash,
            "version": self.version,
            "reason": self.reason,
            "source": self.source,
            "attempts": self.attempts,
            "updated_at": self.updated_at,
        })
    }

    pub fn from_array(data: &Value) -> Option<Self> {
        let state = data.get("state")?.as_str()?.to_string();
        let s = |k: &str| data.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Self {
            state,
            retryable: data.get("retryable").and_then(Value::as_bool).unwrap_or(false),
            release_id: s("release_id"),
            artifact_hash: s("artifact_hash"),
            version: s("version"),
            reason: s("reason"),
            source: s("source"),
            attempts: data
                .get("attempts")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default(),
            updated_at: data.get("updated_at").and_then(Value::as_i64),
        })
    }

    /// `None` when no delivery was ever attempted.
    pub fn of(record: &OrderRecord) -> Option<Self> {
        record.fulfillment_json.get(FULFILLMENT_KEY).and_then(Self::from_array)
    }

    fn pending(release: Option<&PackageRelease>, retryable: bool, reason: String, now: i64) -> Self {
        Self {
            state: STATE_PENDING.to_string(),
            retryable,
            release_id: release.map(|r| r.release_id.clone()),
            artifact_hash: release.map(|r| r.artifact_hash.clone()),
            version: release.map(|r| r.version.clone()),
            reason: Some(reason),
            source: None,
            attempts: Vec::new(),
            updated_at: Some(now),
        }
    }
}

/// Outcome of one fetch; bytes are only reported verified once they passed the ArtifactVerifier.
#[derive(Debug, Clone)]
pub struct ArtifactFetchResult {
    pub ok: bool,
    pub source: Option<String>,
    pub reason: Option<String>,
    pub attempts: Vec<String>,
    /// A source could not be reached: retryable, unlike "no bytes" or "rejected by verification".
    pub unreachable: bool,
}

/// Opt-in availability adverts `(artifact_hash, size)` on a CRDT doc; advertised bytes stay untrusted until verified.
pub struct MirrorDirectory;

impl MirrorDirectory {
    pub const SETTING_KEY: &'static str = "dmarket_mirror_enabled";

    pub fn topic() -> String {
        Canonical::sha256_hex(format!("dlabsos-dmarket-mirror-v1:{NETWORK_ID}").as_bytes())
    }

    pub fn key_for(artifact_hash: &str, peer: &str) -> String {
        format!("artifact:{artifact_hash}:{peer}")
    }

    pub fn is_enabled() -> bool {
        settings::get(Self::SETTING_KEY)
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|value| value.get("enabled").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    /// Best effort: mirroring is optional, so failures never reach the caller.
    pub fn advertise(artifact_hash: &str, size: i64) {
        if !Self::is_enabled() {
            return;
        }
        let peer = p2p::identity();
        if peer.is_empty() {
            return;
        }
        // pin before advertising, otherwise pullers land on a 404 after a sweep
        let _ = p2p::blob::pin(artifact_hash, true);
        let value = json!({ "artifact_hash": artifact_hash, "size": size, "peer": peer }).to_string();
        let _ = p2p::doc::put(&Self::topic(), &Self::key_for(artifact_hash, &peer), &value);
    }

    /// Endpoints claiming the bytes, taken from the key (the self-written value may lie); all untrusted.
    pub fn peers_for(artifact_hash: &str) -> Vec<String> {
        let Some(raw) = p2p::doc::get(&Self::topic()) else { return Vec::new() };
        let Ok(entries) = serde_json::from_slice::<serde_json::Map<String, Value>>(&raw) else { return Vec::new() };
        let prefix = format!("artifact:{artifact_hash}:");
        let me = p2p::identity();
        let mut peers: Vec<String> = Vec::new();
        for key in entries.keys() {
            if let Some(peer) = key.strip_prefix(&prefix)
                && !peer.is_empty()
                && peer != me
                && !peers.iter().any(|p| p == peer)
            {
                peers.push(peer.to_string());
            }
        }
        peers
    }
}

/// Fetches bytes from any source and verifies them before reporting success.
pub struct ArtifactFetcher<'a> {
    packages: PackageStore<'a>,
    host: HostInfo,
}

impl<'a> ArtifactFetcher<'a> {
    pub fn new(trust: &'a dyn Trust, host: HostInfo) -> Self {
        Self { packages: PackageStore::new(trust), host }
    }

    fn verify_local(&self, release: &PackageRelease) -> Result<Option<String>, String> {
        let withdrawn = self.packages.is_withdrawn(&release.release_id)?;
        let Some(bytes) = p2p::blob::get(&release.artifact_hash) else {
            return Ok(Some("bytes are not readable from the local blob store".to_string()));
        };
        let result = ArtifactVerifier::verify(release, &bytes, withdrawn, &self.host.platform, &self.host.kernel_version);
        Ok(if result.valid { None } else { result.reason })
    }

    /// Explicit peers first (the seller must keep what it sells), then voluntary mirrors.
    pub fn fetch(&self, release: &PackageRelease, peers: &[String]) -> Result<ArtifactFetchResult, String> {
        let mut attempts = Vec::new();

        if p2p::blob::has(&release.artifact_hash) {
            match self.verify_local(release)? {
                None => {
                    return Ok(ArtifactFetchResult {
                        ok: true,
                        source: Some(SOURCE_LOCAL.to_string()),
                        reason: None,
                        attempts,
                        unreachable: false,
                    });
                }
                // not deleted (the kernel owns it) but not trusted either
                Some(reason) => attempts.push(format!("local: {reason}")),
            }
        }

        let mut candidates: Vec<String> = Vec::new();
        for peer in peers.iter().cloned().chain(MirrorDirectory::peers_for(&release.artifact_hash)) {
            if !peer.is_empty() && !candidates.contains(&peer) {
                candidates.push(peer);
            }
        }

        let mut unreachable = false;
        for peer in candidates {
            if let Err(error) = p2p::blob::pull(&peer, &release.artifact_hash) {
                unreachable = true;
                attempts.push(format!("{peer}: unreachable ({error})"));
                continue;
            }
            if !p2p::blob::has(&release.artifact_hash) {
                attempts.push(format!("{peer}: does not have these bytes"));
                continue;
            }
            match self.verify_local(release)? {
                None => {
                    p2p::blob::pin(&release.artifact_hash, true)?;
                    MirrorDirectory::advertise(&release.artifact_hash, release.artifact_size);
                    return Ok(ArtifactFetchResult { ok: true, source: Some(peer), reason: None, attempts, unreachable: false });
                }
                Some(reason) => attempts.push(format!("{peer}: bytes arrived but failed verification ({reason})")),
            }
        }

        let no_sources = attempts.is_empty();
        Ok(ArtifactFetchResult {
            ok: false,
            source: None,
            reason: Some(if no_sources { "No source to try (no seller peer or known mirror).".into() } else { "All sources failed.".into() }),
            attempts,
            // no candidates is retryable too: the seller may not be a contact yet, mirrors may appear later
            unreachable: unreachable || no_sources,
        })
    }
}

/// Buyer-pull delivery; never installs.
pub struct PackageDeliveryService<'a> {
    trust: &'a dyn Trust,
    host: HostInfo,
}

impl<'a> PackageDeliveryService<'a> {
    pub fn new(trust: &'a dyn Trust, host: HostInfo) -> Self {
        Self { trust, host }
    }

    /// Newest verified, non-withdrawn release matching this host's platform.
    pub fn pick_release(&self, product_id: &str) -> Result<Option<PackageRelease>, String> {
        Ok(PackageStore::new(self.trust).installable_releases(product_id, &self.host.platform)?.into_iter().next())
    }

    /// Automatic path for a just-approved buyer order.
    pub fn deliver_for_order(&self, record: &OrderRecord, now: i64) -> Result<PackageDelivery, String> {
        let product_id = record.requested_product_id().unwrap_or_default().to_string();
        let release = if product_id.is_empty() { None } else { self.pick_release(&product_id)? };
        let Some(release) = release else {
            // not permanent: release metadata rides the catalog feed and may still be in flight or quarantined
            let reason = if product_id.is_empty() {
                "This order does not name the purchased product.".to_string()
            } else {
                format!("No verified release for {product_id} matches this platform yet.")
            };
            return self.record(record, PackageDelivery::pending(None, !product_id.is_empty(), reason, now));
        };
        let seller = record.counterparty();
        let peers: Vec<String> = if seller.is_empty() { Vec::new() } else { vec![seller] };
        self.deliver(&release, &peers, Some(record), now)
    }

    /// Always returns a record so callers can show the failure reason; `record` is optional (a package may be owned without a local order).
    pub fn deliver(&self, release: &PackageRelease, peers: &[String], record: Option<&OrderRecord>, now: i64) -> Result<PackageDelivery, String> {
        // mark "pulling" first so a process dying mid-pull still leaves a trace
        if let Some(record) = record
            && PackageDelivery::of(record).is_none()
        {
            self.record(record, PackageDelivery::pending(Some(release), true, "Bytes are being pulled.".to_string(), now))?;
        }

        let result = ArtifactFetcher::new(self.trust, self.host.clone()).fetch(release, peers)?;
        let delivery = PackageDelivery {
            state: if result.ok { STATE_VERIFIED } else { STATE_FAILED }.to_string(),
            retryable: !result.ok && result.unreachable,
            release_id: Some(release.release_id.clone()),
            artifact_hash: Some(release.artifact_hash.clone()),
            version: Some(release.version.clone()),
            reason: result.reason,
            source: result.source,
            attempts: result.attempts,
            updated_at: Some(now),
        };
        match record {
            None => Ok(delivery),
            Some(record) => self.record(record, delivery),
        }
    }

    /// A recorded success is kept while its bytes remain, so a later concurrent failure cannot overwrite it.
    fn record(&self, record: &OrderRecord, delivery: PackageDelivery) -> Result<PackageDelivery, String> {
        // another writer may have touched the order since it was loaded
        let fresh = OrderRecords::require(&record.order_id, &record.role)?;
        if let Some(previous) = PackageDelivery::of(&fresh) {
            let still_holds = previous.state == STATE_VERIFIED
                && previous.artifact_hash.is_some()
                && previous.artifact_hash == delivery.artifact_hash
                && previous.artifact_hash.as_deref().is_some_and(p2p::blob::has);
            if still_holds && (delivery.state != STATE_VERIFIED || delivery.source.as_deref() == Some(SOURCE_LOCAL)) {
                return Ok(previous);
            }
        }
        OrderRecords::update(&fresh, &[("fulfillment_json", merged_fulfillment(&fresh, FULFILLMENT_KEY, delivery.to_array()))])?;
        Ok(delivery)
    }
}

/// Lists all locally retained artifact hashes and payment-proof blob IDs for `PinnedBlobRegistry` (`pinned-blobs.list`).
pub fn pinned_blobs_json() -> Result<String, String> {
    use dlabs_plugin_sdk::capabilities::db;
    use std::collections::BTreeSet;

    let mut blobs: BTreeSet<String> = BTreeSet::new();
    let release_rows = db::query(
        "SELECT DISTINCT artifact_hash FROM dmarket_package_releases r \
         WHERE r.verify_status = ? \
           AND NOT EXISTS (SELECT 1 FROM dmarket_package_withdrawals w WHERE w.release_id = r.release_id AND w.verify_status = ?)",
        &[crate::db::VERIFY_VALID, crate::db::VERIFY_VALID],
    )?;
    for row in release_rows {
        if let Some(hash) = row.get("artifact_hash")
            && !hash.is_empty()
        {
            blobs.insert(hash.to_string());
        }
    }

    let order_rows = db::query(
        "SELECT payment_reported_json FROM dmarket_orders WHERE payment_reported_json IS NOT NULL",
        &[],
    )?;
    for row in order_rows {
        if let Some(raw) = row.get("payment_reported_json")
            && let Ok(parsed) = serde_json::from_str::<Value>(raw)
            && let Some(proof_id) = parsed.get("proof_blob_id").and_then(Value::as_str)
            && !proof_id.is_empty()
        {
            blobs.insert(proof_id.to_string());
        }
    }

    // Storefront images a verified catalog entry promises: they must survive a sweep while the entry exists.
    let asset_rows = db::query(
        "SELECT assets FROM dmarket_catalog_products WHERE verify_status = ? AND assets IS NOT NULL",
        &[crate::db::VERIFY_VALID],
    )?;
    for row in asset_rows {
        if let Some(raw) = row.get("assets")
            && let Ok(parsed) = serde_json::from_str::<Value>(raw)
        {
            for asset in parsed.as_array().into_iter().flatten() {
                if let Some(id) = asset.get("blob_id").and_then(Value::as_str) {
                    blobs.insert(id.to_string());
                }
            }
        }
    }
    let qris_rows = db::query(
        "SELECT payment_channels FROM dmarket_catalog_offers WHERE verify_status = ? AND payment_channels IS NOT NULL",
        &[crate::db::VERIFY_VALID],
    )?;
    for row in qris_rows {
        if let Some(raw) = row.get("payment_channels")
            && let Ok(parsed) = serde_json::from_str::<Value>(raw)
        {
            for channel in parsed.as_array().into_iter().flatten() {
                if let Some(id) = channel.get("qris_blob_id").and_then(Value::as_str) {
                    blobs.insert(id.to_string());
                }
            }
        }
    }

    Ok(json!({ "blobs": blobs.into_iter().collect::<Vec<_>>() }).to_string())
}
