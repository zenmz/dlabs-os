// Grid ikon desktop: ukuran sel, konversi pixel↔sel, pencarian sel bebas,
// rubber-band, dan "Rapikan". Logika murni tanpa DOM supaya bisa diuji — cacat
// penempatan di sini tak pernah melempar error, ikonnya cuma mendarat di tempat
// yang salah atau bertumpuk.
//
// Kolom 0 = paling kiri dari area yang TERSEDIA, bertambah ke kanan. Jangkarnya
// bukan tepi kanan meski itu kebiasaan macOS: di desktop ini tepi kanan ditempati
// rail widget (widgetLayoutStore menaruh surface rail di kolom grid paling kanan),
// jadi ikon pertama akan langsung tertimbun di belakangnya. `left` = lebar yang
// disisakan untuk dock, diukur pemanggil dari rail sungguhan supaya ikut
// menyesuaikan saat rail melebar jadi dua kolom.

export const CELL_W = 88;
export const CELL_H = 96;
export const EDGE_MARGIN = 16;

// Berapa kolom & baris yang muat di area desktop. `top` menyisakan ruang untuk
// taskbar yang bisa muncul/hilang.
export function gridMetrics({ width, height, top = 0, left = 0 }) {
    const usableW = Math.max(0, width - left - EDGE_MARGIN * 2);
    const usableH = Math.max(0, height - top - EDGE_MARGIN * 2);

    return {
        cols: Math.max(1, Math.floor(usableW / CELL_W)),
        rows: Math.max(1, Math.floor(usableH / CELL_H)),
        top,
        left,
        width,
        height,
    };
}

// Sel → kotak pixel (koordinat viewport).
export function cellToRect({ col, row }, metrics) {
    return {
        left: metrics.left + EDGE_MARGIN + col * CELL_W,
        top: metrics.top + EDGE_MARGIN + row * CELL_H,
        width: CELL_W,
        height: CELL_H,
    };
}

// Titik pixel → sel terdekat, dijepit ke dalam grid.
export function pointToCell({ x, y }, metrics) {
    const col = Math.floor((x - metrics.left - EDGE_MARGIN) / CELL_W);
    const row = Math.floor((y - metrics.top - EDGE_MARGIN) / CELL_H);

    return clampCell({ col, row }, metrics);
}

export function clampCell({ col, row }, metrics) {
    return {
        col: Math.min(Math.max(0, col), metrics.cols - 1),
        row: Math.min(Math.max(0, row), metrics.rows - 1),
    };
}

const cellKey = ({ col, row }) => `${col}:${row}`;

// Sel bebas TERDEKAT dari target. Ring Chebyshev cuma menentukan radius
// pencarian; di dalam satu ring bisa ada beberapa kandidat sama-sama valid, jadi
// dipilih yang jarak Euclidean-nya terpendek — ikon jadi "menempel pas" di
// tetangga terdekat alih-alih meloncat diagonal. Pola ini dipinjam dari
// findFreeSlot() milik widgetLayoutStore, yang terikat grid 24×14 sehingga tak
// bisa dipakai langsung di sini.
//
// Grid penuh → kembalikan target ter-clamp apa adanya: izinkan tumpuk sebagai
// upaya terakhir, daripada ikon macet tak bisa diletakkan di mana pun.
export function findFreeCell(target, occupied, metrics) {
    const taken = occupied instanceof Set ? occupied : new Set(occupied.map(cellKey));
    const start = clampCell(target, metrics);

    const fits = (col, row) =>
        col >= 0 && row >= 0 && col < metrics.cols && row < metrics.rows && ! taken.has(`${col}:${row}`);

    if (fits(start.col, start.row)) return start;

    const maxRadius = metrics.cols + metrics.rows;
    for (let radius = 1; radius <= maxRadius; radius++) {
        let best = null;
        let bestDist = Infinity;

        for (let dRow = -radius; dRow <= radius; dRow++) {
            for (let dCol = -radius; dCol <= radius; dCol++) {
                if (Math.max(Math.abs(dRow), Math.abs(dCol)) !== radius) continue;

                const col = start.col + dCol;
                const row = start.row + dRow;
                if (! fits(col, row)) continue;

                const dist = dCol * dCol + dRow * dRow;
                if (dist < bestDist) {
                    bestDist = dist;
                    best = { col, row };
                }
            }
        }

        if (best) return best;
    }

    return start;
}

// Slug yang ubinnya bersinggungan dengan kotak seleksi (rubber band).
// Bersinggungan, bukan tertutup penuh — menyapu sebagian ubin sudah dianggap
// memilihnya, seperti Finder.
export function cellsInRect(items, rect, metrics) {
    const x1 = Math.min(rect.x1, rect.x2);
    const x2 = Math.max(rect.x1, rect.x2);
    const y1 = Math.min(rect.y1, rect.y2);
    const y2 = Math.max(rect.y1, rect.y2);

    return items
        .filter((item) => {
            const box = cellToRect(item, metrics);

            return ! (
                box.left + box.width <= x1 ||
                box.left >= x2 ||
                box.top + box.height <= y1 ||
                box.top >= y2
            );
        })
        .map((item) => item.slug);
}

// "Rapikan": susun ulang dari kiri-atas, isi ke bawah dulu baru pindah kolom.
// Urutan slug yang masuk dipertahankan.
export function arrangeAll(items, metrics) {
    return items.map((item, i) => ({
        ...item,
        col: Math.floor(i / metrics.rows),
        row: i % metrics.rows,
    }));
}

// Pindahkan seluruh seleksi dengan offset sel yang sama, lalu selesaikan
// tabrakan satu per satu. Ikon yang TIDAK ikut dipindah adalah rintangan tetap;
// yang ikut pindah menempati sel barunya secara berurutan supaya dua anggota
// seleksi tak pernah mendarat di sel yang sama.
export function moveSelection(items, selectedSlugs, delta, metrics) {
    const selected = new Set(selectedSlugs);
    const taken = new Set(items.filter((i) => ! selected.has(i.slug)).map(cellKey));

    return items.map((item) => {
        if (! selected.has(item.slug)) return item;

        const spot = findFreeCell(
            { col: item.col + delta.col, row: item.row + delta.row },
            taken,
            metrics
        );
        taken.add(cellKey(spot));

        return { ...item, ...spot };
    });
}

// Sel bebas pertama dalam urutan baca kolom (kiri-atas ke bawah, lalu ke kanan)
// — dipakai saat menambah pintasan baru dari menu.
export function firstFreeCell(items, metrics) {
    const taken = new Set(items.map(cellKey));

    for (let col = 0; col < metrics.cols; col++) {
        for (let row = 0; row < metrics.rows; row++) {
            if (! taken.has(`${col}:${row}`)) return { col, row };
        }
    }

    return { col: 0, row: 0 };
}
