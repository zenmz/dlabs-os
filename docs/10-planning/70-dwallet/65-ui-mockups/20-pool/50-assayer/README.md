# Assayer — Mockup Portal Assay

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Rujukan:
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md).

Assayer adalah role yang **mengukur dan menandatangani massa + kemurnian logam**
— sumber angka `fineness_ppm` dan `fine_milligram` yang nantinya jadi backing
saldo. Ia bekerja dengan metode terkalibrasi (mis. XRF non-destruktif + fire
assay sampling) dan menerbitkan assay report yang **hash**-nya masuk
`ReserveLotAttestation` custodian. Seperti custodian, assayer **tidak punya wallet
default** — sign assay report tidak mencetak `fine_mg`, fee jasanya fiat/off-ledger.
Interface **portal off-ledger**. Assayer struktural **independen** dari custodian;
saat incident, assayer (atau assayer lain) melakukan re-assay independen yang bisa
memicu quarantine kalau hasilnya tak cocok. Kriptografi tidak membuktikan kadar
logam — pengukuran fisik assayer-lah yang melakukannya.

| File | Isi |
|---|---|
| [`00-assay-report.md`](00-assay-report.md) | Input & sign assay report (mass/fineness/ppm, metode XRF + fire assay), hash masuk `ReserveLotAttestation`; re-assay independen saat incident. |
