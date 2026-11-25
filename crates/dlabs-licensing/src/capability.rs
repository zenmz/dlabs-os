use serde::{Deserialize, Serialize};

/// Closed capability vocabulary; verifiers reject unknown strings (fail-closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    #[serde(rename = "license.issue")]
    LicenseIssue,
    #[serde(rename = "license.renew")]
    LicenseRenew,
    #[serde(rename = "license.migrate")]
    LicenseMigrate,
    #[serde(rename = "license.revoke")]
    LicenseRevoke,
    #[serde(rename = "license.revoke.any")]
    LicenseRevokeAny,
    #[serde(rename = "catalog.publish")]
    CatalogPublish,
    #[serde(rename = "reseller.issue")]
    ResellerIssue,
    #[serde(rename = "reseller.topup")]
    ResellerTopup,
    #[serde(rename = "reseller.revoke")]
    ResellerRevoke,
    #[serde(rename = "reseller.revoke.cascade")]
    ResellerRevokeCascade,
    #[serde(rename = "package.release")]
    PackageRelease,
}

impl Capability {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LicenseIssue => "license.issue",
            Self::LicenseRenew => "license.renew",
            Self::LicenseMigrate => "license.migrate",
            Self::LicenseRevoke => "license.revoke",
            Self::LicenseRevokeAny => "license.revoke.any",
            Self::CatalogPublish => "catalog.publish",
            Self::ResellerIssue => "reseller.issue",
            Self::ResellerTopup => "reseller.topup",
            Self::ResellerRevoke => "reseller.revoke",
            Self::ResellerRevokeCascade => "reseller.revoke.cascade",
            Self::PackageRelease => "package.release",
        }
    }

    pub fn from_str_strict(s: &str) -> Option<Self> {
        match s {
            "license.issue" => Some(Self::LicenseIssue),
            "license.renew" => Some(Self::LicenseRenew),
            "license.migrate" => Some(Self::LicenseMigrate),
            "license.revoke" => Some(Self::LicenseRevoke),
            "license.revoke.any" => Some(Self::LicenseRevokeAny),
            "catalog.publish" => Some(Self::CatalogPublish),
            "reseller.issue" => Some(Self::ResellerIssue),
            "reseller.topup" => Some(Self::ResellerTopup),
            "reseller.revoke" => Some(Self::ResellerRevoke),
            "reseller.revoke.cascade" => Some(Self::ResellerRevokeCascade),
            "package.release" => Some(Self::PackageRelease),
            _ => None,
        }
    }
}

/// Product scope matching shared by operational and reseller certs: `*`, exact match, or `prefix:*`.
pub struct ProductScope;

impl ProductScope {
    pub fn matches(scope: &[String], product_id: &str) -> bool {
        for pattern in scope {
            if pattern == "*" || pattern == product_id {
                return true;
            }
            if let Some(prefix) = pattern.strip_suffix(":*")
                && product_id.starts_with(prefix)
                && product_id[prefix.len()..].starts_with(':')
            {
                return true;
            }
        }
        false
    }
}
