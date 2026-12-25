pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0

// Reserve the same line for UI strings and user data, regardless of the
// current selection. Align the visible glyphs separately from the line box.
TextMetrics {
    id: metrics
    readonly property FontMetrics ui: FontMetrics { font: UiFonts.useFamily(metrics.font, Theme.uiFontFamily) }
    readonly property FontMetrics dataFont: FontMetrics { font: UiFonts.useFamily(metrics.font, Theme.userDataFontFamily) }
    readonly property real lineHeight: Math.ceil(Math.max(ui.height, dataFont.height))
    elide: Qt.ElideMiddle
    property bool editing: false
    // Keep the caret on the same baseline while the user types.
    property real editingCenter: 0
    property bool alignCapHeight: false
    function glyphCenter(): real {
        // Measure the letter body in the actual fallback font. A descender
        // in one value must not raise its baseline above the adjacent action.
        const sample = alignCapHeight ? elidedText.toUpperCase() : elidedText;
        const ink = UiFonts.visualTextBounds(sample, font, elideWidth, false);
        return ink.height > 0 ? ink.y + ink.height / 2 : lineHeight / 2;
    }
    onEditingChanged: if (editing) editingCenter = glyphCenter() / Math.max(1, lineHeight)
    function topInset(available: real): real {
        return available / 2 - (editing && editingCenter ? editingCenter * lineHeight : glyphCenter());
    }
}
