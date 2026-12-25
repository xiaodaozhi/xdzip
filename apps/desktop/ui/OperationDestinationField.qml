pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

Rectangle {
    id: root
    required property real density
    required property string fieldAccessibleName
    property alias text: path.text
    property string previewText: text
    readonly property alias input: path
    readonly property real iconInset: contentRow.x + folder.x
    readonly property real textInset: contentRow.x + path.x + path.leftPadding
    property alias fieldObjectName: path.objectName
    property alias changeButtonObjectName: changeTarget.objectName
    property alias changeEnabled: changeTarget.enabled
    property bool finishEditingOnKeys: false
    signal editingFinished()
    signal finishEditingRequested()
    signal changeRequested()

    function unit(value: real): real { return value * density; }
    function setPath(value: string) {
        path.text = DiskPaths.toNativeSeparators(value);
    }

    implicitHeight: Math.max(unit(44), path.fieldLineHeight + unit(10), changeTarget.implicitHeight + unit(10))
    radius: unit(6)
    color: Theme.surface
    border.color: Theme.operationFieldBorder
    border.width: 1

    RowLayout {
        id: contentRow
        anchors.fill: parent
        anchors.margins: root.unit(5)
        // Keep the button's right inset equal to its vertical clearance at larger font sizes.
        anchors.rightMargin: (root.height - changeTarget.height) / 2
        spacing: root.unit(Theme.operationControlDestinationIconGap)

        UiIcon {
            id: folder
            objectName: root.objectName + "Folder"
            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "folder.png"
            Layout.preferredWidth: root.unit(Theme.operationControlDestinationIconSize)
            Layout.preferredHeight: Layout.preferredWidth
            Layout.leftMargin: root.unit(Theme.operationControlDestinationIconInset) - contentRow.anchors.leftMargin
            Accessible.ignored: true
        }
        OperationField {
            id: path
            alignCapHeight: true
            density: root.density
            framed: false
            previewText: DiskPaths.toNativeSeparators(root.previewText)
            font.family: Theme.userDataFontFamily
            Layout.fillWidth: true
            Layout.fillHeight: true
            Accessible.name: root.fieldAccessibleName
            onEditingFinished: {
                root.setPath(text);
                root.editingFinished();
            }
            Keys.enabled: root.finishEditingOnKeys
            Keys.priority: Keys.BeforeItem
            Keys.onPressed: event => {
                if ([Qt.Key_Escape, Qt.Key_Return, Qt.Key_Enter].includes(event.key)) {
                    root.finishEditingRequested();
                    event.accepted = true;
                }
            }
            Keys.onReturnPressed: event => {
                root.finishEditingRequested();
                event.accepted = true;
            }
            Keys.onEnterPressed: event => {
                root.finishEditingRequested();
                event.accepted = true;
            }
        }
        AppButton {
            id: changeTarget
            verticalInset: 2.5
            surfaceColor: Theme.operationButtonSurface
            outlineColor: Theme.operationFieldBorder
            text: qsTrId("ui.6b01fce4dbea")
            labelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
            baseHeight: root.unit(30)
            cornerRadius: root.unit(6)
            horizontalInset: root.unit(17)
            minimumWidth: root.unit(86)
            onClicked: root.changeRequested()
        }
    }
}
