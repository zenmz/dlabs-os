**Port status (Rust):** one `store` key and one `operational` key per node are ported
(`crates/dlabs-keyvault` envelopes, `POST /store-key` and `POST /seller/key`); the PIN flow and the
device-secret resolver are not ported yet — they belong with the unlock UI (S4.8).

# DMarket: single store key, PIN unlock, Root ceremony in the workspace (plan)

Plan to narrow the DLabs store signing path to one key and one long-lived cert, add a PIN unlock tier to the KeyVault, run the Root ceremony from the workspace without device separation, and verify community-store issuers. Nothing here is implemented; running behavior is in [`00-reference/60-licensing/`](../00-reference/60-licensing/README.md). Read before touching `app/KeyVault/`, `app/Licensing/Cert/`, `CertResolver`, `ChainVerifier`. Market-side design (stores, tiers, submission): [`plugins/DMarket/docs/47-store-identity-trust-tiers-and-submission.md`](../../plugins/DMarket/docs/47-store-identity-trust-tiers-and-submission.md).

## Goals

- Publishing is one action, one unlock, one operator.
- Root stays off the daily path.
- Routine unlock is short; the passphrase remains for recovery and high-risk actions.

## 1. One store key, one cert

| Concern | Running now | Plan |
|---|---|---|
| Keys on the publish path | operational-admin + release-signer, two passphrases | one key, one unlock |
| Cert | `OperationalSignerCert` + `ReleaseSignerCert` | one cert carrying the operational capabilities and `package.release` |
| Cert validity | `notAfter` required int | about 10 years; a convention, not a schema guarantee |
| Root | threshold ceremony per cert | `valid_until = null`; acts only for cert issue/revoke/rotate and verified badges |
| Existing certs | valid | stay valid and are not revoked; events verify against the cert valid at `issued_at` |

Verifier changes (kernel code, multi-pass review):

- `CertResolver::resolveReleaseSigner()` also accepts an operational cert that holds `package.release`; `resolve()` still never returns a `ReleaseSignerCert`.
- `Capability` stays a closed enum; no new strings.

Accepted consequence: a compromised signing machine can sign both sales and releases. Controls that remain: one operator, trusted packages only on the issuer device ([`11-key-protection.md`](../00-reference/60-licensing/11-key-protection.md#local-signing-boundary)), and PIN never accepted for cert revoke, rotate or export.

## 2. Root ceremony without device separation

- Root holders need no separate offline devices in this phase. The ceremony runs in the workspace; the signing of a Root share is a local-signer domain operation (passphrase only, never PIN) that builds its own canonical payload. No arbitrary-sign endpoint exists.
- The baked `RootPolicy` threshold is untouched.
- Root acts rarely: the store cert once, each verified badge, revocation, rotation.
- Tier-2 recovery export of a Root share stays ([`11-key-protection.md`](../00-reference/60-licensing/11-key-protection.md#backup-and-device-replacement)).

Accepted consequences:

- Root and store key on one device are one trust level; a compromised workstation can issue certs and badges.
- The Root passphrase is typed in the workspace, so a same-origin plugin on that machine could read it. This is the exposure `LICENSING_INSECURE_UI_BOOTSTRAP` marks today; it relies on the privileged-workstation control and does not change this design.

## 3. PIN unlock

A key has two envelopes over the same seed: the existing passphrase envelope (recovery) and a PIN envelope (routine).

```text
PinEnvelope { format_version, key_role, network_id, public_key,
  kdf:    { algorithm: "argon2id", salt, memory_kib, iterations, parallelism },
  cipher: { algorithm: "xchacha20-poly1305", nonce, ciphertext } }

password_input = UTF8(pin) || 0x00 || UTF8(platform_namespace) || 0x00
              || UTF8(machine_id) || 0x00 || device_secret
```

| Rule | Value |
|---|---|
| PIN | 6 or more digits |
| `device_secret` | 32 random bytes in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service), one per key |
| No credential store | PIN is not offered; passphrase only |
| Failures | 5 consecutive: exponential delay; 10: `device_secret` is deleted, the PIN envelope is unrecoverable, passphrase required |
| Enrollment | needs a passphrase unlock; passphrase change does not touch the PIN envelope; PIN change rewrites only the PIN envelope; PIN removal deletes the envelope and `device_secret` |
| Scope | every hot-key role; never `root-share` |
| Never accepted for | cert revoke, cascade, rotate, key export, PIN enrollment |
| After unlock | both paths yield the same `UnlockedKey`; idle lock stays 15 minutes |

- `device_secret` access uses per-OS adapters like `App\KeyVault\MachineId`; no POSIX tools through a shell (cross-OS rule).
- Deleting `device_secret` is the lockout: a counter in a file could be reset by copying the file, a deleted credential cannot.

Residual risk: if the envelope file and `device_secret` both leak, a 6-digit PIN falls to offline brute force (10^6 Argon2id evaluations). The PIN tier is convenience, not strength.

## 4. Community-store issuers & `auto_issue_free`

Stores without a Root chain sell with their own `store` key in `KeyVault` (never the community CA `ca.rs` key or `p2pd` `identity.key`). The kernel gains a second issuer type; market behavior is in the package doc linked above.

- It verifies only against store keys the buyer explicitly trusts (or Verified/DLabs-reviewed stores), and only for products that store published.
- Invariant: a store-issued entitlement never satisfies `RequireLicense` for a Root-chain product or the core gate.
- Invariant: without the buyer's trust record for the store key, verification fails closed.
- Product ids used by Root-chain products are reserved; the kernel rejects community products that claim them.
- The Root chain, baked genesis `RootPolicy` and `ChainVerifier` steps for Root-chain events are unchanged.
- **Free-offer auto-issuance (`auto_issue_free`):** Each store may hold a restricted `auto_issue_free` subkey/delegation signed by its `store` key and kept available to the running node without a PIN prompt. The verifier MUST reject any `auto_issue_free` signature on an offer with `amount_minor > 0` or on `PackageRelease` / `ProductDefinition` / `VendorOffer` objects.

## 5. Flows

### Trust chain

```mermaid
flowchart TB
    Root["Root council<br/>valid_until = null<br/>cert issue / revoke / rotate, badges"]
    Cert["Store cert<br/>operational capabilities + package.release<br/>notAfter about 10 years"]
    Key["Store key<br/>passphrase envelope + PIN envelope"]
    Obj["ProductDefinition, VendorOffer<br/>PackageRelease, license events"]
    Buyer["Buyer node<br/>baked genesis RootPolicy"]
    Root -->|"threshold signatures, once"| Cert
    Cert --> Key
    Key -->|"one Publish action"| Obj
    Obj -->|"verified back to Root"| Buyer
```

### One-time bootstrap

```mermaid
sequenceDiagram
    participant Op as Operator window
    participant L as Local signer (KeyVault)
    participant R as Governance window (Root)
    participant M as Mesh
    Op->>L: generate store key + passphrase (14+ chars)
    Op->>L: enroll PIN (device_secret into the OS credential store)
    L-->>Op: public key
    Op->>R: cert request (public key only)
    R->>R: threshold signatures over the cert
    R-->>Op: signed store cert
    Op->>M: publish cert on the governance feed
    Op->>L: test-unlock with PIN
```

### Unlock

```mermaid
flowchart TD
    A([Unlock requested]) --> B{PIN envelope enrolled?}
    B -- no --> P[Ask passphrase]
    B -- yes --> C[Ask PIN]
    C --> D{"PIN + machine_id + device_secret opens the envelope?"}
    D -- yes --> U([Key unlocked, idle lock 15 min])
    D -- no --> E[failure count + 1]
    E --> F{count}
    F -- "under 5" --> C
    F -- "5 to 9" --> G[exponential delay] --> C
    F -- "10 or more" --> H["delete device_secret: PIN envelope unrecoverable"] --> P
    P --> Q{passphrase correct?}
    Q -- yes --> U
    Q -- no --> R[existing back-off] --> P
    U --> S{"High-risk action?"}
    S -- yes --> P
    S -- no --> Z([Proceed])
```

### Key leak

```mermaid
flowchart TD
    A([Key leak suspected]) --> C[Root threshold signs the cert revocation]
    C --> D[Revocation spreads on the public feed]
    D --> E[Buyers stop trusting new events from that cert]
    E --> F[Generate a new store key and cert, one ceremony]
    F --> G[Enroll the PIN again]
```

## Rejected alternatives

| Alternative | Why not |
|---|---|
| PIN as the only wrapping | A leaked envelope would fall to offline brute force of at most 10^6 guesses. |
| Longer session unlock instead of a PIN | The idle lock already keeps the key in memory for 15 minutes; lengthening it widens that window. |
| One key for Root and the store | A lost or compromised machine could issue unlimited certs; Root keeps its own key and acts rarely. |
| Nullable cert `notAfter` | Changes canonical encoding and verifier for no gain over a long fixed validity. |
| Kernel-owned unlock dialog | Touches the kernel for one package; plugins already take the passphrase in the workspace. |

## Open items

- The local-sign operation for Root shares in the workspace.
- Whether the Root threshold stays 2-of-3.
- Credential-store availability on headless Linux.
