# Quote dan Haircut Lintas-pool — Bukan Market-rate v1

> Bagian dari klaster [`README.md`](README.md).

## Keputusan final v1

Draf awal memakai weighted median histori negosiasi sebagai reference rate.
Pendekatan itu membuka wash trading, cold-start manipulation, dan mencampur tiga
hal berbeda: nilai logam, risiko issuer, dan fee layanan.

Untuk exchange dengan `asset_spec_id` sama, basis kuantitas v1 adalah:

```text
1 fine_mg source = 1 fine_mg destination sebelum fee
```

Perbedaan biaya/risiko dinyatakan sebagai **fee atau haircut eksplisit** dalam
signed quote. Tidak ada rate tersirat yang mengubah jumlah reserve tanpa
menjelaskan ke mana selisihnya pergi.

## `ExchangeQuote`

```text
ExchangeQuote {
  quote_id,
  route: [from_issuer_id, to_issuer_id],
  asset_spec_id,
  gross_source_fine_mg,
  recipient_credit_fine_mg,
  asset_fee_credits: [{account_id, pool_id, role, fine_mg}],  // pool_id WAJIB —
                       // menentukan pool mana yang eligible_reserve/liability-nya
                       // naik saat reallocation, lihat 45-cross-pool-exchange.md
                       // §pool_id per fee-credit
  dlabs_fiat_fee?: {currency, amount_minor, policy_ref, settlement_mode},
  destination_fiat_fee?,
  policy_bundle_hash,
  reserve_coverage_refs,
  valid_until,
  destination_issuer_signature
}
```

Wallet menampilkan:

- gross source debit;
- recipient net credit;
- setiap fiat/asset fee, currency, payer, dan payee;
- identity sender/recipient yang di-resolve dari binding;
- effective haircut basis points hanya sebagai display derived;
- issuer/custodian status dan coverage freshness.

## Discovery

Wallet dapat meminta beberapa signed quote dari destination issuer/route
provider dan memilih sendiri. DLabs boleh menerbitkan statistik non-binding
(median fee, latency, failure rate), tetapi statistik tersebut:

- tidak masuk validasi ledger;
- tidak boleh menggantikan exact signed quote;
- harus memisahkan route/asset spec;
- harus menampilkan sample size dan freshness;
- mengabaikan self-dealing/known related accounts bila dapat dideteksi.

## Cross-asset dan fiat

Gold↔silver atau gold↔fiat membutuhkan external market oracle/order book,
slippage, price timestamp, dan settlement risk. Itu adalah produk exchange
terpisah, bukan perluasan kecil DWallet transfer. V1 menolaknya secara eksplisit.

## Kenapa keputusan ini lebih aman

- Konservasi fine mass mudah diaudit.
- Tidak ada reserve residual tak bertuan.
- Wash trading tidak dapat mengubah aturan protokol.
- Holder dapat membandingkan biaya nyata, bukan “rate” buram.
- DLabs memperoleh settlement fee gram-native (`asset_fee_credits`) secara
  default; direct payment atau issuer batch billing fiat cuma mode opsional
  sesuai [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md).
- Proof-of-reserve tetap per asset spec dan tidak bergantung harga pasar.
