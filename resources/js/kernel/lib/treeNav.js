// Pure TreeView helpers: flatten a tree into visible rows and find ancestors.

const defaultKids = (node) => (Array.isArray(node?.children) ? node.children : undefined);

/** Visible rows in pre-order; children only when the parent is open. `getKids(node)` may return undefined (not loaded); `hasKids` is optional for lazy nodes. */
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

/** Ancestor ids from the root to the direct parent; [] at the root, null if the id is not found. */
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
