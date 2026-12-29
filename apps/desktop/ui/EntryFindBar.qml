pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

FocusScope {
    id: root
    objectName: "entryFindBar"
    property alias query: queryField.text
    readonly property alias replacement: replacementField.text
    property bool editable: false
    property bool editEnabled: false
    property bool replacing: false
    property bool regex: false
    property bool pending: false
    property bool failed: false
    property real current: 0
    property real total: 0
    readonly property bool noMatch: query.length > 0 && !pending && !failed && total === 0
    readonly property bool canNavigate: !pending && !failed && total > 0
    readonly property bool canReplace: editEnabled && canNavigate && current > 0
    readonly property real controlHeight: Math.max(Theme.mainTabControlSize, Theme.mainToolbarSize + 14)
    signal navigate(bool forward)
    signal replaceRequested(bool all)
    signal dismiss()

    implicitHeight: rows.implicitHeight + 2 * Theme.entryViewerFindPanelInset
    implicitWidth: Theme.entryViewerFindWidth
    onEditableChanged: if (!editable) replacing = false

    function focusQuery() {
        queryField.forceActiveFocus();
        queryField.selectAll();
    }

    function acceptQuery(event) {
        root.navigate((event.modifiers & Qt.ShiftModifier) === 0);
        event.accepted = true;
    }

    component FindIcon: ArchiveAction {
        implicitHeight: root.controlHeight
        implicitWidth: Theme.mainTabControlSize
        glyphSize: Theme.mainViewIconSize
        Accessible.name: explanation
    }

    component FindField: OperationField {
        alignCapHeight: true
        implicitHeight: root.controlHeight
        font.pixelSize: Theme.mainToolbarSize
        leftPadding: 8
        rightPadding: 8
        background: OperationFrame {
            control: parent
            outlineColor: parent.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
        }
    }

    component ReplaceButton: AppButton {
        baseHeight: root.controlHeight
        labelSize: Theme.mainToolbarSize
        horizontalInset: 8
        leftPadding: horizontalInset
        rightPadding: horizontalInset
        verticalInset: 4
        cornerRadius: Theme.mainControlRadius
        surfaceColor: Theme.canvas
        outlineColor: Theme.operationFieldBorder
    }

    CommandMenuBackground { anchors.fill: parent }

    ColumnLayout {
        id: rows
        width: root.width - 2 * Theme.entryViewerFindPanelInset
        anchors.centerIn: parent
        spacing: Theme.entryViewerFindPanelInset
        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.entryViewerFindGap
            FindIcon {
                visible: root.editable
                objectName: "entryFindToggleReplace"
                asset: root.replacing ? "chevron-down" : "chevron-right"
                explanation: root.replacing ? qsTrId("entryView.hideReplace") : qsTrId("entryView.showReplace")
                onClicked: {
                    root.replacing = !root.replacing;
                    if (root.replacing)
                        replacementField.forceActiveFocus();
                    else
                        root.focusQuery();
                }
            }
            FindField {
                id: queryField
                objectName: "entryFindQuery"
                readonly property bool keepFocusOnEnter: true
                Layout.fillWidth: true
                leftPadding: searchIcon.width + 14
                rightPadding: counter.visible ? counter.width + 14 : 8
                placeholderText: qsTrId("entryView.find")
                Accessible.name: placeholderText
                Accessible.description: counter.Accessible.name
                Keys.onReturnPressed: event => root.acceptQuery(event)
                Keys.onEnterPressed: event => root.acceptQuery(event)
                background: OperationFrame {
                    control: queryField
                    outlineColor: root.noMatch || root.failed ? Theme.menuDanger
                        : queryField.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
                }
                UiIcon {
                    id: searchIcon
                    x: 7
                    anchors.verticalCenter: parent.verticalCenter
                    width: Theme.mainViewIconSize
                    height: width
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "entry-find.png"
                }
                Rectangle {
                    x: counter.x - 6
                    anchors.verticalCenter: parent.verticalCenter
                    width: 1
                    height: counter.implicitHeight
                    visible: counter.visible
                    color: Theme.border
                }
                Text {
                    id: counter
                    objectName: "entryFindCounter"
                    anchors.right: parent.right
                    anchors.rightMargin: 7
                    anchors.verticalCenter: parent.verticalCenter
                    visible: root.query.length > 0
                    text: !root.query.length ? "" : root.pending ? "…" : root.failed ? "—"
                        : qsTrId("entryView.findCount").arg(String(root.current)).arg(String(root.total))
                    font.pixelSize: Theme.mainStatusSize
                    font.features: ({ "tnum": 1 })
                    color: root.noMatch || root.failed ? Theme.menuDanger : Theme.textSecondary
                    Accessible.name: !visible ? "" : root.failed ? (root.regex ? qsTrId("editor.regexError") : qsTrId("entryView.readFailed"))
                        : root.pending ? qsTrId("entryView.finding")
                        : root.noMatch ? qsTrId("entryView.noMatch") : text
                    CommandTooltip {
                        requested: counterHover.hovered && (root.noMatch || root.failed || root.pending)
                        text: counter.Accessible.name
                    }
                    HoverHandler { id: counterHover }
                }
            }
            ReplaceButton {
                id: regexButton
                objectName: "editorRegex"
                text: ".*"
                checkable: true
                checked: root.regex
                Accessible.name: qsTrId("editor.regex")
                surfaceColor: checked ? Theme.controlPressed : Theme.canvas
                outlineColor: checked ? Theme.accentInk : Theme.operationFieldBorder
                onClicked: root.regex = checked
                CommandTooltip {
                    requested: regexButton.hovered
                    text: qsTrId("editor.regex")
                }
            }
            FindIcon {
                objectName: "entryFindPrevious"
                enabled: root.canNavigate && (root.total > 1 || root.current === 0)
                asset: "chevron-up"
                explanation: qsTrId("entryView.findPrevious")
                onClicked: root.navigate(false)
            }
            FindIcon {
                objectName: "entryFindNext"
                enabled: root.canNavigate && (root.total > 1 || root.current === 0)
                asset: "chevron-down"
                explanation: qsTrId("entryView.findNext")
                onClicked: root.navigate(true)
            }
            Rectangle {
                Layout.preferredWidth: 1
                Layout.preferredHeight: Theme.mainViewIconSize
                color: Theme.border
            }
            FindIcon {
                objectName: "entryFindClose"
                asset: "close"
                explanation: qsTrId("entryView.closeFind")
                onClicked: root.dismiss()
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.mainTabControlSize + Theme.entryViewerFindGap
            visible: root.editable && root.replacing
            spacing: Theme.entryViewerFindPanelInset
            FindField {
                id: replacementField
                objectName: "entryFindReplacement"
                Layout.fillWidth: true
                placeholderText: qsTrId("entryView.replaceWith")
                Accessible.name: placeholderText
                onAccepted: if (root.canReplace) root.replaceRequested(false)
            }
            ReplaceButton {
                objectName: "entryFindReplace"
                enabled: root.canReplace
                text: qsTrId("entryView.replace")
                onClicked: root.replaceRequested(false)
            }
            ReplaceButton {
                objectName: "entryFindReplaceAll"
                enabled: root.editEnabled && root.canNavigate
                text: qsTrId("entryView.replaceAll")
                onClicked: root.replaceRequested(true)
            }
        }
    }
}
