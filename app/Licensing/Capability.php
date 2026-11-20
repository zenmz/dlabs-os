<?php

namespace App\Licensing;

/** Closed capability vocabulary; verifiers reject unknown strings (fail-closed). `reseller.revoke.cascade` mode `all` is valid only via direct root threshold signature, never via cert delegation. */
enum Capability: string
{
    case LicenseIssue = 'license.issue';
    case LicenseRenew = 'license.renew';
    case LicenseMigrate = 'license.migrate';
    case LicenseRevoke = 'license.revoke';
    case LicenseRevokeAny = 'license.revoke.any';
    case CatalogPublish = 'catalog.publish';
    case ResellerIssue = 'reseller.issue';
    case ResellerTopup = 'reseller.topup';
    case ResellerRevoke = 'reseller.revoke';
    case ResellerRevokeCascade = 'reseller.revoke.cascade';
    case PackageRelease = 'package.release';
}
