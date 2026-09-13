<?php

use App\Licensing\DomainSeparation;

return [
    'network_id' => DomainSeparation::NETWORK_ID,

    // Fallback root policy dipakai HANYA selama belum ada row Setting
    // `licensing_root_policy` (lihat App\Licensing\Store\RootPolicyStore —
    // root policy nyata DB-backed, bukan lagi ditulis
    // ke file config ini). root_keys KOSONG secara default = tak ada root
    // terkonfigurasi -> ingest event root-authored fail-closed (aman) sampai
    // diisi manual pasca root ceremony Fase 1 (php artisan
    // key:root:generate-share + key:root:aggregate) atau lewat panel
    // Bootstrap Root Policy (DMarketGovernance, prototipe).
    'root_policy' => [
        // `?: default`, bukan argumen default `env()`: env yang HADIR tapi KOSONG
        // (compose `${VAR:-}`, .env `VAR=`) membuat `env()` mengembalikan string
        // kosong, jadi default-nya terlewat dan `(int) ''` = 0 — threshold 0
        // ditolak RootPolicy, dan `valid_until` 0 berarti policy sudah kedaluwarsa
        // sejak epoch Unix. Keduanya gagal dengan cara yang tak menyebut env kosong
        // sebagai penyebabnya.
        'epoch' => (int) (env('LICENSING_ROOT_EPOCH') ?: 1),
        'threshold' => (int) (env('LICENSING_ROOT_THRESHOLD') ?: 2),
        'valid_from' => (int) (env('LICENSING_ROOT_VALID_FROM') ?: 0),
        'valid_until' => ($vu = env('LICENSING_ROOT_VALID_UNTIL')) !== null && $vu !== '' ? (int) $vu : null,
        // Genesis boleh ikut ter-bake ke instalasi lewat env (JSON array of
        // {key_id,pubkey}) — hanya PUBLIC key, jadi aman ikut image. Parsing di
        // sini sengaja lenient: JSON rusak jadi [] = tak ada root terkonfigurasi
        // = ingest root-authored fail-closed. Yang memeriksa dengan KERAS adalah
        // `license:root-policy:seed`, dan itu jalur yang disanksikan untuk
        // menanamkannya (lihat docs/00-reference/60-licensing.md).
        'root_keys' => is_array($k = json_decode((string) env('LICENSING_ROOT_KEYS', '[]'), true)) ? $k : [],
    ],

    // Gerbang endpoint POST /root/bootstrap (prototipe UI generate root
    // SENGAJA insecure — private key digenerate lewat proses server, bukan
    // CLI offline. Default NONAKTIF; JANGAN set true di .env produksi. Lihat
    // memory project_native-desktop-ui-future-direction — ini prototipe alur
    // UX utk native app nanti, bukan pola aman produksi.
    'allow_insecure_ui_bootstrap' => (bool) env('LICENSING_INSECURE_UI_BOOTSTRAP', false),

    // Lama masa coba per produk, dalam hari. SENGAJA di sini dan bukan di
    // manifest paket: manifest ikut di dalam paket yang dipasang user, jadi
    // kalau ia boleh menyebut lama trialnya sendiri, paket mana pun bisa
    // memberi dirinya trial abadi. Manifest cuma menyatakan BUTUH lisensi;
    // berapa lama boleh dicoba adalah keputusan server.
    //
    // `default` 0 = produk yang tak disebut di sini TIDAK menawarkan trial
    // (fail-closed). Batas atas 30 hari ditegakkan TrialService.
    'trial_days' => [
        'default' => 0,
        'dlabsos-dkit' => 30,
        // Core dapat masa coba PENUH 30 hari (batas atas yang ditegakkan
        // TrialService). Tanpa baris ini, `core_gate` yang dinyalakan pada
        // instalasi tanpa entitlement melempar pemiliknya ke restricted shell
        // SEKETIKA — `default` 0 berarti gerbang menutup di request pertama,
        // tanpa bantalan sehari pun: tanpa baris ini,
        // `require('dlabsos-core')` menjawab `absent`/`allowed:false` dan tak
        // ada baris trial yang lahir. Angka 30 disamakan dengan DKit: masa coba
        // OS tak masuk akal lebih pendek daripada masa coba satu galeri komponen.
        'dlabsos-core' => 30,
    ],

    // Gerbang lisensi CORE (restricted shell). Default NONAKTIF, dan itu
    // disengaja: menyalakannya membuat seluruh desktop — kecuali permukaan
    // pemulihan di kernel/license/restrictedShell.js — menuntut entitlement
    // `dlabsos-core`. Dinyalakan hanya sesudah masa coba terbukti bekerja di
    // instalasi nyata, karena salah sedikit di sini artinya pemiliknya sendiri
    // tak bisa masuk ke desktopnya.
    'core_gate' => (bool) env('LICENSING_CORE_GATE', false),

    // Permukaan yang tetap terbuka walau core tak berlisensi. BUKAN daftar
    // "yang gratis" — ini daftar "yang dibutuhkan untuk keluar dari keadaan
    // ini": membeli/mengaktifkan lisensi, menyalakan sinkronisasi mesh,
    // mengimpor bundle, mencadangkan data, dan mendiagnosa kenapa gerbangnya
    // menutup. Aturannya dari 50-runtime-enforcement.md §"Lisensi core dan
    // bootstrap": core TAK BOLEH mengunci user keluar total, justru
    // DMarket/DSystem/P2P-lah alat pemulihannya. Mengunci semuanya membuat
    // satu-satunya jalan keluar adalah mengedit database dari terminal — itu
    // bukan produk, itu jebakan.
    //
    // Daftarnya di server (bukan cuma di `kernel/license/restrictedShell.js`):
    // server perlu tahu daftarnya untuk menghitung dampak pengarmiran
    // (`GateReadiness`), dan dua salinan daftar yang sama pasti akan menyimpang.
    // Frontend membacanya lewat `/api/licenses/status`, respons yang sama yang
    // sudah dipakai untuk `core_gate`.
    //
    // WIDGET: hanya `metrics` yang masuk — saat desktop
    // terkunci, pertanyaan "mesinnya sendiri sehat atau tidak" harus tetap bisa
    // dijawab tanpa lisensi. `ai-chat` (butuh daemon + token OAuth sendiri) dan
    // `greeting` tidak: keduanya tak membantu memulihkan lisensi, dan daftar ini
    // bukan daftar "yang gratis".
    //
    // Widget lain yang TIDAK di daftar ini tak lagi berubah jadi LicenseGate di
    // tempatnya berdiri — surface-nya disembunyikan (lihat
    // `surfacesBlockedByCoreGate` di kernel/license/restrictedShell.js). Gerbang
    // yang menjelaskan diri tetap ada di WINDOW, tempat user membukanya sendiri.
    'recovery_surfaces' => [
        'dmarket',
        'dmarket-catalog',
        'dmarket-governance',
        'dmarket-order-approval',
        'dmarket-release-publishing',
        'dmarket-reseller',
        'dmarket-reseller-admin',
        // Jalur signing-request cert (operational-signer/reseller/release-signer
        // — ketiganya jalur pengganti plugin pendaftaran key yang sudah dihapus).
        // Bukan permukaan pemulihan PEMBELI, tapi node ini juga penjual: tanpa
        // kemampuan menerbitkan cert, pemulihan lisensi bisa mentok di langkah
        // yang tak bisa ditempuh sama sekali dari desktop yang terkunci.
        'dmarket-ops',
        'dsystem',
        'dchat',

        // Jalan keluar dari mesin yang terkunci justru sering datang dari node LAIN:
        // paket perbaikan dikirim lewat DNode. Menutupnya berarti gerbang lisensi ikut
        // menutup satu-satunya jalur pemulihan jarak jauh untuk node tanpa layar.
        'dnode',

        // Widget: diagnosa keadaan mesin saat desktop terkunci (lihat catatan di atas).
        'metrics',
    ],
];
