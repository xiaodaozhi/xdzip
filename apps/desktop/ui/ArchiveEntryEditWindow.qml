pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "archiveEntryEditWindow"
    required property var controller
    property var intent: ({})
    property string undoNotice: ""
    signal saveSelectionRequested()
    property var correction: null
    function correct() {
        const saved = correction;
        if (!saved || saved.context !== controller.editContext) return;
        const next = saved.creating ? controller.prepareNewEntry(saved.directory)
            : controller.prepareEntryEdit(-1, controller.sessionId, "", saved.rename);
        if (!next.token) return;
        configure(next);
        if (saved.batch && batchEditor) batchEditor.restore(saved.batch);
        else if (renaming && nameEditor) nameEditor.editName(saved.name, saved.directory);
    }
    readonly property string token: intent.token || ""
    readonly property bool protection: Boolean(intent.protection)
    readonly property PasswordEditor passwordEditor: extraItem as PasswordEditor
    readonly property bool creating: Boolean(intent.creating)
    readonly property bool batch: Boolean(intent.batch)
    readonly property bool external: Boolean(intent.external)
    readonly property bool explanation: Boolean(intent.reason)
    readonly property bool renaming: creating || (Boolean(intent.rename) && !batch)
    readonly property bool canWrite: !intent.sourceChanged && intent.copyChanged !== false && controller.canEditEntries && controller.sessionId === intent.session
    readonly property BatchEditor batchEditor: extraItem as BatchEditor
    readonly property bool escapeClosesFocusedWindow: !renaming
    readonly property string originalName: intent.name || ""
    readonly property ArchiveNameEditor nameEditor: extraItem as ArchiveNameEditor
    readonly property string proposedName: renaming && nameEditor ? nameEditor.name : ""
    readonly property bool changedName: renaming && (creating ? proposedName.length > 0 && proposedName !== ".txt" : proposedName !== originalName)
    readonly property bool validName: changedName && controller.validEntryName(proposedName)
    title: protection ? (intent.protection === 2 ? qsTrId("protection.change") : qsTrId("protection.add"))
        : explanation ? qsTrId("editing.why") : external ? qsTrId("entryView.confirm")
        : batch ? qsTrId("editing.batch") : creating ? (intent.directory ? qsTrId("editing.folder") : qsTrId("editing.file"))
        : renaming ? qsTrId("entry.edit.rename") : qsTrId("entry.edit.delete")
    heading: protection ? title : external ? (intent.sourceChanged
             ? (intent.copyChanged ? qsTrId("editing.bothChanged") : qsTrId("editing.sourceOnly"))
             : qsTrId("editing.external")) : (explanation || batch || creating) ? title
        : renaming ? qsTrId("entry.edit.renameHeading") : qsTrId("entry.edit.deleteHeading")
    message: {
        if (protection) return qsTrId("protection.rebuild");
        if (explanation) return intent.reason;
        if (external && intent.sourceChanged) return qsTrId("editing.exportInstead");
        if (external) return canWrite ? qsTrId("entryView.confirmMessage") + "\n" + undoNotice : (controller.editReason || qsTrId("entryView.sourceChanged"));
        if (renaming || batch || !token)
            return "";
        const count = Number(intent.count);
        const question = count === 1 ? qsTrId("entry.edit.deleteOne")
                                     : qsTrId("entry.edit.deleteMany", count);
        return question + (intent.includesDirectory ? "\n" + qsTrId("entry.edit.deleteDescendants") : "")
            + "\n" + undoNotice;
    }
    itemPath: external || protection ? originalName : ""
    extraContent: protection ? protectionContent : external ? externalContent : batch ? batchContent : renaming ? nameContent
        : (intent.paths && intent.paths.length ? deletionContent : null)

    function configure(value: var) {
        if (!value.token && !value.reason && !value.protection)
            return;
        correction = null;
        intent = value;
        undoNotice = token && !renaming && !batch && !protection ? controller.undoNotice() : "";
        present();
        if (protection && passwordEditor) passwordEditor.focusInput();
        else if (batch && batchEditor) batchEditor.focusInput();
        else if (renaming && nameEditor)
            nameEditor.editName(originalName, Boolean(intent.directory));
        else
            cancelButton.forceActiveFocus();
    }
    function submit() {
        if (protection) {
            if (passwordEditor && passwordEditor.valid && passwordEditor.apply()) close();
            return;
        }
        if (external) {
            if (controller.resolveExternal(token, 1, root)) close();
            return;
        }
        if (!token || (batch && (!batchEditor || !batchEditor.preview.valid)) || (renaming && !validName))
            return;
        const draft = {context: controller.editContext, creating: creating, directory: !!intent.directory,
                       rename: !!intent.rename, name: proposedName, batch: batch ? batchEditor.draft() : null};
        if (controller.startEntryEdit(token, proposedName)) {
            correction = draft;
            close();
        }
    }
    onVisibleChanged: if (!visible) {
        if (token && !external) controller.discardEntryEdit(token);
        intent = ({});
    }

    component ConfirmationField: OperationField {
        implicitHeight: Theme.operationFormHeight(fieldLineHeight)
    }
    Component { id: externalContent; EntryChangeList { items: [DiskPaths.toNativeSeparators(root.intent.path || "")] } }
    Component { id: protectionContent; PasswordEditor {} }
    component SecretField: ConfirmationField {
        Layout.fillWidth: true
        echoMode: TextInput.Password
        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
        maximumLength: 129
        property string xdzipAccessiblePasswordLabel: placeholderText
        Accessible.name: xdzipAccessiblePasswordLabel
    }
    component PasswordEditor: ColumnLayout {
        id: form
        spacing: Theme.confirmationSectionGap
        readonly property bool removing: remove.checked
        readonly property bool expose: remove.checked || (root.intent.seven && !headers.checked)
        readonly property bool valid: root.canWrite && (!expose || consent.checked) &&
            (remove.checked || (root.controller.validCreationSecret(secret.text) && secret.text === repeatSecret.text))
        function focusInput() { secret.forceActiveFocus(); }
        function apply(): bool {
            return root.controller.changePassword(root.intent.session, remove.checked ? "" : secret.text,
                !remove.checked && root.intent.seven && headers.checked, remove.checked, consent.checked);
        }
        OperationCheck {
            id: remove
            objectName: "protectionRemove"
            Layout.fillWidth: true
            visible: root.intent.protection === 2
            text: qsTrId("protection.remove")
            onToggled: { consent.checked = false; secret.clear(); repeatSecret.clear(); }
        }
        SecretField {
            visible: !remove.checked
            id: secret
            objectName: "protectionSecret"
            placeholderText: qsTrId("protection.new")
            onAccepted: repeatSecret.forceActiveFocus()
        }
        SecretField {
            visible: !remove.checked
            id: repeatSecret
            objectName: "protectionRepeat"
            placeholderText: qsTrId("protection.repeat")
            onAccepted: root.submit()
        }
        Text {
            visible: !remove.checked && text.length > 0
            Layout.fillWidth: true
            text: secret.text && !root.controller.validCreationSecret(secret.text) ? qsTrId("ui.a35179e5025f")
                : repeatSecret.text && secret.text !== repeatSecret.text ? qsTrId("protection.mismatch") : ""
            color: Theme.menuDanger
            font: root.messageItem.font
            wrapMode: Text.Wrap
        }
        OperationCheck {
            id: headers
            objectName: "protectionHeaders"
            Layout.fillWidth: true
            visible: Boolean(root.intent.seven) && !remove.checked
            checked: true
            text: qsTrId("create.encryptHeader")
            onToggled: consent.checked = false
        }
        Text {
            visible: !form.expose
            Layout.fillWidth: true
            text: root.intent.seven ? qsTrId("protection.full") : qsTrId("protection.content")
            color: Theme.textSecondary
            font: root.messageItem.font
            wrapMode: Text.Wrap
        }
        OperationCheck {
            id: consent
            objectName: "protectionConsent"
            Layout.fillWidth: true
            visible: form.expose
            text: remove.checked ? qsTrId("protection.plain") : qsTrId("protection.names")
        }
    }
    Component { id: batchContent; BatchEditor {} }
    Component {
        id: deletionContent
        EntryChangeList {
            items: root.intent.paths || []
            entryDirectories: root.intent.directories || []
        }
    }
    component BatchEditor: ColumnLayout {
        id: batchForm
        spacing: Theme.confirmationSectionGap
        property var preview: ({})
        function draft(): var { return {mode: mode.currentIndex, find: pattern.text, replace: replacement.text}; }
        function restore(value: var) {
            mode.currentIndex = value.mode;
            pattern.text = value.find;
            replacement.text = value.replace;
            schedule();
        }
        function focusInput() { pattern.forceActiveFocus(); schedule(); }
        function schedule() { preview = ({}); debounce.restart(); }
        Timer {
            id: debounce
            interval: 160
            onTriggered: batchForm.preview = root.controller.previewNames(root.token, mode.currentIndex, pattern.text, replacement.text)
        }
        OperationSelect {
            id: mode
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
        objectName: "saveBeforeDelete"
        visible: root.token.length > 0 && !root.external && !root.renaming && !root.batch && !root.protection
        text: qsTrId("editing.copyFirst")
        onClicked: {
            if (!root.controller.entryEditCurrent(root.token)) return;
            root.close();
            root.saveSelectionRequested();
        }
    }
    OperationFooterButton {
        visible: root.external
            primary: !!root.intent.sourceChanged
        text: qsTrId("entryView.export")
        enabled: !root.controller.busy
        onClicked: if (root.controller.resolveExternal(root.token, 2, root)) root.close()
    }
    OperationFooterButton {
        objectName: "archiveEntryEditConfirm"
        visible: !root.explanation && !root.intent.sourceChanged
        text: root.protection && root.passwordEditor && root.passwordEditor.removing ? qsTrId("protection.remove") : root.external ? qsTrId("create.updatePreset") : root.creating ? qsTrId("plan.create") : root.title
        primary: true
        enabled: root.protection ? Boolean(root.passwordEditor && root.passwordEditor.valid) : root.external ? root.canWrite : root.token.length > 0 && (!root.renaming || root.validName)
            && (!root.batch || Boolean(root.batchEditor && root.batchEditor.preview.valid))
        Keys.onEscapePressed: root.close()
        onClicked: root.submit()
    }
}
