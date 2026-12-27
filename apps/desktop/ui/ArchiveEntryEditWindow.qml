pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "archiveEntryEditWindow"
    required property var controller
    property var intent: ({})
    readonly property string token: intent.token || ""
    readonly property bool creating: Boolean(intent.creating)
    readonly property bool batch: Boolean(intent.batch)
    readonly property bool external: Boolean(intent.external)
    readonly property bool explanation: Boolean(intent.reason)
    readonly property bool renaming: creating || (Boolean(intent.rename) && !batch)
    readonly property bool canWrite: controller.canEditEntries && controller.sessionId === intent.session
    readonly property BatchEditor batchEditor: extraItem as BatchEditor
    readonly property bool escapeClosesFocusedWindow: !renaming
    readonly property string originalName: intent.name || ""
    readonly property ArchiveNameEditor nameEditor: extraItem as ArchiveNameEditor
    readonly property string proposedName: renaming && nameEditor ? nameEditor.name : ""
    readonly property bool changedName: renaming && (creating ? proposedName.length > 0 && proposedName !== ".txt" : proposedName !== originalName)
    readonly property bool validName: changedName && controller.validEntryName(proposedName)
    title: explanation ? qsTrId("editing.why") : external ? qsTrId("entryView.confirm")
        : batch ? qsTrId("editing.batch") : creating ? (intent.directory ? qsTrId("editing.folder") : qsTrId("editing.file"))
        : renaming ? qsTrId("entry.edit.rename") : qsTrId("entry.edit.delete")
    heading: external ? qsTrId("editing.external") : (explanation || batch || creating) ? title
        : renaming ? qsTrId("entry.edit.renameHeading") : qsTrId("entry.edit.deleteHeading")
    message: {
        if (explanation) return intent.reason;
        if (external) return canWrite ? qsTrId("entryView.confirmMessage") : (controller.editReason || qsTrId("entryView.sourceChanged"));
        if (renaming || batch || !token)
            return "";
        const count = Number(intent.count);
        const question = count === 1 ? qsTrId("entry.edit.deleteOne")
                                     : qsTrId("entry.edit.deleteMany", count);
        return intent.includesDirectory ? question + "\n" + qsTrId("entry.edit.deleteDescendants")
                                        : question;
    }
    itemPath: external ? originalName : (!renaming && !batch && Number(intent.count) === 1 ? intent.paths[0] : "")
    extraContent: external ? externalContent : batch ? batchContent : renaming ? nameContent
        : (intent.paths && intent.paths.length > 1 ? deletionContent : null)

    function configure(value: var) {
        if (!value.token && !value.reason)
            return;
        intent = value;
        present();
        if (batch && batchEditor) batchEditor.focusInput();
        else if (renaming && nameEditor)
            nameEditor.editName(originalName, Boolean(intent.directory));
        else
            cancelButton.forceActiveFocus();
    }
    function submit() {
        if (external) {
            if (controller.resolveExternal(token, 1, root)) close();
            return;
        }
        if (token && (!batch || (batchEditor && batchEditor.preview.valid)) && (!renaming || validName) && controller.startEntryEdit(token, proposedName))
            close();
    }
    onVisibleChanged: if (!visible) {
        if (token && !external) controller.discardEntryEdit(token);
        intent = ({});
    }

    component ConfirmationField: OperationField {
        density: Theme.operationCreateDensity
        implicitHeight: Theme.operationFormHeight(fieldLineHeight)
    }
    Component { id: externalContent; EntryChangeList { items: [DiskPaths.toNativeSeparators(root.intent.path || "")] } }
    Component { id: batchContent; BatchEditor {} }
    Component { id: deletionContent; EntryChangeList { items: root.intent.paths || [] } }
    component BatchEditor: ColumnLayout {
        id: batchForm
        spacing: Theme.confirmationSectionGap
        property var preview: ({})
        function focusInput() { pattern.forceActiveFocus(); schedule(); }
        function schedule() { preview = ({}); debounce.restart(); }
        Timer {
            id: debounce
            interval: 160
            onTriggered: batchForm.preview = root.controller.previewNames(root.token, mode.currentIndex, pattern.text, replacement.text)
        }
        OperationSelect {
            id: mode
            density: Theme.operationCreateDensity
            implicitHeight: Theme.operationFormHeight(fieldLineHeight)
            objectName: "batchRenameMode"
            Layout.fillWidth: true
            model: [qsTrId("entryView.replace"), qsTrId("editing.regex"), qsTrId("editing.affix"),
                    qsTrId("editing.number"), qsTrId("editing.lower"), qsTrId("editing.upper")]
            Accessible.name: qsTrId("editing.batch")
            onActivated: batchForm.schedule()
        }
        RowLayout {
            visible: mode.currentIndex < 4
            Layout.fillWidth: true
            spacing: Theme.operationResultCardGap
            ConfirmationField {
                id: pattern
                objectName: "batchRenamePattern"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 1
                placeholderText: mode.currentIndex < 2 ? qsTrId("entryView.find") : qsTrId("editing.prefix")
                Accessible.name: placeholderText
                maximumLength: 255
                onTextChanged: batchForm.schedule()
                onAccepted: root.submit()
            }
            ConfirmationField {
                id: replacement
                objectName: "batchRenameReplacement"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 1
                visible: mode.currentIndex < 3
                placeholderText: mode.currentIndex === 2 ? qsTrId("editing.suffix") : qsTrId("entryView.replaceWith")
                Accessible.name: placeholderText
                maximumLength: 255
                onTextChanged: batchForm.schedule()
                onAccepted: root.submit()
            }
        }
        EntryChangeList { pairs: true; items: batchForm.preview.rows || [] }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: batchForm.preview.error || ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font: root.messageItem.font
            color: Theme.menuDanger
        }
    }
    Component {
        id: nameContent
        ArchiveNameEditor {}
    }
    component ArchiveNameEditor: ColumnLayout {
        readonly property alias name: nameField.text
        spacing: Theme.confirmationSectionGap
        function editName(value: string, directory: bool) {
            nameField.text = value;
            nameField.forceActiveFocus();
            const extension = directory ? -1 : value.lastIndexOf(".");
            if (root.creating)
                nameField.cursorPosition = 0;
            else
                nameField.select(0, extension > 0 ? extension : value.length);
        }
        ConfirmationField {
            id: nameField
            objectName: "archiveEntryNameField"
            Layout.fillWidth: true
            font.family: Theme.userDataFontFamily
            Accessible.name: qsTrId("entry.edit.newName")
            Keys.onEscapePressed: root.close()
            onAccepted: root.submit()
        }
        Text {
            objectName: "archiveEntryNameError"
            Layout.fillWidth: true
            visible: root.changedName && !root.validName
            text: qsTrId("entry.edit.invalidName")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.menuDanger
            font: root.messageItem.font
        }
    }

    OperationFooterButton {
        id: cancelButton
        objectName: "archiveEntryEditCancel"
        text: root.external ? qsTrId("editing.ignore") : root.explanation ? qsTrId("shell.close") : qsTrId("entry.edit.cancel")
        Keys.onEscapePressed: root.close()
        onClicked: {
            if (root.external) root.controller.resolveExternal(root.token, 0, root);
            root.close();
        }
    }
    OperationFooterButton {
        visible: root.external
        text: qsTrId("entryView.export")
        enabled: !root.controller.busy
        onClicked: if (root.controller.resolveExternal(root.token, 2, root)) root.close()
    }
    OperationFooterButton {
        objectName: "archiveEntryEditConfirm"
        visible: !root.explanation
        text: root.external ? qsTrId("create.updatePreset") : root.creating ? qsTrId("plan.create") : root.title
        primary: true
        enabled: root.external ? root.canWrite : root.token.length > 0 && (!root.renaming || root.validName)
            && (!root.batch || Boolean(root.batchEditor && root.batchEditor.preview.valid))
        Keys.onEscapePressed: root.close()
        onClicked: root.submit()
    }
}
