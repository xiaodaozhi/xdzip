import QtQuick

OperationField {
    id: root
    property bool invalid: false
    alignCapHeight: true
    font.pixelSize: Theme.mainToolbarSize
    leftPadding: Theme.entryViewerFindFieldInset
    rightPadding: Theme.entryViewerFindFieldInset
    background: OperationFrame {
        objectName: root.objectName + "Background"
        control: root
        outlineColor: root.invalid ? Theme.menuDanger
            : root.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
    }
}
