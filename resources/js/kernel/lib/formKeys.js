// Semantik tombol untuk form & dialog — SATU sumber kebenaran untuk seluruh
// DLabsOS. Dipakai shell dialog kernel (Modal), composer chat (dchat,
// dchitchat, widgets/ai-chat, dcode/PlannerChat), dan field "commit on blur".
//
// Ada di kernel/lib/ (bukan disalin per komponen) karena dua alasan yang sudah
// terbukti merugikan di repo ini:
//
// 1. BISA DITES. `node --test` tak bisa mengompilasi `.svelte`, jadi aturan yang
//    ditulis inline di template tak pernah diuji — dan itulah kenapa varian
//    ad-hoc di bawah bisa berbeda-beda tanpa ada yang sadar.
//
// 2. ⚠️ ATURANNYA TAK BOLEH BEDA ANTAR PAKET. Sebelum file ini ada, "Enter itu
//    apa" ditulis ulang minimal 4 versi: ada yang cek `shiftKey`, ada yang
//    tidak; ada yang `preventDefault`, ada yang tidak; dan NOL yang mengecek
//    `isComposing`. Akibatnya keyboard prediktif/IME (CJK, dan swipe-typing di
//    perangkat sentuh) mengirim pesan setengah jadi saat user menekan Enter
//    untuk MEMILIH kandidat kata, bukan untuk mengirim.
//
// Prinsip: yang native dibiarkan native. Implicit submission `<form>` sudah
// menangani "Enter di input satu baris → klik tombol submit", termasuk aturan
// tombol `disabled` dan pengecualian `<textarea>`. Helper di sini hanya untuk
// yang memang TIDAK native: deteksi IME, Cmd/Ctrl+Enter, dan pemilahan target.

/** True untuk tombol Enter/Return apa pun (termasuk Enter di numpad). */
function isEnterKey(event) {
    return event.key === 'Enter';
}

/**
 * True selama IME (input method editor) sedang menyusun kata.
 *
 * `isComposing` adalah properti standar; `keyCode === 229` adalah sentinel lama
 * yang masih dikirim sebagian IME (terutama di Windows) ketika `isComposing`
 * belum sempat true. Dua-duanya dicek karena keduanya benar-benar muncul di
 * lapangan — melewatkan salah satunya berarti Enter "memilih kandidat kata"
 * ikut tersalah-artikan sebagai Enter "kirim".
 */
export function isComposing(event) {
    return event.isComposing === true || event.keyCode === 229;
}

/**
 * Enter "polos" yang berarti submit: tanpa Shift, tanpa Cmd/Ctrl/Alt, dan
 * bukan bagian dari komposisi IME.
 *
 * Shift+Enter SENGAJA tidak dihitung — di textarea itu newline, dan konsumen
 * yang bukan textarea pun tak punya alasan memperlakukannya sebagai submit.
 */
export function isEnterSubmit(event) {
    return (
        isEnterKey(event) &&
        !event.shiftKey &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !isComposing(event)
    );
}

/**
 * Cmd+Enter (macOS) ATAU Ctrl+Enter (Windows/Linux) — satu helper untuk dua
 * platform, supaya tak ada lagi komponen yang cuma mendukung salah satu.
 *
 * Ini jalur submit dari dalam `<textarea>`, tempat Enter polos harus tetap
 * menjadi newline.
 */
export function isCommandEnter(event) {
    return (
        isEnterKey(event) &&
        (event.metaKey || event.ctrlKey) &&
        // Sama ketatnya dengan isEnterSubmit: Cmd+Shift+Enter / Cmd+Alt+Enter
        // biasanya pintasan lain, bukan "kirim".
        !event.shiftKey &&
        !event.altKey &&
        !isComposing(event)
    );
}

/** Apakah event berasal dari elemen yang menerima ketikan teks bebas. */
export function isEditableTarget(event) {
    const el = event.target;
    return (
        el instanceof Element &&
        el.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]') != null
    );
}

/**
 * Apakah target menelan Enter sebagai karakter (textarea / contenteditable).
 * Di elemen ini Enter polos WAJIB dibiarkan lewat — mengubahnya jadi submit
 * membuat user tak bisa menulis paragraf.
 */
export function isMultilineTarget(event) {
    const el = event.target;
    if (!(el instanceof Element)) return false;
    return el.closest('textarea, [contenteditable=""], [contenteditable="true"]') != null;
}

/**
 * Handler keydown untuk composer chat: Enter kirim, Shift+Enter newline,
 * Cmd/Ctrl+Enter kirim, IME aman.
 *
 * `before` dijalankan lebih dulu dan boleh mengembalikan `true` untuk
 * mengklaim event — dipakai composer yang punya menu overlay sendiri (mention
 * di dchat, slash-command di ai-chat), yang harus memakai Enter untuk memilih
 * item alih-alih mengirim pesan.
 *
 *     <textarea on:keydown={composerKeydown({ send, before: menuKeydown })} />
 */
export function composerKeydown({ send, before = null }) {
    return (event) => {
        if (before && before(event) === true) return;
        if (!isEnterSubmit(event) && !isCommandEnter(event)) return;
        event.preventDefault();
        send(event);
    };
}

/**
 * Handler untuk field "commit on blur" (judul inline yang disimpan saat fokus
 * lepas): Enter menyelesaikan editing dengan mem-blur, bukan men-submit form
 * di sekelilingnya. `preventDefault` penting supaya Enter tidak sekalian
 * memicu implicit submission form induknya.
 */
export function commitOnEnter(event) {
    if (!isEnterSubmit(event)) return false;
    event.preventDefault();
    event.target?.blur?.();
    return true;
}
