pragma Singleton
import QtQuick
import Xdzip.Settings 1.0

QtObject {
    id: layout
    property var columnWidths: [0, 0, 0, 0, 0]
    property var order: [0, 1, 2, 3, 4]
    property var hidden: []
    readonly property var shown: order.filter(id => !hidden.includes(id))
    function restore(config) {
        const list = v => v && typeof v !== "string" && Number.isInteger(v.length) && v.length <= 64 ? Array.from(v) : [];
        const ids = list(config.order);
        const widths = list(config.widths);
        const excluded = list(config.hidden);
        if (ids.length === 5 && [0, 1, 2, 3, 4].every(id => ids.includes(id)))
            order = ids;
        hidden = [1, 2, 3, 4].filter(id => excluded.includes(id));
        if (widths.length === 5)
            columnWidths = widths.map(v => Number.isFinite(v) && v >= 0 && v <= 2048 ? v : 0);
    }
    Component.onCompleted: restore(AppSettings.columns)
    function persist() {
        AppSettings.storeColumns({widths: columnWidths, order, hidden});
    }
    function resizeColumn(column: int, width: real) {
        if (column < 0 || column >= columnWidths.length || !isFinite(width)) return;
        const widths = columnWidths.slice();
        widths[column] = Math.min(2048, Math.max(0, width));
        columnWidths = widths;
    }
    function resetColumn(column: int) { resizeColumn(column, 0); persist(); }
    function toggle(id: int) {
        if (id < 1 || id > 4) return;
        hidden = hidden.includes(id) ? hidden.filter(v => v !== id) : hidden.concat([id]);
        persist();
    }
    function move(id: int, target: int) {
        if (id === target || !shown.includes(id) || !shown.includes(target)) return;
        const next = order.slice();
        next.splice(order.indexOf(id), 1);
        next.splice(order.indexOf(target), 0, id);
        order = next;
        persist();
    }
    function reset() {
        order = [0, 1, 2, 3, 4];
        columnWidths = [0, 0, 0, 0, 0];
        hidden = [];
        persist();
    }
}
