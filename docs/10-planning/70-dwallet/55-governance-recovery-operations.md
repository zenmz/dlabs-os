# TrustNet Governance, Recovery, Incident, dan Operasi

> Bagian dari klaster [`README.md`](README.md).

## Governance pool

Perubahan high-risk membutuhkan proposal, review period, approval quorum,
effective sequence, dan signed directory notice:

- founder/introducer rule;
- membership/binding signer;
- issuer/custodian/assayer;
- asset spec;
- **mode settlement** pool (gram-native default vs pindah ke mode fiat
  opsional) — bukan nominal `DlabsFeePolicy` itu sendiri, yang ditetapkan
  sepihak DLabs (lihat
  [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang));
  billing certificate;
- cert validity period dan threshold auto-renewal Root CA (lihat
  [`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert));
- settlement/recovery key;
- redemption/sweep threshold.

## Member dan wallet recovery

### Nama/contact berubah

Member menerbitkan signed profile update; issuer sign version baru; seluruh pool
sync. Wallet binding tetap jika owner sama.

### Device/spend key hilang

- account dibekukan;
- minimal 2 guardian member aktif mengonfirmasi pemilik;
- issuer/recovery quorum memeriksa binding history;
- cooling-off dan pool notice;
- binding version baru + spend key baru;
- key lama retired, balance tetap.

### Member meninggal/tidak dapat bertindak

Aset emas bersifat warisan, jadi jalur ini didefinisikan konkret — bukan cuma
"ikut succession policy". Ada dua kemungkinan, keduanya menghasilkan **recovery
event** yang visible di directory, bukan transfer biasa yang menyamarkan asal.

**Jalur A — beneficiary terdaftar (`SuccessionDirective`).** Member boleh
mendaftarkan penerima saat wallet creation atau kapan pun setelahnya, dirujuk
`succession_ref` di [`RecoveryPolicy`](32-wallet-mechanism.md#recoverypolicy-dan-pendaftaran-guardian):

```text
SuccessionDirective {
  directive_id,
  account_id,
  beneficiary_member_id,   // wajib member aktif yang dikenal pool
  beneficiary_account_id?,  // account MILIK beneficiary; boleh kosong saat pendaftaran
  trigger: death | incapacity,
  guardian_quorum_required,
  cooling_off_hours,        // biasanya lebih panjang dari recovery biasa
  version,
  member_signature,
  issuer_signature
}
```

Saat trigger diklaim: guardian quorum + governance mengonfirmasi kejadian
(bukti kematian/incapacity bersifat off-protocol — akta, keterangan resmi —
diverifikasi manusia karena pool identity-known), cooling-off panjang berjalan
dengan notice ke seluruh pool (memberi ruang sanggahan), lalu issuer
mengeksekusi `recovery_adjustment` yang memindahkan **saldo** ke account milik
beneficiary. Beneficiary wajib sudah/segera jadi member aktif — tidak ada
pewarisan ke identity anonim.

**Waris = akun baru + pindah saldo, bukan akun almarhum berganti pemilik
(2026-08-21).** `account_id` adalah `sha256("dlabsos-dwallet-account-v1" ‖
wallet_master_pubkey)` ([`12-wallet-creation.md`](12-wallet-creation.md#pembentukan-identifier)),
dan relasi itu **invariant mutlak yang selalu dicek**, bukan cuma saat
pembuatan. Beneficiary tidak pernah menguasai `master_key` almarhum, jadi
menyerahkan account lama kepadanya berarti salah satu dari dua hal buruk:
`account_id` tidak lagi cocok dengan master pubkey binding (invariantnya
patah, dan setiap verifier yang menegakkannya akan menolak seluruh akun
hasil waris), atau kendali kriptografisnya menggantung tanpa pemilik. Karena
itu:

1. **Beneficiary membuka account sendiri** lewat alur normal
   [`12-wallet-creation.md`](12-wallet-creation.md) — master/spend/recovery
   key miliknya, `account_id` miliknya. Kalau `beneficiary_account_id` masih
   kosong saat trigger, eksekusi berhenti di `pending_beneficiary_account`
   dan menunggu account itu ada; issuer **tidak** menebak account tujuan.
2. **Account almarhum tidak pernah berpindah tangan.** Ia masuk status
   `frozen_succession`, dikosongkan lewat satu `recovery_adjustment`, lalu
   binding-nya `retired`. Riwayat transaksinya tetap utuh dan tetap
   teratribusi ke almarhum — justru itu yang diinginkan pool identity-known.
3. **`AccountSuccessionLink`** menjaga riwayat tetap bisa ditelusuri lintas
   dua identitas — inilah yang mencegah "waris = riwayat pecah":

```text
AccountSuccessionLink {
  link_id,
  pool_id,
  predecessor_account_id,   // account almarhum, kini retired
  successor_account_id,     // account beneficiary
  predecessor_member_id,
  successor_member_id,
  directive_ref,             // SuccessionDirective, atau keputusan adjudikasi Jalur B
  recovery_tx_ref,           // recovery_adjustment yang memindahkan saldo
  created_at,
  issuer_signature
}
```

Link ini masuk TrustDirectory dan dapat di-resolve **dua arah**, sehingga UI
holder, auditor, dan penelusuran riwayat dapat melompati batas identitas tanpa
seorang pun perlu melanggar invariant `account_id`.

Lima penjaga `recovery_adjustment` suksesi (status sumber, tujuan persis,
seluruh saldo, sekali pakai, atomik dengan retire+link) ditegakkan **node**,
bukan konvensi issuer — lihat §Action v1 dan aturan validasi #18 di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node).

Karena account beneficiary lahir lewat alur normal, ia otomatis mewarisi
kewajiban yang sama dengan wallet lain: backup + test restore, `RecoveryPolicy`
sendiri, dan pemicu `HolderNoticeChannel` untuk `key_rotate` berikutnya
([`12-wallet-creation.md`](12-wallet-creation.md#kanal-notifikasi-independen-2026-07-27)).
Notice suksesi sendiri dikirim ke seluruh pool sebagai directory event, bukan
diam-diam.

**Jalur B — tanpa beneficiary terdaftar.** Saldo `frozen`, tidak hangus dan
tidak diambil pool/DLabs. Klaim ahli waris ditempuh lewat **pool succession
policy** yang wajib dipublikasikan tiap pool (bagian governance, lihat
§Governance pool): governance root mengadjudikasi klaim berdasarkan bukti
hukum off-protocol + pengetahuan komunitas, dengan review period dan
transparansi directory. Hasilnya **bentuknya sama persis dengan Jalur A** —
ahli waris membuka account sendiri, saldo pindah lewat satu
`recovery_adjustment`, account almarhum ditutup, `AccountSuccessionLink`
terbit — bedanya cuma dasar otorisasinya: keputusan adjudikasi governance
(dirujuk sebagai `directive_ref`), bukan `SuccessionDirective` yang
ditandatangani almarhum semasa hidup. Bukan mint/redeem baru.
Escheat/penanganan saldo yang tak pernah diklaim ditetapkan pool policy, bukan
default protokol — DWallet **tidak** menyita otomatis.

Kedua jalur memakai `recovery_adjustment` yang **hanya** boleh via recovery
certificate ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#action-v1)),
sehingga tidak bisa dipakai menutup selisih biasa dan selalu terekam sebagai
recovery event.

**Konsekuensi pada pool ber-bond:** `recovery_adjustment` suksesi dihitung
**gross** ke `at_risk_fine_mg` seperti transaksi lain (§Trigger checkpoint
berbasis exposure, [`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)).
Warisan besar karena itu bisa masuk `HeldForCoverage` dan menempuh jalur
high-value #17 — tidak ada pengecualian diam-diam untuk recovery. Ini disengaja:
pemindahan saldo terbesar di protokol ini tidak boleh justru jadi satu-satunya
yang lolos dari cap.

## Issuer fork/key compromise

1. Monitor mendeteksi duplicate sequence/conflicting block.
2. Issuer `suspended`; transaksi baru berhenti.
3. Operational cert dicabut.
4. Governance root pool menetapkan last uncontested checkpoint (prosedur di
   bawah).
5. Recovery certificate menetapkan successor key/issuer dan epoch baru.
6. Seluruh member menerima incident notice.

### Siapa memilih checkpoint, dan bagaimana

"TrustNet governance" yang disebut di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)
dan [`35-transaction-protocol.md`](35-transaction-protocol.md#fork) untuk fork
**intra-pool** adalah **governance root pool** (M-of-N multisig, lihat
§Kontinuitas Root CA dan governance root) — **bukan** Root CA DLabs. Root CA
tidak ikut memilih chain sah pool; itu urusan internal pool. DLabs cuma
relevan kalau fork sudah terlanjur memengaruhi `SettlementCommit` lintas-pool
(lihat [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#failure-semantics)).

Prosedur seleksi bersifat deterministik-dengan-atestasi, bukan voting bebas:

1. **Kumpulkan** semua block conflicting yang tertandatangani issuer untuk
   `(ledger_epoch, sequence)` yang sama — semuanya immutable, tidak dihapus.
2. **Cari sequence tertinggi yang masih uncontested** — yaitu block terakhir
   yang punya *tepat satu* versi tertandatangani sah dan tidak punya sibling
   konflik. Semua transaksi di atas titik itu (di cabang mana pun) dianggap
   belum final.
3. **Korroborasi lintas-replika**: checkpoint kandidat harus cocok dengan
   salinan yang sudah direplikasi ke auditor/monitor dan member lain sebelum
   fork terjadi — replika independen ini yang mencegah issuer yang kompromi
   "memilih" cabang yang menguntungkannya.
4. **Governance root menandatangani `ForkResolution`**:

```text
ForkResolution {
  pool_id,
  forked_issuer_id,
  contested_from_sequence,     // titik pertama cabang berpisah
  last_uncontested_checkpoint_ref,
  successor_issuer_id,
  new_ledger_epoch,
  auditor_attestation_refs[],   // korroborasi independen
  reason,
  governance_root_signatures[], // M-of-N quorum
  created_at
}
```

Epoch baru menunjuk `last_uncontested_checkpoint_ref` sebagai basis (sequence
mulai dari nol per epoch, lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#block)). Transaksi di
cabang contested yang di atas checkpoint **tidak dihapus** tapi tidak
diberlakukan; holder yang terdampak dapat re-submit intent yang belum final ke
epoch baru (idempoten lewat `intent_id`). Seluruh member menerima incident
notice berisi `ForkResolution` sehingga bisa memverifikasi sendiri kenapa suatu
cabang menang.

### External checkpoint anchoring (2026-07-27)

Prosedur seleksi checkpoint di atas sepenuhnya bergantung korroborasi
**internal** network (replika auditor/monitor yang sudah dikenal pool).
Kalau seluruh replika independen itu ikut berkolusi atau dipaksa bersamaan
dengan governance root, "korroborasi lintas-replika" pada langkah 3 di atas
tidak lagi jadi penahan — tidak ada saksi di luar network yang bisa
menyanggah klaim quorum tentang sejarah checkpoint mana yang "sudah pernah
ada".

`external_anchor_ref?`/`ExternalAnchorCommitment` (lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
menutup celah itu: begitu sebuah `PoolCheckpoint` sudah dibundel ke merkle
root dan dipublikasikan ke chain publik immutable, keberadaannya pada
titik waktu itu punya bukti yang tidak bergantung kesaksian siapa pun di
dalam network DWallet. Efeknya ke `ForkResolution`:

- Kalau `last_uncontested_checkpoint_ref` kandidat yang diajukan quorum
  ternyata **lebih lama** (menunjuk sequence sebelum) checkpoint yang
  sudah ter-anchor, itu adalah sinyal kuat percobaan rewrite sejarah —
  siapa pun (termasuk pihak di luar network yang punya salinan anchor
  publik) dapat membuktikan checkpoint yang lebih baru itu memang pernah
  eksis sebelum `ForkResolution` diterbitkan, independen dari kesaksian
  governance root pool yang sedang mengajukan resolusi.
- Governance root **tetap** berwenang menandatangani `ForkResolution`
  (mekanisme adjudikasi tidak berubah) — anchoring menambah satu sumber
  bukti publik yang bisa dipakai member/auditor untuk menyanggah resolusi
  yang mencurigakan, bukan mengganti siapa yang berwenang memutuskan.

**Residual risk jujur.** Anchoring tidak mencegah kolusi *sebelum*
checkpoint sempat di-anchor — masih ada window antar-anchor (lihat cadence
di tabel B [`60-open-questions.md`](60-open-questions.md#b-default-prototype))
di mana quorum yang berkolusi tetap bisa merekayasa checkpoint yang belum
sempat dipublikasikan keluar network. Anchoring juga tidak menggantikan
`ForkResolution` atau `monitor_signature` — ia cuma menambah satu sumber
bukti yang tidak bisa dinegosiasikan quorum manapun, menaikkan biaya
rewrite retroaktif, bukan menghilangkan kemungkinan kolusi sepenuhnya.

### Quorum bond dan slashing (2026-07-27)

Anggota `quorum_members` (`IssuerQuorumCert` maupun
`SettlementOperatorQuorumCert`, lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
saat ini cuma bertaruh reputasi/status operational cert — kalau
berkolusi melakukan equivocation, konsekuensi finansial (kalau ada) baru
datang lewat proses hukum belakangan, terpisah dari protokol itu sendiri.
`QuorumBond` opsional membuat **trigger** konsekuensi itu langsung dan
deterministik (walau distribusinya diadjudikasi — lihat §Kemana bond mengalir).

**Skemanya tunggal, dan tinggal di `30-asset-chain-schema.md`**
([§Issuer quorum dan leader lease](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
— termasuk `custody_network_id` yang wajib sama dengan pool yang dicover.
Dokumen ini memegang **prosedurnya** (trigger, adjudikasi, distribusi), bukan
salinan kedua skemanya; pembagian yang sama dipakai `LedgerTransaction` (skema
di `30-…`, contoh pemakaian di `40-…`). Menyalin skema ke dua tempat sudah
sekali membuat keduanya menyimpang — jangan diulang.

**Trigger slash — hanya fork evidence, bukan missed-heartbeat.** Slashing
otomatis hanya terjadi kalau `fork_evidence` terkonfirmasi: dua block/commit
valid dengan `leader_id` berbeda pada `lease_seq` yang sama (equivocation).
Missed-heartbeat semata **tidak pernah** memicu slash — silence itu ambigu
(bisa cuma mati listrik atau partisi jaringan biasa), sedangkan equivocation
adalah bukti kompromi yang jelas; pemisahan ini sama dengan yang sudah ada
di §Issuer leadership transition di atas ("silence ambigu vs equivocation
adalah bukti jelas"). Menghukum downtime jujur sama seperti kompromi aktif
justru akan membuat jadi anggota quorum makin tidak menarik tanpa menambah
keamanan.

**Kemana bond mengalir — trigger deterministik, distribusi diadjudikasi
(2026-07-29).** Yang deterministik hanyalah **pemicu** slash (bukti
`fork_evidence` kriptografis). *Ke mana* bond mengalir **tidak** dapat dihitung
otomatis dari ledger, dan klaim awal "otomatis" itu keliru: saat `ForkResolution`
memilih cabang canonical, penerima di cabang yatim **sudah pulih sendiri** (kredit
mereka memang tak pernah ada di canonical). Kerugian riil justru di **off-ledger**
— mis. merchant yang menyerahkan barang fisik/fiat karena percaya transfer yang
kemudian di-orphan; ledger tak bisa melihat siapa menyerahkan konsiderasi itu dan
berapa. Karena itu:

- **Distribusi lewat `SlashDistribution` — proposal governance, bukan kredit
  otomatis.** `slashing_authority` (governance root pool untuk `IssuerQuorumCert`,
  Root CA untuk `SettlementOperatorQuorumCert`) menjalankan proses klaim: korban
  mengajukan bukti *reliance* (bahwa mereka bertindak ireversibel atas transaksi
  yang di-orphan), authority mengadjudikasi, lalu bond dialihkan lewat action
  `bond_slash` ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#action-v1)).
- **Anti kompensasi-ganda:** pihak on-ledger yang kreditnya sudah dipulihkan
  otomatis oleh `ForkResolution` **tidak** berhak lagi atas bagian bond — kalau
  tidak, mereka dikompensasi dua kali. Bond menyasar kerugian reliance off-ledger
  yang terbukti, bukan reversal on-ledger yang sudah beres sendiri.
- Bond yang di-slash **bukan** dibakar atau diambil DLabs/Root CA, mengikuti
  prinsip "kendali pool tidak pernah pindah ke DLabs"
  ([`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert)).

Konsekuensinya jujur: `QuorumBond` menjamin ada **biaya ekonomi** cukup besar
atas equivocation (invariant `cap ≤ min(bond)`) dan sumber dana kompensasi yang
terbukti cukup — **bukan** pemulihan korban yang instan/otomatis. Distribusinya
secepat proses adjudikasi governance, bukan secepat block.

**Skema `SlashDistribution` + transparansi anti-capture (2026-07-29).** Karena
distribusi tidak dapat diverifikasi node (judgment atas reliance off-ledger),
tanpa penahan ia jadi aliran nilai yang bisa di-capture governance root yang
berkolusi (mengarahkan bond ke wallet kroni berdalih "korban"). Penahannya:
transparansi + dispute window, bukan kepercayaan buta pada tanda tangan
`slashing_authority`.

```text
SlashDistribution {
  distribution_id,
  fork_evidence_ref,                 // bukti equivocation yang memicu slash
  slashed_bond_refs[],               // QuorumBond yang di-slash (issuer/monitor)
  claims: [{
    claimant_member_id,              // WAJIB member terdaftar directory
    claimed_orphaned_tx_ref,         // tx di cabang yatim yang jadi dasar reliance
    reliance_evidence_hash,          // hash bukti off-protocol, dipublikasikan
    awarded_fine_mg
  }],
  review_window,                     // dipublikasikan; member bisa menyanggah
  slashing_authority_signatures[]
}
```

- **`claimant_member_id` dibatasi member terdaftar directory** — bond tak boleh
  mengalir ke identitas di luar pool. **Varian lintas-pool (2026-08-21):** untuk
  slash bond **settlement operator**, korbannya menurut definisi ada di pool lain
  (fork settlement merugikan pasangan pool yang bertukar). Di situ batasnya
  diperluas jadi "member terdaftar di directory **pool mana pun di dalam
  `custody_network_id`** yang dicover bond itu" — bukan tak berbatas, karena
  exchange sendiri sudah mensyaratkan custody network yang sama
  ([`28-pool-boundary.md`](28-pool-boundary.md#lintas-pool)), jadi himpunan
  korban yang mungkin memang persis himpunan itu. `slashing_authority`-nya Root
  CA, `review_window` dan kewajiban publikasi hash bukti sama persis.
- **`reliance_evidence`** = dokumen off-protocol (invoice, tanda terima barang,
  bukti serah fisik) yang membuktikan klaimant bertindak ireversibel atas
  `claimed_orphaned_tx`. Diverifikasi **manusia** oleh `slashing_authority`
  (sah karena pool identity-known — pola sama bukti kematian/incapacity di
  `SuccessionDirective`), dan **hash-nya dipublikasikan** ke directory.
- **`review_window`**: distribusi tidak final seketika; seluruh member melihat
  daftar klaim + hash bukti dan dapat **menyanggah** dalam window (pola sama aksi
  governance high-risk). Ini yang membatasi capture: penyimpangan bisa
  di-dispute member, walau residual jujur tetap ada — kolusi seluruh quorum
  governance root + tak ada penyanggah masih bisa menyimpangkan (sama kelas
  residual dengan rewrite checkpoint oleh quorum, [`15-threat-model.md`](15-threat-model.md#yang-dapat-menembus-model)).

**Monitor yang equivocate juga di-slash.** `slashed_bond_refs` dapat menunjuk
`QuorumBond` **finality-monitor** (bukan cuma issuer): dua checkpoint-final
konflik dari monitor-leader berbeda pada `lease_seq` sama = monitor equivocation,
di-slash lewat jalur yang sama dengan `slashing_authority` = governance root
(finality-monitor pool) atau Root CA (finality-monitor settlement). Monitor kini
punya akuntabilitas ekonomi setara issuer, bukan otoritas finalitas tanpa taruhan
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)).

**Finality-monitor reset-cap memakai pola quorum yang sama.** Reset
`exposure_cap` (§exposure di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
butuh checkpoint final dari **quorum M-of-N finality-monitor** yang
`organization_ref`-nya disjoint dari issuer — memakai mekanisme leader-lease/
heartbeat/`LeaderTransition` identik §Issuer leadership transition di atas,
supaya satu monitor tumbang tidak membekukan pool. Saat quorum tak tercapai,
pool fail-closed hanya untuk spend yang melewati cap, bukan freeze total.

**Residual risk.** Bond finansial jadi barrier ekonomi baru untuk *jadi*
anggota quorum, yang bisa mengurangi jumlah kandidat yang bersedia
(trade-off, bukan gratis). Bond juga tidak menahan koersi hukum negara:
otoritas yang memaksa satu anggota bisa saja membuat anggota itu
"merelakan" bond-nya sebagai bagian dari kepatuhan paksa — bonding
menahan insentif kompromi individual berbasis ekonomi, bukan perintah
pengadilan yang menjangkau entitas secara langsung. Karena mengubah profil
risiko partisipasi quorum, bond bersifat **opsional** per pool/network,
bukan invariant protokol wajib.

## Issuer berhenti beroperasi

Bedakan dua situasi supaya successor tidak diambil alih terlalu cepat:

- **Outage sementara** (issuer unreachable tapi tidak fork) — transaksi baru
  cuma `queued`/tertunda, tidak ada takeover, tidak ada perubahan balance
  (lihat [`28-pool-boundary.md`](28-pool-boundary.md#availability)). Ini kondisi
  normal jaringan, bukan insiden.
- **Berhenti permanen** — outage melewati **unavailability window** yang
  ditetapkan pool policy (parameter, lihat tabel B di
  [`60-open-questions.md`](60-open-questions.md#b-default-prototype)), atau
  issuer eksplisit `wind_down`. Baru di sini successor diaktifkan.

Saat berhenti permanen:

- mint/exchange dibekukan;
- successor issuer dapat mengambil alih sequencing dan redemption melalui
  recovery certificate (dipicu governance root, bukan otomatis oleh timer
  saja — window cuma syarat, keputusan tetap governance);
- balance member tidak berubah;
- outstanding fiat fee invoice/accrual tetap dapat diaudit dan diselesaikan;
- jika reserve shortfall, checkpoint menampilkan kekurangan dan pool menentukan
  recovery allocation secara transparan.

## Issuer leadership transition (quorum failover)

Window unavailability di atas (§Issuer berhenti beroperasi) dirancang untuk
proses governance manusia — cocok untuk outage biasa, tapi terlalu lambat
untuk kasus issuer **dipaksa berhenti** (server disita, dipaksa otoritas
hukum, atau kompromi yang memutus akses operator sah). Untuk itu issuer
boleh diperkuat jadi **quorum M-of-N dengan satu leader aktif**
(`IssuerQuorumCert`, lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
alih-alih single-key statis.

**Operasi normal.** Hanya `active_leader` yang sign block, solo, satu hop —
tidak ada perubahan ke alur transaksi di
[`35-transaction-protocol.md`](35-transaction-protocol.md); latency transfer
harian tidak berubah. Leader menerbitkan `LeaderLivenessBeacon` tiap
`heartbeat_interval_sequence`, direplikasi seperti checkpoint lain.

**Missed-heartbeat — silent unavailability.** Kalau leader gagal menerbitkan
beacon melewati grace period (parameter, lihat tabel B di
[`60-open-questions.md`](60-open-questions.md#b-default-prototype)), anggota
`quorum_members` lain — **bukan governance root**, bukan menunggu governance
proposal — boleh menandatangani `LeaderTransition` M-of-N untuk mengangkat
leader baru dari `last_confirmed_sequence`. Ini fast path yang disengaja
jauh lebih pendek dari unavailability window successor issuer di atas:
target orde menit, bukan berjam-jam. Governance root tetap mendapat notice
transparan begitu transisi terjadi — bukan syarat validitas, cuma supaya
network tahu pergantian berlangsung.

**Fork evidence — bukti kompromi aktif.** Dua block valid dengan `leader_id`
berbeda pada `lease_seq` yang sama **tidak** lewat fast path ini; itu tetap
eskalasi penuh ke jalur §Issuer fork/key compromise di atas (monitor
deteksi → suspend → governance pilih checkpoint). Silence itu ambigu (bisa
cuma mati listrik atau partisi jaringan biasa), sedangkan equivocation
adalah bukti kompromi yang jelas — keduanya sengaja dipisah supaya fast
path tidak bisa disalahgunakan untuk override checkpoint yang sah.

**Split-brain.** Kalau leader lama kembali online setelah sudah digantikan
dan sempat commit block lain selama partisi, `lease_seq` yang monotonic
membuat block dari lease kadaluarsa ditolak node manapun; kalau sempat ada
block valid conflicting sebelum partisi diketahui, itu direkonsiliasi lewat
`ForkResolution` yang sama seperti fork biasa — bukan mekanisme baru.

**Syarat independensi legal.** `quorum_members.organization_ref` sekarang
**wajib** memenuhi minimum distinct-entity (2026-07-27) — jumlah entitas
hukum/yurisdiksi berbeda antar anggota harus lebih besar dari
`N - threshold_m`, ditegakkan Root CA saat mensertifikasi
`IssuerQuorumCert` (lihat
[§Issuer quorum dan leader lease](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)) —
prinsip yang sama dengan independensi auditor fisik
([`20-trust-architecture.md`](20-trust-architecture.md#independensi-dan-akses-fisik-auditor)),
tapi sekarang punya penegak konkret, bukan cuma anjuran desain. Meski
begitu, Root CA cuma bisa memverifikasi `organization_ref` yang diklaim
submitter saat pendaftaran — ia tidak bisa membuktikan independensi hukum
riil (dua entitas berbeda nama bisa saja under satu *beneficial owner*
yang sama). Kalau verifikasi itu gagal dan seluruh anggota quorum ternyata
memang satu entitas hukum, mekanisme ini tetap menahan **kegagalan
teknis** (crash, kompromi satu key) tapi **tidak** menahan **koersi
hukum** — satu perintah pengadilan/otoritas yang menjangkau entitas itu
efektif menjangkau semua anggotanya sekaligus. Ini harus dinyatakan
sebagai batas yang jujur, bukan diklaim solved.

## Settlement operator leadership transition (quorum failover)

Issuer quorum di atas menahan force-majeure **per pool**. Settlement
operator ([`20-trust-architecture.md`](20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif))
adalah satu-satunya pihak yang dipercaya **semua** pool sekaligus untuk
exchange lintas-pool — kalau ia disita/dipaksa berhenti/kompromi tanpa
fast-failover, seluruh cross-pool exchange di seluruh network berhenti
serentak, bukan cuma satu pool. Blast radius ini lebih besar dari issuer
manapun, jadi settlement operator diperkuat dengan pola yang **identik**
dengan §Issuer leadership transition di atas — bukan mekanisme baru:

```text
SettlementOperatorQuorumCert {
  quorum_members: [{signer_id, pubkey, organization_ref}],
  threshold_m,
  active_leader_id,
  lease_seq,
  lease_expires_at_sequence,
  heartbeat_interval_sequence,
  version,
  supersedes_cert_ref | null,
  root_ca_signatures[]
}

SettlementLeaderLivenessBeacon {
  leader_id,
  lease_seq,
  observed_commit_sequence,
  issued_at,
  leader_signature
}

SettlementLeaderTransition {
  quorum_cert_ref,
  previous_leader_id,
  new_leader_id,
  reason: missed_heartbeat | fork_evidence | voluntary_handover | wind_down,
  last_confirmed_commit_sequence,
  evidence_refs[],
  new_lease_seq,
  quorum_signatures[],
  created_at
}
```

**Operasi normal.** Hanya `active_leader` yang menandatangani
`SettlementCommit`, solo — tidak ada perubahan ke alur exchange di
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md); leader menerbitkan
`SettlementLeaderLivenessBeacon` tiap `heartbeat_interval_sequence`,
direplikasi lewat `SettlementStore`
([`47-pool-exchange-store.md`](47-pool-exchange-store.md)).

**Missed-heartbeat.** Kalau leader gagal menerbitkan beacon melewati grace
period, anggota `quorum_members` lain — bukan Root CA, bukan menunggu
proses governance — boleh menandatangani `SettlementLeaderTransition`
M-of-N untuk mengangkat leader baru dari `last_confirmed_commit_sequence`.
Target orde menit, sama seperti fast path issuer.

**Fork evidence.** Dua `SettlementCommit` valid dengan `leader_id` berbeda
untuk `settlement_id` sama pada `lease_seq` sama **tidak** lewat fast path
— itu tetap eskalasi penuh sebagai security incident dan settlement key
suspension, persis §Failure semantics di
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#failure-semantics).

**Syarat independensi legal dan residual risk** identik dengan issuer
quorum di atas: minimum distinct `organization_ref` sekarang **wajib**
(2026-07-27) dan ditegakkan Root CA saat mensertifikasi
`SettlementOperatorQuorumCert` — tapi Root CA cuma memverifikasi klaim
`organization_ref`, bukan independensi hukum riil; kalau seluruh anggota
tetap satu entitas hukum yang sama (beneficial owner sama di balik nama
berbeda), mekanisme ini menahan kegagalan teknis tapi tidak menahan koersi
hukum yang menjangkau entitas itu sekaligus.

**Bond settlement operator (2026-08-21).** Sampai 2026-07-29, `QuorumBond` untuk
role ini disebut ada tapi tak pernah punya tempat dieksekusi — operator bukan
anggota pool mana pun, sementara `bond_slash` mensyaratkan lot yang co-network
dengan pool yang dicover. Sekarang bond settlement didefinisikan **per custody
network** lewat `SettlementOperatorBondRegistry` yang ditandatangani Root CA,
dengan satu `host_pool_id` sebagai tempat action bond di-sequence; slash-nya
mengalir ke issuer pool korban lewat reallocation intra-network biasa, dibawa
satu `SettlementCommit` ber-`slash_distribution_ref` yang ditandatangani leader
**penerus** ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#bond-settlement-operator--per-custody-network-bukan-per-operator-2026-08-21)).
Residual yang harus dinyatakan jujur: ini satu-satunya titik di seluruh desain
di mana **Root CA mengadjudikasi aliran nilai yang mendarat di dalam pool orang
lain**. Dibatasi tiga hal — hanya untuk bond milik operasional DLabs sendiri,
hanya ke member di dalam custody network yang memang jadi korban, dan lewat
`review_window` yang sama dengan `SlashDistribution` intra-pool. Tetap saja itu
pengecualian terhadap "kendali pool tidak pernah pindah ke DLabs", dan pool yang
tidak menerimanya dapat memilih `required: false` (settlement tanpa jaminan
ekonomi, sama seperti pool yang memilih tak ber-bond).

`SettlementOperatorQuorumCert` disertifikasi **Root CA** (bukan governance
root pool mana pun, karena settlement operator beroperasi lintas seluruh
pool di bawah Root CA yang sama) — mengikuti pola cold/hot yang sama dengan
operational renewal signer di
[§Kontinuitas Root CA dan governance root](#kontinuitas-root-ca-dan-governance-root).

## Custodian/assayer incident

- lot `quarantined` dan dikeluarkan dari eligible reserve;
- pool terdampak disuspend jika coverage turun;
- inventory/re-assay independen;
- insurance/operational escalation;
- attestation lama tidak diedit; temuan dibuat sebagai version/event baru;
- hasil audit fisik ad-hoc (lihat
  [`20-trust-architecture.md`](20-trust-architecture.md#independensi-dan-akses-fisik-auditor))
  yang tidak cocok dengan attestation memicu quarantine/incident sama
  seperti re-assay independen di atas.

## Fee incident

Alert/suspension bila:

- asset-credit fee (default) tidak cocok policy hash/fine_mg yang seharusnya;
- asset-credit fee diperlakukan seolah fiat atau sebaliknya;
- **khusus mode fiat opsional**: fiat fee policy/quote bukan signature
  DLabs; currency/amount berbeda dari policy; direct payment receipt palsu,
  expired, atau dipakai ulang; issuer fee accrual checkpoint tidak cocok
  transaction root; invoice overdue melewati grace period; payment diklaim
  settled tanpa `FiatFeeSettlementReceipt`.

## Cert renewal bukan fee incident

Kegagalan auto-renewal Root CA (threshold `asset_network_fee` trailing
window tidak tercapai) **bukan** kategori insiden fee di atas — itu
konsekuensi normal dari aktivitas pool di bawah threshold kebijakan, bukan
kesalahan/penyimpangan yang perlu suspension atau investigasi. Pool yang
cert-nya jatuh isolated karena ini tetap sepenuhnya dikendalikan governance
root-nya sendiri (lihat
[`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert))
dan bisa minta reissue manual kapan saja — tidak perlu proses recovery.

## Kontinuitas Root CA dan governance root

Dua key paling privileged di seluruh sistem — **Root CA DLabs** dan
**governance root pool** — sengaja tidak boleh berupa single-key satu
orang. Kalau begitu, kematian atau device hilangnya satu individu jadi
single point of failure: pool beku permanen (governance root) atau seluruh
network berhenti bisa mengesahkan/renew pool (Root CA).

**Model: M-of-N multisig untuk keduanya.** Governance root pool memakai
quorum founder (mis. 3-of-5), Root CA DLabs memakai quorum organisasi
(bukan satu key pemilik tunggal). Kehilangan satu anggota bukan insiden
network-wide — sisa quorum tetap berwenang penuh selama threshold M masih
terpenuhi.

**Minimum distinct-entity berlaku juga di sini, tapi self-attested
(2026-07-27).** Prinsip minimum distinct `organization_ref` yang sekarang
wajib untuk `IssuerQuorumCert`/`SettlementOperatorQuorumCert` (lihat
[§Issuer leadership transition](#issuer-leadership-transition-quorum-failover))
idealnya berlaku sama untuk quorum Root CA dan governance root sendiri —
tapi bedanya jujur harus dinyatakan: issuer/settlement quorum punya Root
CA sebagai penegak independen yang bisa menolak sertifikasi, sedangkan
Root CA dan governance root **tidak punya otoritas eksternal di atasnya**
untuk menegakkan syarat itu. Kepatuhannya sepenuhnya self-attested oleh
anggota quorum sendiri saat bootstrap — lapisan trust paling privileged
di seluruh sistem ini justru yang paling bergantung integritas
deklarasi diri, bukan enforcement kriptografis/institusional.

**Syarat backup per anggota quorum**: setiap pemegang share key privileged
wajib backup terenkripsi + test restore untuk share-nya sendiri, persis
pola yang sudah wajib untuk wallet member biasa
([`12-wallet-creation.md`](12-wallet-creation.md)). Device hilang → restore
dari backup sendiri, tidak perlu approval anggota lain. Kalau backup juga
hilang → anggota itu di-rotate keluar dan diganti lewat **governance
proposal biasa** (bukan recovery quorum darurat seperti member biasa),
karena sisa quorum sudah cukup berwenang melakukannya sendiri.

**Tripwire distinct-entity juga berlaku saat rotasi, bukan cuma bootstrap
(2026-07-29).** Self-attestation minimum distinct-`organization_ref`
(paragraf di atas) awalnya hanya disebut "saat bootstrap" — celahnya:
governance proposal biasa yang mengganti anggota (paragraf ini) tidak
mensyaratkan re-cek apa pun, jadi sisa quorum yang sudah berkolusi bisa
merotasi keluar anggota jujur satu per satu dan menggantinya dengan kroni,
mengikis independensi entity secara bertahap tanpa satu pun sinyal
protokol — beda dari issuer/settlement quorum yang di-recheck Root CA tiap
cert baru. Proposal rotasi **wajib**: (a) mencantumkan `organization_ref`
anggota pengganti dan menjalankan ulang self-check distinct-entity
terhadap komposisi baru, dan (b) melalui **dispute window** transparan
(pola sama dengan `SlashDistribution.review_window`,
[§Quorum bond dan slashing](#quorum-bond-dan-slashing-2026-07-27)) sebelum
efektif, supaya member/pihak luar sempat menyanggah kalau melihat indikasi
capture. Ini menambah tripwire, bukan enforcement kriptografis — residual
tetap jujur: tanpa otoritas eksternal di atas Root CA/governance root,
kolusi M-of-N yang solid tetap bisa lolos self-attestation.

**Root CA "dingin" vs operational renewal signer.** Root CA multisig
idealnya offline/cold, dipakai jarang — cuma untuk mensertifikasi
**operational renewal signer** (key/service terpisah, boleh online dan
machine-bound, lihat
[`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert))
yang menjalankan cek threshold + reissue cert secara rutin. Operational
signer mati bukan insiden Root CA — cuma jeda auto-renewal sampai
diresertifikasi ulang lewat Root CA yang tetap aman di tempat lain.

Pola pemisahan cold/hot yang sama berlaku untuk operational service ketiga:
**settlement operator** exchange lintas-pool (lihat
[`20-trust-architecture.md`](20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif)) —
juga didelegasikan dari Root CA dingin, bukan Root CA itu sendiri yang
menandatangani tiap `SettlementCommit`.

## Disaster recovery

Minimum:

- encrypted backup block/checkpoint/directory/settlement/allocation/certificate;
- tiga failure domain untuk audit data;
- restore drill periodik;
- RPO/RTO per service;
- cold copy TrustDirectory dan checkpoints;
- prosedur manual redemption/sweep bila software unavailable lama;
- **backup/redundansi dokumen bukti fisik** (foto, assay report) — tanggung
  jawab kontraktual custodian/assayer sendiri, off-protocol (lihat
  [`25-physical-verification.md`](25-physical-verification.md#objek-reserve)),
  sama pola dengan syarat insurance/operational escalation yang sudah ada
  di §Custodian/assayer incident. Ledger cuma menyimpan hash, jadi kalau
  custodian kehilangan file asli tanpa backup sendiri, hash itu jadi tidak
  bisa diverifikasi lagi terhadap dokumen apa pun.

## Monitoring

- reserve coverage dan stale checkpoint;
- chain fork/sequence gap;
- invalid member/binding signature;
- unusual member creation/endorsement cluster;
- unusual mint/redeem/exchange velocity;
- lock melewati SLA;
- fiat fee mismatch/invoice aging/payment receipt replay;
- cert Root CA mendekati expired tanpa memenuhi threshold auto-renewal;
- key/policy/directory change;
- backup/replication lag.

## UI disclosure internal pool

UI wajib menampilkan member owner, introducer, wallet label, issuer, custodian,
available/locked balance, gross/net fee, DLabs fee destination, checkpoint
currency/settlement mode, freshness, reserve coverage, redemption minimum, dan
suspension status.
