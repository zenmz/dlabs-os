# Allocation Authority — Mockup Console Alokasi Reserve

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** State machine mint:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).

Allocation authority adalah **penjaga registry alokasi global** — role yang
memutuskan lot reserve mana boleh menjadi backing issuer mana, dan menjamin satu
reserve tidak pernah dialokasikan ke dua issuer (cegah double-mint). Key
allocation **dipisah** dari key issuer dan key custodian: issuer bisa mint, tapi
hanya sampai batas alokasi yang sudah ditandatangani role ini; custodian pegang
logam, tapi tidak menentukan siapa yang boleh menerbitkannya. Interface-nya
**console operator** ber-role elevated (bukan window holder biasa), berbeda dari
portal off-ledger custodian/assayer karena allocation authority ikut menahan
salah satu signature `MintAuthorization`.

| File | Isi |
|---|---|
| [`00-reserve-allocation.md`](00-reserve-allocation.md) | Registry lot global, alokasikan lot eligible ke issuer (`ReserveAllocation`), cek issued liability sebelum mint, guard double-mint, sign alokasi. |
