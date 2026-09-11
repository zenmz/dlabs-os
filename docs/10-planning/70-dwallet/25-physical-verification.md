# Reserve, Assay, Custody, Allocation, dan Proof-of-Reserve

> Bagian dari klaster [`README.md`](README.md).

## Koreksi konsep “uji 24K”

`24K` tidak cukup presisi dan tidak berlaku untuk silver. DWallet menyimpan:

- `gross_mass_mg` — massa bruto integer;
- `fineness_ppm` — kemurnian parts-per-million;
- `fine_milligram` — kuantitas saldo yang eligible setelah aturan rounding;
- `asset_spec_id` — metal, minimum fineness, standard, jurisdiction, redemption
  form, dan precision.

Contoh: gold 995+ dan silver 999+ dapat menjadi spesifikasi berbeda. Nilai
minimum final ditetapkan `AssetSpec` dan SOP assay yang disetujui
custodian/assayer/auditor.

### `AssetSpec` — registry kanonik DLabs

`AssetSpec` **bukan** didefinisikan pool sendiri-sendiri — ini registry
kanonik yang diterbitkan dan ditandatangani DLabs (signed, versioned),
pola yang sama dengan
[`DlabsFeePolicy`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang):
DLabs publish, pool **memilih/mengadopsi** entri yang sudah ada saat
genesis, bukan mengarang spesifikasi sendiri.

```text
AssetSpec {
  asset_spec_id,
  metal,                 // gold | silver
  minimum_fineness_ppm,
  standard,               // mis. LBMA Good Delivery
  jurisdiction,
  redemption_form,        // bar | coin | grain, dst
  precision_fine_mg,       // unit minimum, rounding rules
  version,
  supersedes_spec_ref?,
  DLabs_signature
}
```

Ini menjawab kenapa exchange lintas-pool bisa mensyaratkan `asset_spec_id`
sama (lihat
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#batas-v1)): dua
pool independen cocok bukan karena kebetulan, tapi karena keduanya
merujuk entri registry DLabs yang sama.

**Supersede bersifat forward-only, tidak mengreklasifikasi saldo lama.**
`supersedes_spec_ref` menandai revisi (mis. klarifikasi standar assay), tapi
lot/allocation/saldo yang sudah mint tetap menunjuk `asset_spec_id` versi yang
berlaku saat itu — tidak ada saldo yang diam-diam dipindah ke spec baru.
Exchange lintas-pool tetap butuh `asset_spec_id` yang **sama persis** di kedua
sisi; kalau satu pool mengadopsi spec versi baru dan yang lain belum, keduanya
merujuk id berbeda dan exchange langsung ditolak (bukan dipaksa cocok). Migrasi
saldo ke spec baru, kalau memang diinginkan, adalah keputusan governance pool
eksplisit — bukan efek samping otomatis publikasi versi.

## Objek reserve

Objek-objek di bawah (`ReserveLotAttestation`, `CustodyTransferCertificate`,
dst) adalah **dokumen digital** yang ditandatangani custodian/assayer —
bukan klaim `fine_mg`. Custodian dan assayer tidak punya wallet dari sign
dokumen ini; fee jasa mereka default fiat/off-ledger, lihat
[`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#custodian-dan-assayer--dokumen-digital-bukan-wallet).

**Siapa pegang bukti fisik (foto, assay report) yang dirujuk
`assay_report_hash`**: **custodian**, sebagai perluasan alami dari
tanggung jawab custody fisik yang sudah mereka pegang — bukan pool network
dan bukan DLabs. Infra P2P yang ada (`DocStore` Automerge dibatasi 256KB/
value, bukan untuk blob besar) memang tidak didesain menyimpan file
sebesar itu. Ledger/DocStore cuma menyimpan **hash**-nya — itu sudah
otomatis replikasi ke semua peer pool karena bagian attestation biasa, dan
cukup untuk verifikasi integritas siapa pun yang dapat salinan filenya.
File asli ditarik **on-demand** lewat protokol blob transfer P2P yang
sudah ada (`dlabsos/p2p/blob/0`) sebagai convenience opsional — bukan
bagian spec inti DWallet, dan tidak direplikasi otomatis ke semua peer.
Syarat backup/redundansi dokumen ini ada di
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#disaster-recovery).

Meski transportnya opsional, **kemampuan custodian menyediakan file saat
diminta audit tidak opsional**: kalau custodian tidak bisa menghasilkan
dokumen yang cocok dengan `assay_report_hash` saat audit terjadwal/ad-hoc,
lot terkait di-`quarantined` dan masuk incident flow yang sama dengan
re-assay yang tidak cocok (lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#custodianassayer-incident)).
Hash yang tak bisa diverifikasi terhadap dokumen apa pun diperlakukan sebagai
bukti yang hilang, bukan diasumsikan valid.

### `ReserveLotAttestation`

```text
lot_id, asset_spec_id, bar_or_package_serials,
gross_mass_mg, fineness_ppm, fine_milligram,
assay_method, assay_report_hash, assayer_cert_ref,
custodian_id, vault_location_ref, custody_status,
received_at, signatures[assayer,custodian,allocation_authority]
```

`custody_status`: `pending_assay`, `eligible`, `bonded`, `quarantined`,
`in_transfer`, `redeemed`, `lost_or_disputed`.

**`bonded` (2026-07-29)** — lot yang sedang mengunci `QuorumBond`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)),
diset oleh action `bond_lock` dan dilepas balik ke `eligible` oleh
`bond_release`, atau dipindah ke kredit kompensasi via `bond_slash`. Nilai
ini adalah penegak mekanis invariant #2 (bonded reserve dikecualikan dari
`eligible_reserve_fine_mg`,
[`05-design-invariants.md`](05-design-invariants.md#2-reserve-dan-liability)):
tanpa nilai enum terpisah, lot yang sudah dikunci sebagai bond tetap
tercatat `eligible` dan ikut terhitung dobel di `ReserveLiabilityCheckpoint`
(§Proof-of-reserve di bawah) — satu lot menopang dua klaim sekaligus.
`custody_status = bonded` **tidak eligible untuk fulfillment redemption**
(setara `quarantined`/`in_transfer` untuk keperluan itu, lihat
[`50-redemption.md`](50-redemption.md#physical-redemption-holder)) — pemilihan lot
oleh custodian **wajib** memfilter hanya `custody_status = eligible`.

### `ReserveAllocation`

```text
allocation_id, lot_id, issuer_id, asset_spec_id,
allocated_fine_mg, issued_liability_fine_mg,
active_lock_fine_mg, status, sequence,
signatures[allocation_authority,custodian]
```

Mint merujuk `allocation_id`, bukan hanya `lot_id`. Registry allocation bersifat
global untuk satu custody network sehingga satu reserve tidak dapat di-mint dua
kali oleh issuer berbeda.

`issued_liability_fine_mg` adalah current backing requirement, bukan counter
cumulative. Mint menaikkannya, redemption commit menurunkannya, dan exchange
same-spec memindahkannya source→destination bersama liability.

## Pipeline deposit

```mermaid
flowchart LR
    Receive[Receive + chain of custody]
    Authenticate[Authenticity checks]
    Assay[Mass + fineness assay]
    Quarantine[Quarantine until approved]
    Lot[ReserveLotAttestation]
    Allocate[ReserveAllocation]
    Mint[Issuer mint up to allocation remainder]

    Receive --> Authenticate --> Assay --> Quarantine --> Lot --> Allocate --> Mint
```

SOP wajib mencakup segregasi tugas, calibrated equipment, foto/serial evidence,
sample retention bila relevan, dual control vault, inventory count, exception
handling, dan insurance.

## Proof-of-reserve yang jujur

Kriptografi membuktikan integritas pernyataan, bukan keberadaan logam. Sistem
menerbitkan `ReserveLiabilityCheckpoint` periodik:

```text
checkpoint_id, asset_spec_id, reserve_root,
allocation_root, liability_root,
eligible_reserve_fine_mg, total_liability_fine_mg,
active_lock_fine_mg, coverage_ratio_ppm,
bonded_reserve_fine_mg, bond_lot_refs_root,
cutoff_sequence_by_issuer, exceptions[],
signatures[custodian,allocation_authority,auditor]
```

Coverage di bawah 100%, stale checkpoint, atau unresolved exception melewati
threshold otomatis menyuspend mint dan exchange terkait.

**Bond lot wajib masuk scope rekonsiliasi fisik (2026-07-29).** Karena lot
`custody_status = bonded` dikecualikan dari `eligible_reserve_fine_mg` (#2),
ia otomatis di luar angka `eligible_reserve` yang direkonsiliasi checkpoint
ini — tapi itu bukan alasan ia luput dari verifikasi fisik. Tanpa kewajiban
eksplisit, auditor bisa menandatangani coverage 100% tanpa pernah
memverifikasi lot yang menopang `QuorumBond` benar-benar ada, membuat
jaminan ekonomi bond (`cap ≤ min(bond)`,
[`05-design-invariants.md`](05-design-invariants.md#10-exposure-cap-dan-bond-coverage))
hampa kalau bond fiktif. `bonded_reserve_fine_mg` (total fine_mg lot
`bonded`) dan `bond_lot_refs_root` (Merkle root referensi lot bond, sejajar
`reserve_root`) **wajib** direkonsiliasi auditor dengan akses fisik yang
sama seperti lot `eligible` (§Proof-of-reserve di atas) — bond yang lotnya
tak dapat diverifikasi fisik saat audit terjadwal/ad-hoc diperlakukan sama
dengan lot `eligible` yang gagal verifikasi: masuk incident flow
([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#custodianassayer-incident)),
bukan dianggap valid karena "di luar `eligible_reserve`".

Gap "kriptografi tidak membuktikan keberadaan logam" itu dijembatani oleh
manusia, bukan mekanisme digital tambahan: auditor **independen** dari
custodian/assayer, dengan **akses fisik langsung** ke vault, jadwal audit
yang tidak sepenuhnya bisa ditebak, dan hak member memicu audit ad-hoc —
lihat
[§Independensi dan akses fisik auditor](20-trust-architecture.md#independensi-dan-akses-fisik-auditor)
di `20-trust-architecture.md`.

**Merkle proof-of-reserve self-verifiable per holder (2026-07-27).**
Sejauh ini holder cuma bisa *mempercayai* bahwa `ReserveLiabilityCheckpoint`
mencerminkan saldonya dengan benar — verifikasi independennya bergantung
auditor pihak ketiga. `reserve_root`/`liability_root` di atas dan
`account_state_root` di `PoolCheckpoint`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
didefinisikan eksplisit sebagai **Merkle tree**, bukan sekadar hash agregat,
supaya mendukung inclusion proof per-leaf:

```text
ReserveInclusionProof {
  checkpoint_ref,
  account_id,
  claimed_balance_fine_mg,
  merkle_path[],
  root_ref            // harus cocok liability_root di checkpoint yang sama
}
```

Holder (siapa pun yang tahu `account_id`-nya sendiri) bisa meminta proof
ini dari issuer/wallet service kapan saja dan memverifikasinya sendiri
secara lokal — hash `merkle_path` sampai `root_ref`, cocokkan dengan root
yang sudah ditandatangani di `ReserveLiabilityCheckpoint`/`PoolCheckpoint`
— tanpa perlu mempercayai laporan auditor mana pun. Ini beda kelas dari
`monitor_signature` (korroborasi pihak ketiga atas keseluruhan checkpoint):
inclusion proof adalah bukti matematis yang **self-verifiable** oleh
holder itu sendiri untuk klaim spesifik miliknya.

**Residual risk.** Inclusion proof cuma membuktikan konsistensi *ledger*
— bahwa angka `fine_mg` tertentu benar tercatat di bawah root yang
disepakati — bukan keberadaan logam fisik di baliknya. Gap "kriptografi
tidak membuktikan logam" di paragraf atas **tetap** cuma ditutup manusia
(auditor akses fisik), bukan oleh mekanisme ini; proof ini menutup
ketergantungan pada laporan pihak ketiga untuk *bagian ledger*-nya saja.

### Mint authorization

Mint bukan sekadar entry issuer. Ia wajib membawa `MintAuthorization` yang
menunjuk exact allocation remainder, exact metal credits (termasuk fee DLabs
gram-native default), fiat fee billing refs bila pool memilih mode opsional,
policy hash, dan signature allocation authority + issuer. Jumlah seluruh
metal credit mint harus sama dengan kenaikan `issued_liability_fine_mg`;
fiat fee (mode opsional) tidak menciptakan atau mengurangi supply.

## Migrasi custodian/vault

Tidak ada re-mint dan tidak ada “warisan tanggung jawab” implisit.

1. Lot masuk `in_transfer`; mint/redeem baru terhadap lot dibekukan.
2. Custodian lama attest inventory keluar.
3. Custodian baru menerima, menghitung, dan bila perlu re-assay.
4. Kedua custodian + allocation authority menandatangani
   `CustodyTransferCertificate`.
5. `ReserveLotAttestation` memperoleh custody version baru; `lot_id` dan
   allocation historis tetap.
6. Auditor merekonsiliasi sebelum status kembali `eligible`.

Jika hasil kuantitas berbeda, shortfall masuk incident flow; tidak boleh ditutup
melalui edit/delete histori.

## Model kepemilikan fisik

Default v1 adalah kepemilikan pecahan pada **segregated pool of lots**, bukan
bar serial tertentu per holder. TrustDirectory menjelaskan pemilik wallet,
sedangkan PoolLedger + ReserveAllocation menjelaskan bagian fine mass yang
menjadi backing seluruh balance.
