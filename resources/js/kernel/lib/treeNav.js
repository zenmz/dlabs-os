// Helper murni TreeView: meratakan pohon jadi baris terlihat & mencari ancestor.

const defaultKids = (node) => (Array.isArray(node?.children) ? node.children : undefined);

/**
 * Baris yang terlihat berurutan (pre-order); anak hanya ikut bila induknya open.
 * `getKids(node)` boleh mengembalikan undefined (belum termuat); `hasKids` opsional
 * untuk node lazy yang anaknya belum diketahui.
 * @returns {{node: any, id: any, level: number, parentId: any, hasKids: boolean}[]}
 */
export function flattenVisible(nodes, { getId, getKids = defaultKids, isOpen, hasKids } = {}) {
    const rows = [];
    const walk = (list, level, parentId) => {
        for (const node of list ?? []) {
            const id = getId(node);
            const kids = getKids(node);
            const expandable = hasKids ? !!hasKids(node) : !!kids?.length;
            rows.push({ node, id, level, parentId, hasKids: expandable });
            if (expandable && kids?.length && isOpen(node)) walk(kids, level + 1, id);
        }
    };
    walk(nodes, 0, undefined);
    return rows;
}

/** Id ancestor dari akar sampai induk langsung; [] bila di akar, null bila id tak ditemukan. */
export function ancestorsOf(nodes, id, { getId, getKids = defaultKids } = {}) {
    const walk = (list, path) => {
        for (const node of list ?? []) {
            const nid = getId(node);
            if (nid === id) return path;
            const found = walk(getKids(node), [...path, nid]);
            if (found) return found;
        }
        return null;
    };
    return walk(nodes, []);
}
