<?php

/**
 * Identitas node ini di dalam pool DWallet (F3).
 *
 * Sengaja lewat config/env: sampai ceremony `PoolGenesis` + rantai cert issuer
 * ada (F7), tidak ada sumber kebenaran on-chain untuk "siapa issuer pool ini".
 * Menuliskannya di sini membuat asumsinya **terlihat dan bisa dibantah** —
 * node yang dikonfigurasi dengan pubkey issuer yang salah akan menolak seluruh
 * block, bukan menerimanya diam-diam. Aturan #2 tetap berstatus `NotEnforced`
 * dan menyebut F7 sebagai penutupnya; config ini bukan penggantinya.
 *
 * `member_identity_seed` hidup di env, bukan di key vault, dan itu batasan yang
 * diketahui: vault F2 memegang kunci WALLET (master/spend), sementara kunci
 * identitas member adalah kunci yang berbeda dan belum punya rumah ceremony.
 * Yang tidak pernah boleh pindah ke sini adalah spend key.
 */
return [
    'pool_id' => env('DWALLET_POOL_ID', 'pool_lokal'),

    /** issuer | replica — menentukan dari mana state dilipat (chain sendiri vs yang didengar). */
    'role' => env('DWALLET_ROLE', 'issuer'),

    'issuer_id' => env('DWALLET_ISSUER_ID', 'issuer_a'),

    /** Pubkey Ed25519 hex issuer pool — dipakai memverifikasi setiap block yang masuk. */
    'issuer_pubkey' => env('DWALLET_ISSUER_PUBKEY'),

    /** Seed issuer (hex 32 byte) — HANYA diisi di node penerbit. */
    'issuer_seed' => env('DWALLET_ISSUER_SEED'),

    'asset_spec_id' => env('DWALLET_ASSET_SPEC_ID', 'au-999-9'),

    'policy_bundle_hash' => env('DWALLET_POLICY_BUNDLE_HASH', 'policy_bundle_v1'),

    /** Identitas member node ini di pool (kosong di node yang bukan member). */
    'member_id' => env('DWALLET_MEMBER_ID'),

    'member_identity_seed' => env('DWALLET_MEMBER_IDENTITY_SEED'),

    /**
     * Berapa lama node boleh tidak mendengar apa pun di sebuah feed sebelum ia
     * menyatakan dirinya stale. Bukan "berapa umur block terakhir" — lihat
     * `FeedCursorRecord`.
     */
    'freshness_window_seconds' => (int) env('DWALLET_FRESHNESS_WINDOW', 900),

    /**
     * Batas jumlah transaksi per block. Angkanya soal ukuran kabel, bukan soal
     * benar/salah: block besar tetap sampai (kernel mendorongnya lewat ALPN
     * feed-sync), tapi ia berhenti muat di frame siaran gossip.
     */
    'max_transactions_per_block' => (int) env('DWALLET_MAX_TX_PER_BLOCK', 64),

    /** Minimal endorsement introducer untuk keanggotaan baru (10-identity-and-trust-net.md). */
    'minimum_endorsements' => (int) env('DWALLET_MINIMUM_ENDORSEMENTS', 2),
];
