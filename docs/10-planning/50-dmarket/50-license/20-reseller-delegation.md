# Delegasi Reseller — Scope, Kuota, Top-up, dan Revoke-Cascade

> Bagian dari klaster [`README.md`](../README.md).

## `ResellerCert`

```text
ResellerCert {
  schema_version,
  network_id,
  cert_id,
  reseller_pubkey,
  display_name_hash | null,
  product_scope: ["dlabsos-core", "plugin:*", "widget:{slug}", ...],
  allowed_kinds: ["lifetime", "subscription"],
  max_subscription_days: u32 | null,
  base_quota: u64,
  reseller_agreement_hash: hex,
  not_before,
  not_after,
  root_epoch,
  root_signatures: [Signature; threshold],
}
```

`display_name_hash` opsional hanya pengikat ke profile lokal/katalog; nama nyata
tidak wajib disiarkan di ledger.

## Makna kuota

Kuota = jumlah **entitlement baru** yang boleh diterbitkan cert tersebut:

- `issue` mengonsumsi 1;
- `renew` entitlement subscription yang sama tidak mengonsumsi kuota baru;
- `migrate` device tidak mengonsumsi kuota baru;
- `revoke` tidak mengembalikan kuota (mencegah cycling issue→revoke→issue);
- lisensi gagal bayar yang belum pernah di-issue tidak mengonsumsi kuota.

Kuota melekat ke `cert_id`, bukan pubkey. Reseller dengan cert lama expired lalu
cert baru mulai counter baru; audit tetap bisa memisahkan dua periode delegasi.

## Top-up

```text
QuotaTopup {
  topup_id,
  reseller_cert_id,
  additional_quota,
  issued_at,
  reason_code: "prepaid-credit" | "correction" | "promotion",
  authority_id,
  authority_sequence,
  prev_authority_hash,
}
```

- Reseller tidak dapat top-up sendiri.
- Default v1: root council atau operational signer ber-capability
  `reseller.topup`.
- Top-up immutable dan idempoten berdasarkan `topup_id` + hash.
- Membatalkan top-up yang salah butuh governance event `quota-adjustment`
  negatif **hanya bila belum terpakai**; kalau sudah terpakai, gunakan revoke
  lisensi/cert, jangan membuat counter retroaktif invalid secara diam-diam.

## Enforcement struktural

Event `issue` membawa `issue_counter` dan `authorization_refs`.

```text
effective_quota = ResellerCert.base_quota
                + sum(unique valid topups referenced)
```

Syarat:

```text
issue_counter == previous_issue_counter + 1
issue_counter <= effective_quota
```

UI tak dapat bypass aturan ini karena verifier Rust menjalankannya sebelum event
dianggap valid.

## Scope produk dan masa subscription

Verifier mencocokkan:

1. `product_id` event terhadap pola `product_scope`;
2. `kind` terhadap `allowed_kinds`;
3. untuk subscription, `effective_expiry - issued_at <= max_subscription_days`;
4. event diterbitkan dalam validity window cert.

Reseller tidak boleh "mengakali" term dengan renew langsung setelah issue untuk
melewati `max_subscription_days`: setiap renew juga dibatasi maksimal per-term
dan total future horizon default 400 hari dari waktu renew.

## Deteksi key dipakai paralel

`sequence` berlaku untuk semua event; `issue_counter` khusus konsumsi kuota.
Kalau dua mesin memakai key yang sama tanpa sinkron:

```text
machine A: sequence=18, issue_counter=11, license=X
machine B: sequence=18, issue_counter=11, license=Y
```

dua event tersimpan dengan hash berbeda → fork evidence. Sistem tidak memilih
siapa yang "lebih dulu"; issuer disuspensi sampai incident direspons.

**Operational rule:** satu issuer private key hanya boleh aktif di satu device.
Device replacement menggunakan rotasi cert/key, bukan menyalin key ke dua mesin.

## Revoke reseller — keputusan final

Default **NON-CASCADE**: revoke `ResellerCert` menghentikan event baru, tetapi
lisensi end-user yang terbit valid sebelum cutoff tetap aktif. Buyer tidak
dirugikan hanya karena reseller kemudian bermasalah.

Root/admin dapat menerbitkan:

```text
CascadeRevoke {
  reseller_cert_id,
  mode: "none" | "from_issue_counter" | "all",
  from_issue_counter: u64 | null,
  product_scope: [string] | null,
  effective_at,
  reason_code,
}
```

Semantik:

- `none`: hanya cert issuer dicabut; descendants tetap valid.
- `from_issue_counter:N`: revoke issue dengan counter `>=N`, cocok untuk fork/
  compromise yang diketahui mulai titik tertentu.
- `all`: semua descendants cert itu dicabut; hanya untuk fraud masal/key
  compromise sejak awal.
- `product_scope` opsional mempersempit cascade ke produk terdampak.

Cascade wajib ditandatangani root threshold atau operational signer yang cert-nya
eksplisit punya `reseller.revoke.cascade`. Default operational cert **tidak**
punya capability cascade `all`; operasi ini root-council only.

## Monitoring yang wajib

- pemakaian kuota 70/90/100%;
- gap sequence atau head stale;
- fork evidence;
- issue velocity di atas baseline;
- issue di luar jam/negara hanya sebagai warning (bukan invariant);
- cert mendekati expiry;
- top-up besar/berulang.
