# Membership Operator — Mockup Console Keanggotaan

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** State machine membership:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#membership-join-sebelum-wallet).

Membership operator adalah role yang **memutuskan siapa boleh jadi member pool**
— setelah calon mengumpulkan 2 endorsement introducer, role inilah yang mereview
evidence profil, menerbitkan atau menolak `MembershipCert`, dan mengelola status
member sepanjang hidupnya (pending/active/suspended/exited). Interface-nya
**console operator** ber-role elevated. Role ini berdiri **sebelum** wallet: tak
ada saldo atau mint di sini, cuma identitas dan trust-net. Keputusan tolak/suspend
bukan penghapusan diam-diam — semua jadi event bertanda tangan yang bisa diaudit.

| File | Isi |
|---|---|
| [`00-membership-review-issue.md`](00-membership-review-issue.md) | Queue `MembershipRequest`, panel verifikasi 2 endorsement + evidence profil, terbitkan/tolak `MembershipCert`, kelola status member. |
