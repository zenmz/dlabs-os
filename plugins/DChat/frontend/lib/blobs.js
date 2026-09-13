// State-machine byte berkas (blob) DChat: siapa yang sudah ditarik, siapa yang gagal, dan
// kapan boleh ditarik ulang. Byte file/foto/voice TIDAK ikut pesan — pesan cuma bawa
// `file.id` (sha256), byte-nya ditarik terpisah dari daemon PENGIRIM lewat `svc.pullFile`.
// Konsekuensinya byte hanya bisa datang saat pengirim online, jadi status 'missing' itu
// keadaan normal (peer offline), bukan error — bukan alasan menyembunyikan pesannya.
//
// Peta status di-GANTI (objek baru), bukan dimutasi in-place. Pemiliknya `$state` yang
// dibaca komponen legacy-mode (MessageBubble): menambah key ke objek yang sama TIDAK
// menggugah render, jadi status baru tak pernah sampai ke layar — itu yang bikin
// placeholder "menunggu pengirim" & cache-bust `?v=r` tak pernah muncul. Idiom yang sama
// dipakai `convMeta`/`convFlags` di store. Sengaja modul murni tanpa runes supaya bisa
// diuji `node --test`.

/**
 * @param {object} deps
 * @param {{ pullFile:(peer:string,id:string)=>Promise<any>, fileUrl:(id:string)=>string }} deps.svc
 * @param {() => Record<string, undefined|'pending'|'ready'|'missing'>} deps.getState peta blob-id → status
 * @param {(next:Record<string,string|undefined>) => void} deps.setState pasang peta BARU
 * @param {() => Iterable<Array<object>>} deps.messages daftar-daftar pesan (per topic)
 */
export function createBlobTracker({ svc, getState, setState, messages }) {
    const statusOf = (id) => getState()[id];
    const mark = (id, status) => setState({ ...getState(), [id]: status });

    /** URL untuk <img>/<video>/<audio>; '' = jangan render media (byte belum ada). */
    function mediaSrc(f) {
        if (f?.localUrl) return f.localUrl;
        if (!f?.id) return '';
        const st = statusOf(f.id);
        if (st === 'missing') return '';
        const url = svc.fileUrl(f.id);
        // Cache-bust HANYA saat byte baru mendarat — src sebelumnya sudah di-cache sbg 404.
        return st === 'ready' ? `${url}?v=r` : url;
    }

    function blobStatus(f) { return f?.id ? statusOf(f.id) : undefined; }

    /** Tarik byte sekali saja per id; 'pending'/'ready' = jangan ganggu. */
    async function ensureBlob(m) {
        const f = m?.file;
        if (!f?.id || f.localUrl) return;
        const id = f.id;
        const st = statusOf(id);
        if (st === 'ready' || st === 'pending') return;
        mark(id, 'pending');
        try {
            const res = await svc.pullFile(m.author, id);
            mark(id, res?.ok ? 'ready' : 'missing');
        } catch (_) {
            mark(id, 'missing');
        }
    }

    /** Tombol "coba lagi" — buka gerbang lalu tarik. */
    function retryBlob(m) { if (m?.file?.id) { mark(m.file.id, undefined); ensureBlob(m); } }

    /** Event 'file' dari daemon: byte mendarat tanpa kita minta. */
    function markReady(id) { if (id) mark(id, 'ready'); }

    /**
     * Peer balik online → tarik ulang byte yang tadinya gagal. Hanya file KIRIMAN peer itu:
     * pull selalu ditujukan ke author, jadi peer lain yang online tak membantu file ini.
     * Catatan: dengan custody (kernel `custody.rs`) author bukan lagi satu-satunya sumber —
     * penitip bisa MENDORONG byte-nya kapan saja, dan itu masuk lewat event 'file' →
     * `markReady`, bukan lewat fungsi ini.
     */
    function retryMissingBlobsFrom(peer) {
        for (const list of messages()) {
            for (const m of list) {
                if (m.author !== peer || !m.file?.id || m.file.localUrl) continue;
                if (statusOf(m.file.id) !== 'missing') continue;
                mark(m.file.id, undefined); // buka gerbang ensureBlob (skip 'ready'/'pending')
                ensureBlob(m);
            }
        }
    }

    return { mediaSrc, blobStatus, ensureBlob, retryBlob, markReady, retryMissingBlobsFrom };
}
