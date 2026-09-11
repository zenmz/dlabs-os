// Gabungan seluruh entri katalog Design Kit. Urutan kategori = urutan tampil.
import overview from './overview.js';
import forms from './forms.js';
import layout from './layout.js';
import feedback from './feedback.js';
import brand from './brand.js';
import kernel from './kernel.js';
import roadmap from './roadmap.js';

export const CATEGORIES = [
    { key: 'all', label: 'Semua', icon: 'app-window' },
    { key: 'overview', label: 'Overview', icon: 'book-open' },
    { key: 'forms', label: 'Form controls', icon: 'settings' },
    { key: 'layout', label: 'Layout', icon: 'app-window' },
    { key: 'feedback', label: 'Feedback', icon: 'memory-stick' },
    { key: 'brand', label: 'Brand', icon: 'app-window' },
    { key: 'kernel', label: 'Kernel', icon: 'puzzle' },
    { key: 'roadmap', label: 'Roadmap', icon: 'puzzle' },
];

// overview di depan supaya jadi entri pertama (default selection).
export const CATALOG = [...overview, ...forms, ...layout, ...feedback, ...brand, ...kernel, ...roadmap];

// Filter client-side murni: cocokkan query ke nama/deskripsi/backedBy/kategori,
// dan (opsional) batasi kategori aktif.
export function filterCatalog(query, category) {
    const q = query.trim().toLowerCase();
    return CATALOG.filter((c) => {
        if (category && category !== 'all' && c.category !== category) return false;
        if (!q) return true;
        return (
            c.name.toLowerCase().includes(q) ||
            c.description.toLowerCase().includes(q) ||
            c.category.toLowerCase().includes(q) ||
            (c.backedBy || []).some((b) => b.toLowerCase().includes(q))
        );
    });
}
