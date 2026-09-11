# Gate Operasional — DWallet

> Bagian dari klaster [`README.md`](README.md).
>
> **Keputusan, alasan, dan default v1 tidak lagi di sini** — semuanya pindah ke
> [`../../ADR.md`](../../ADR.md) (§4 DWallet, termasuk *Default v1* dan *Risiko
> residu yang diterima*). Yang tinggal di dokumen ini hanya **gate**: kriteria yang
> harus terbukti lulus.
>
> Nama file dipertahankan supaya acuan dari kode & test tidak putus. Konvensi
> "aturan yang belum ditegakkan wajib berstatus eksplisit" ada di ADR-441, dan
> dijaga `tests/Unit/Wallet/Ledger/Validation/NotEnforcedRulesTest.php`.

## C. Gate yang harus lulus

Tiap gate dipetakan ke fase di [`70-next-steps.md`](70-next-steps.md) — gate
tanpa fase tidak pernah dijalankan, dan fase tanpa gate tidak pernah dinyatakan
lulus. Pemetaan itu sendiri pernah salah: G1 dulu memuat uji auto-renewal yang
syaratnya baru ada beberapa fase kemudian, sehingga gate pertama secara logis
tak bisa lulus. Sekarang dipisah (G1 vs G7).

### G1 — TrustNet simulation (F3)

- Bootstrap founder sampai genesis checkpoint pertama; otoritas pengesahnya
  sudah diputuskan (Root CA DLabs, tabel A) — gate ini menguji **ceremony
  teknisnya**, bukan kebijakannya. (Ceremony Root CA penuh + renewal: G7.)
- Join member dengan 2 introducer; forged endorsement dan Sybil cluster ditolak.
- **Semua peer pool resolve wallet owner konsisten** — termasuk peer yang offline
  saat event terbit lalu menyusul lewat catch-up.
- Suspension/exit menyebar dan menghentikan transaksi baru di semua peer.
- Payload directory tak terbaca di luar pool (dibuktikan dari byte di kabel).
- Fork issuer yang disengaja: kedua cabang tersimpan, tak satu pun dianggap final.

### G2 — Wallet lifecycle (F2)

- Create, activation, retry registrasi gagal, backup terenkripsi, **test
  restore**, penggantian device, rotasi spend key, guardian recovery.
- Private key tidak pernah keluar device (diperiksa dari payload, bukan kode).
- Partial `account_open`/binding mustahil, diuji dengan pembunuhan proses berulang.
- Wallet tanpa jalur recovery yang bisa dieksekusi ditolak saat binding.
- Second-factor, app unlock, notice channel, dan self-service freeze berfungsi
  sesuai batas masing-masing (termasuk: freeze guardian ditolak tanpa kanal notice).

### G3 — Assay/custody (F4 dengan lot uji; tahap logam sungguhan sebelum F10)

- Dry-run receive→assay→allocate→mint→redeem.
- Kalibrasi, chain-of-custody, dual control, inventory, exception handling,
  asuransi, dan drill migrasi vault.
- Lot `bonded` ikut direkonsiliasi fisik, tidak luput karena di luar
  `eligible_reserve`.

### G4 — Fee end-to-end (F5; bagian fiat = fase opsional)

- Mint/transfer/exchange membuat asset-credit fee (`role: asset_network_fee`)
  sesuai policy, atomic di block yang sama — **primary test**.
- `SpotPriceQuote` tidak pernah muncul di signed object mana pun.
- `max_delta_bps` ditegakkan **termasuk** saat `formula` berganti; penerapan
  sebelum `effective_not_before` tanpa korroborasi monitor independen ditolak.
- **Kalau mode fiat diuji**: amount sesuai policy; accrual checkpoint cocok
  transaction root; invoice cocok accrual belum tertagih; receipt menutup invoice
  idempoten; direct receipt tak dapat dipakai ulang; currency/minor-unit mismatch
  ditolak; fiat fee tidak mengubah `fine_mg` balance.

### G5 — Security/operations (F10)

- Threat model review, review kriptografi, penetration test, property/fuzz test,
  key ceremony, tabletop fork/restore/shortfall.
- Rotasi anggota quorum privileged melewati dispute window + re-cek
  distinct-entity.
- Tidak ada temuan critical/high yang terbuka.

### G6 — Closed pilot (F10)

- Reserve uji lebih dulu, reserve sungguhan sesudah G3 tahap logam + G9.
- **Diukur, bukan diperkirakan**: onboarding wallet, beban endorsement,
  pemahaman fee, biaya invoice, timeout lock, SLA redemption, false-positive
  recovery, dan rekonsiliasi.

### G7 — Cert lifecycle dan auto-renewal (F7)

Dipisah dari G1 pada 2026-08-21: syaratnya adalah akumulasi `asset_network_fee`,
yang baru ada setelah transaksi berjalan.

- Pool dengan trailing window di atas threshold **dan** invariant kesehatan
  terjaga → reissue otomatis tanpa approval manual; di bawah threshold → jatuh
  isolated tanpa proses bertahap.
- Self-transfer dikeluarkan dari hitungan; wash trading yang disimulasikan tidak
  mengangkat pool melewati threshold.
- Cert lewat `not_after` → `SettlementCommit` **baru** ditolak seketika; commit
  lama tetap sah selamanya. Cek dilakukan terhadap `up_to_commit_sequence`, bukan
  `created_at` yang dilaporkan operator (diuji dengan commit yang di-backdate).
- Root CA cold tidak online untuk renewal rutin; matinya operational signer =
  jeda renewal, bukan insiden Root CA.

### G8 — Exposure cap, bond, dan finalitas (F6)

Gate baru 2026-08-21 — sebelumnya mesin ini tidak punya gate sama sekali.
Berlaku untuk pool ber-bond; kelulusannya diuji **dari sisi penyerang**, karena
pihak yang hendak ditahan di sini adalah issuer/monitor itu sendiri.

- Block over-cap **ditolak replika lain** walau penerbitnya menganggapnya sah.
- `at_risk` gross termasuk `mint`, `redemption_lock`, `recovery_adjustment`;
  urutan yang net-nya nol tapi gross-nya melewati cap tetap memicu checkpoint.
- Hanya `finality_cert` yang mereset `at_risk` — `monitor_signature` tunggal
  maupun `external_anchor_ref` tidak.
- Cert quorum dengan anggota leader-eligible bondless ditolak; `bond_release`
  saat `at_risk > 0` ditolak; penurunan bond tanpa penurunan cap atomik ditolak.
- Monitor yang equivocate di-slash setara issuer.
- Degradasi quorum monitor: transaksi di bawah cap tetap jalan, spend melewati
  cap tertahan, `exchange_lock` menggantung **di-refund**, bukan terkunci.
- Jalur #17: keempat guard lengkap → committed; kurang satu → tertahan, tidak
  pernah diterima tanpa coverage.
- `SlashDistribution` menghormati `review_window` dan anti kompensasi-ganda.

### G9 — Legal/regulatory (sebelum F10 menyentuh logam sungguhan)

Gate baru 2026-08-21. Sampai audit 2026-08-21, klaster ini tidak punya satu pun
gate hukum — padahal produknya adalah ledger kepemilikan logam mulia dengan
custody fisik dan redemption, dan pilot-nya melibatkan aset nyata milik orang
lain. Ini bukan gate teknis dan tidak menahan F0–F9.

- Posisi hukum ledger + custody + redemption di yurisdiksi tempat pilot berjalan
  ditetapkan (mis. apakah masuk rezim perdagangan emas digital/penitipan), dan
  kewajiban yang menyertainya diketahui — bukan diasumsikan tidak ada.
- Bentuk badan/kontrak antara pool, custodian, assayer, auditor, dan DLabs
  disepakati tertulis, termasuk tanggung jawab saat shortfall fisik.
- Kalau kesimpulannya "di luar scope kita", itu **ditulis sebagai keputusan
  sadar** di §A beserta alasan dan siapa yang menanggung risikonya — bukan
  didiamkan sampai pilot berjalan.
