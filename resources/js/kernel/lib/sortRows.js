const isEmpty = (v) => v === null || v === undefined || v === '';

function compareValues(a, b) {
    if (typeof a === 'number' && typeof b === 'number') return a < b ? -1 : a > b ? 1 : 0;
    if (typeof a === 'string' && typeof b === 'string') {
        return a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true });
    }
    if (a instanceof Date && b instanceof Date) return a - b;
    return a < b ? -1 : a > b ? 1 : 0;
}

export function sortRows(rows, { key = null, dir = null, column = null, nullsLast = true, tieBreak = null } = {}) {
    if (!dir || (!key && !column)) return rows;
    const sign = dir === 'desc' ? -1 : 1;
    const read = (row) => (column?.sortValue ? column.sortValue(row) : row[key ?? column.key]);

    const entries = rows.map((row, index) => ({ row, index, value: read(row) }));
    entries.sort((x, y) => {
        if (nullsLast) {
            const xe = isEmpty(x.value), ye = isEmpty(y.value);
            if (xe !== ye) return xe ? 1 : -1;
            if (xe && ye) return tieBreak?.(x.row, y.row) || x.index - y.index;
        }
        const c = column?.compare ? column.compare(x.row, y.row) : compareValues(x.value, y.value);
        return c * sign || tieBreak?.(x.row, y.row) || x.index - y.index;
    });
    return entries.map((e) => e.row);
}
