pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import Xdzip.Settings 1.0
import "DiskPaths.js" as DiskPaths

// Common result-detail row. Status is a backend outcome, never inferred from text.
Rectangle {
    id: root
    required property var entry
    property bool actions: false
    signal revealOutput()
    property bool diskOutput: false
    property bool showReason: false
    property bool showBottomBorder: true
    property bool showDetailReason: false
    readonly property bool incomplete: entry.status === "unfinished"
    readonly property string reason: entry.reason || entry.error || ({disk_full: qsTrId("ui.1eeed25bf9dd"), source_changed: qsTrId("ui.89c590068e9d"), integrity_error: qsTrId("ui.a096c1176981"), cancelled: qsTrId("ui.a37778f17c5f"), output_io: qsTrId("ui.55039130fcb8")})[entry.errorCode] || entry.statusLabel || qsTrId("ui.6707de42c29d")
    implicitHeight: Math.max(Theme.operationResultRowHeight, labels.implicitHeight + 16, statusLabel.implicitHeight + 20)
    color: incomplete && !showReason ? (Theme.resultWarningSurface) : Theme.surface
    RowLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 12
        UiIcon {
            source: AssetLibrary.fileIcon(root.entry.name, false, false)
            Layout.preferredWidth: 28; Layout.preferredHeight: 32
            fillMode: Image.PreserveAspectFit
        }
        ColumnLayout {
            id: labels
            Layout.fillWidth: true; spacing: 2
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.mainToolbarContentGap
                OperationPathText {
                    visible: text.length > 0
                    Layout.maximumWidth: labels.width * 0.42
                    text: root.entry.originalName || ""
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Math.round(Theme.operationResultBodySize)
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    color: Theme.textSecondary
                }
                UiIcon {
                    visible: Boolean(root.entry.originalName)
                    Layout.preferredWidth: Theme.mainViewIconSize
                    Layout.preferredHeight: Theme.mainViewIconSize
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "arrow-right.png"
                }
                OperationPathText {
                    objectName: "resultFileName"
                    Layout.fillWidth: true
                    text: root.diskOutput && root.entry.status === "completed"
                        ? DiskPaths.toNativeSeparators(root.entry.name) : root.entry.name
                    font.family: Theme.userDataFontFamily
                    textFormat: Text.PlainText; elide: Text.ElideMiddle
                    font.pixelSize: Math.round(Theme.operationResultBodySize)
                    lineHeight: Math.round(18 * Theme.fontScale); lineHeightMode: Text.FixedHeight
                    font.bold: !root.actions; color: Theme.text
                }
            }
            Text {
                visible: root.showDetailReason && root.incomplete && root.reason !== (root.entry.statusLabel || qsTrId("ui.6707de42c29d"))
                Layout.fillWidth: true; text: root.reason; textFormat: Text.PlainText; wrapMode: Text.Wrap
                font.family: Theme.userDataFontFamily; font.pixelSize: Math.round(Theme.operationResultNoteSize)
                color: Theme.textSecondary
            }
            Text {
                visible: root.entry.size !== null && root.entry.size !== undefined
                font.family: Theme.userDataFontFamily
                text: Number(root.entry.size) >= 1000000 ? (Number(root.entry.size) / 1000000).toFixed(1) + " MB" : Number(root.entry.size) >= 1000 ? (Number(root.entry.size) / 1000).toFixed(1) + " KB" : root.entry.size + " B"
                font.pixelSize: Math.round(Theme.operationResultNoteSize); color: Theme.textSecondary
                lineHeight: Math.round(16 * Theme.fontScale); lineHeightMode: Text.FixedHeight
            }
        }
        OperationButton {
            objectName: "resultRowAction"
            visible: root.actions && (root.incomplete || root.entry.status === "completed")
            text: root.incomplete ? qsTrId("desktop.copy") : qsTrId("review.locate")
            Accessible.name: text + " " + root.entry.name
            onClicked: {
                if (root.incomplete)
                    AppSettings.copyPath([root.entry.name, root.entry.errorCode, root.reason].filter(Boolean).join("\n"));
                else root.revealOutput();
            }
        }
        UiIcon {
            id: statusIcon
            objectName: "resultFileStatusIcon"
            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + (root.incomplete ? "status-warning" : root.entry.status === "skipped" ? "status-skipped" : "status-partial-success") + ".png"
            Layout.preferredWidth: 20; Layout.preferredHeight: 20
        }
        Text {
            id: statusLabel
            objectName: "resultFileStatusLabel"
            font.family: root.showReason || root.entry.statusLabel ? Theme.userDataFontFamily : Theme.uiFontFamily
            text: root.showReason ? root.reason : root.entry.statusLabel || (root.incomplete ? qsTrId("ui.6707de42c29d") : root.entry.status === "skipped" ? qsTrId("ui.71e95b289aad") : qsTrId("ui.f28461bb49c8"))
            textFormat: Text.PlainText; wrapMode: Text.Wrap
            Layout.maximumWidth: Math.max(88, root.width * 0.3)
            font.pixelSize: Math.round(Theme.operationResultBodySize)
            color: root.incomplete ? (Theme.resultWarningInk) : root.entry.status === "skipped" ? Theme.textSecondary : Theme.accentInk
            readonly property rect glyphBounds: UiFonts.visualTextBounds(text, font, width, lineCount > 1)
            transform: Translate {
                y: statusLabel.glyphBounds.height > 0
                   ? statusIcon.y + statusIcon.height / 2
                     - statusLabel.y - statusLabel.glyphBounds.y - statusLabel.glyphBounds.height / 2
                   : 0
            }
        }
    }
    Rectangle { visible: root.showBottomBorder; anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: Theme.operationCardBorder }
}
