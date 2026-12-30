pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

OperationWindow {
    id: root
    objectName: "passwordWindow"
    required property var controller
    property var prompt: controller.passwordPrompt || ({})
    property real availableClientHeight: Screen.desktopAvailableHeight - Theme.passwordScreenMargin
    property bool uiReady: false
    property bool automaticPresentation: true
    property bool presentationBlocked: false
    property bool pending: false
    property bool rejected: false
    property bool showPassword: false
    property string shownTaskId: ""
    property string shownPromptId: ""
    property bool dismissing: false
    readonly property bool tooLong: utf8Size(password.text) > 1024
    readonly property alias headingItem: heading
    readonly property alias bodyItem: scroll
    readonly property alias footerItem: footer
    readonly property alias fieldItem: password
    title: root.prompt.editing ? qsTrId("password.editTitle") : root.prompt.kind === "preview" ? qsTrId("preview.passwordTitle") : root.prompt.kind === "open" ? qsTrId("password.openTitle") : root.prompt.kind === "check" ? qsTrId("integrity.passwordTitle") : qsTrId("password.title")
    modality: Qt.ApplicationModal
    clientWidth: Theme.passwordLogicalWidth
    requestedHeight: Math.min(Math.ceil(content.implicitHeight + footer.implicitHeight),
                              Theme.passwordMaximumHeight, availableClientHeight)
    onActiveFocusItemChanged: if (visible) Qt.callLater(() => root.revealFocus(scroll))
    onPromptChanged: if (uiReady) syncPrompt()
    onPresentationBlockedChanged: if (uiReady && !presentationBlocked)
        Qt.callLater(root.presentAutomaticPrompt, shownTaskId, shownPromptId)
    Component.onCompleted: { uiReady = true; syncPrompt(); }
    onClosing: {
        const task = shownTaskId;
        const token = shownPromptId;
        clearSecret();
        if (!dismissing && task && token && String(prompt.taskId || "") === task
                && String(prompt.promptId || "") === token) {
            root.cancelTask(task);
        }
    }
    function cancelTask(task: string) {
        root.controller.cancelTask(task);
    }
    function utf8Size(value: string): int {
        let size = 0;
        for (let i = 0; i < value.length; ++i) {
            const unit = value.charCodeAt(i);
            if (unit < 0x80) ++size;
            else if (unit < 0x800) size += 2;
            else if (unit >= 0xd800 && unit <= 0xdbff && i + 1 < value.length
                     && value.charCodeAt(i + 1) >= 0xdc00 && value.charCodeAt(i + 1) <= 0xdfff) {
                size += 4;
                ++i;
            } else size += 3;
        }
        return size;
    }
    function clearSecret() {
        remember.checked = false;
        password.text = "";
        showPassword = false;
    }
    function revealPrompt() {
        syncPrompt();
        if (!presentationBlocked && shownTaskId && shownPromptId) present();
    }
    function presentAutomaticPrompt(task: string, token: string) {
        if (!automaticPresentation || presentationBlocked || !task || !token
                || shownTaskId !== task || shownPromptId !== token
                || String(prompt.taskId || "") !== task || String(prompt.promptId || "") !== token) return;
        root.present();
        password.forceActiveFocus();
    }
    function syncPrompt() {
        const task = String(prompt.taskId || "");
        const token = String(prompt.promptId || "");
        if (!task || !token) {
            clearSecret();
            pending = false;
            rejected = false;
            shownTaskId = "";
            shownPromptId = "";
            dismissing = true;
            close();
            dismissing = false;
            return;
        }
        if (task === shownTaskId && token === shownPromptId) return;
        clearSecret();
        pending = false;
        rejected = false;
        shownTaskId = task;
        shownPromptId = token;
        Qt.callLater(root.presentAutomaticPrompt, task, token);
    }
    function submit(saved = false) {
        if (pending || tooLong || !shownTaskId || !shownPromptId
                || shownTaskId !== String(prompt.taskId || "")
                || shownPromptId !== String(prompt.promptId || "")) return;
        // A synchronous acknowledgement never transfers this secret through a task snapshot.
        pending = true;
        rejected = false;
        const task = shownTaskId;
        const token = shownPromptId;
        if (saved || remember.checked ? controller.answerPassword(task, token, password.text, remember.checked && !saved, saved)
                                      : controller.submitPassword(task, token, password.text)) {
            clearSecret();
        } else if (shownTaskId === task && shownPromptId === token) {
            pending = false;
            rejected = true;
        }
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ScrollView {
            id: scroll
            objectName: "passwordScroll"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            contentWidth: availableWidth
            clip: true
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                id: content
                width: scroll.availableWidth
                spacing: 0
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: Theme.passwordContentInset
                    spacing: Theme.passwordSectionGap
                    Text {
                        id: heading
                        objectName: "passwordHeading"
                        Layout.fillWidth: true
                        text: root.prompt.editing ? qsTrId("password.editHeading") : root.prompt.kind === "preview" ? qsTrId("preview.passwordHeading") : root.prompt.kind === "open" ? qsTrId("password.openHeading") : root.prompt.kind === "check" ? qsTrId("integrity.passwordHeading") : qsTrId("password.heading")
                        textFormat: Text.PlainText
                        font.pixelSize: Math.round(Theme.passwordTitleSize)
                        font.bold: true
                        lineHeight: Math.round(font.pixelSize * Theme.passwordTitleLineFactor)
                        lineHeightMode: Text.FixedHeight
                        Layout.minimumHeight: Math.ceil(contentHeight)
                        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                        color: Theme.text
                        wrapMode: Text.Wrap
                    }
                    Text {
                        objectName: "passwordDescription"
                        Layout.fillWidth: true
                        text: root.prompt.protection ? qsTrId("protection.old") : root.prompt.editing ? qsTrId("password.editDescription") : root.prompt.kind === "preview" ? qsTrId("preview.passwordDescription") : root.prompt.kind === "open" ? qsTrId("password.openDescription") : qsTrId("password.description")
                        textFormat: Text.PlainText
                        font.pixelSize: Math.round(Theme.passwordBodySize)
                        lineHeight: Math.round(font.pixelSize * Theme.passwordBodyLineFactor)
                        lineHeightMode: Text.FixedHeight
                        Layout.minimumHeight: Math.ceil(contentHeight)
                        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                        color: Theme.textSecondary
                        wrapMode: Text.Wrap
                    }
                    OperationPathText {
                        objectName: "passwordFileName"
                        Layout.fillWidth: true
                        text: root.prompt.name || ""
                        font.family: Theme.userDataFontFamily
                        textFormat: Text.PlainText
                        font.pixelSize: Math.round(Theme.passwordBodySize)
                        lineHeight: Math.round(font.pixelSize * Theme.passwordBodyLineFactor)
                        lineHeightMode: Text.FixedHeight
                        Layout.minimumHeight: Math.ceil(contentHeight)
                        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                        color: Theme.text
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: Theme.passwordFieldGap
                        Text {
                            objectName: "passwordLabel"
                            Layout.fillWidth: true
                            text: qsTrId("password.label")
                            font.pixelSize: Math.round(Theme.passwordBodySize)
                            font.weight: Font.DemiBold
                            lineHeight: Math.round(font.pixelSize * Theme.passwordBodyLineFactor)
                            lineHeightMode: Text.FixedHeight
                            Layout.minimumHeight: Math.ceil(contentHeight)
                            Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                            color: Theme.text
                        }
                        RowLayout {
                            id: passwordRow
                            readonly property real controlHeight: Math.max(password.implicitHeight, visibilityButton.implicitHeight)
                            Layout.fillWidth: true
                            spacing: Theme.passwordFieldGap
                            OperationField {
                                id: password
                                alignCapHeight: true
                                objectName: "extractionPassword"
                                property string xdzipAccessiblePasswordLabel: qsTrId("password.label")
                                Layout.fillWidth: true
                                Layout.preferredHeight: passwordRow.controlHeight
                                echoMode: root.showPassword ? TextInput.Normal : TextInput.Password
                                inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                                maximumLength: 1024
                                enabled: !root.pending
                                placeholderText: qsTrId("password.placeholder")
                                Accessible.name: xdzipAccessiblePasswordLabel
                                onAccepted: root.submit()
                                onTextEdited: root.rejected = false
                            }
                            OperationButton {
                                id: visibilityButton
                                objectName: "passwordVisibility"
                                Layout.preferredHeight: passwordRow.controlHeight
                                text: root.showPassword ? qsTrId("password.hide") : qsTrId("password.show")
                                Accessible.name: text
                                enabled: !root.pending
                                onClicked: root.showPassword = !root.showPassword
                            }
                        }
                    }
                    Text {
                        objectName: "passwordError"
                        Layout.fillWidth: true
                        visible: root.tooLong || root.rejected || !!root.prompt.retry
                        text: root.tooLong ? qsTrId("password.limit") : root.rejected ? qsTrId("password.submitRejected") : qsTrId("password.retry")
                        textFormat: Text.PlainText
                        font.pixelSize: Math.round(Theme.passwordBodySize)
                        lineHeight: Math.round(font.pixelSize * Theme.passwordBodyLineFactor)
                        lineHeightMode: Text.FixedHeight
                        Layout.minimumHeight: Math.ceil(contentHeight)
                        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                        color: Theme.menuDanger
                        wrapMode: Text.Wrap
                        Accessible.role: Accessible.StaticText
                    }
                    OperationButton {
                        objectName: "passwordUseSaved"
                        visible: Boolean(root.prompt.saved) && !root.prompt.retry
                        text: qsTrId("vault.use")
                        enabled: !root.pending
                        onClicked: root.submit(true)
                    }
                    OperationCheck {
                        id: remember
                        objectName: "passwordRemember"
                        Layout.fillWidth: true
                        visible: Boolean(root.prompt.canRemember)
                        text: qsTrId("vault.remember")
                        enabled: !root.pending
                        onVisibleChanged: if (!visible) checked = false
                    }
                    Text {
                        objectName: "passwordPrivacy"
                        Layout.fillWidth: true
                        text: remember.checked ? qsTrId("vault.info") : root.prompt.kind === "preview" ? qsTrId("preview.passwordPrivacy") : root.prompt.kind === "open" ? qsTrId("password.openPrivacy") : qsTrId("password.privacy")
                        textFormat: Text.PlainText
                        font.pixelSize: Math.round(Theme.passwordNoteSize)
                        lineHeight: Math.round(font.pixelSize * Theme.passwordBodyLineFactor)
                        lineHeightMode: Text.FixedHeight
                        Layout.minimumHeight: Math.ceil(contentHeight)
                        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.max(1, lineCount) * lineHeight)
                        color: Theme.textSecondary
                        wrapMode: Text.Wrap
                    }
                }
            }
        }
        OperationFooter {
            id: footer
            objectName: "passwordFooter"
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "passwordCancel"
                text: (root.prompt.kind === "open" || root.prompt.kind === "preview") ? qsTrId("common.cancel") : qsTrId("ui.537d17f1c531")
                onClicked: root.close()
            }
            OperationFooterButton {
                objectName: "passwordSubmit"
                text: root.pending ? qsTrId("password.submitting") : root.prompt.editing ? qsTrId("password.editContinue") : root.prompt.kind === "preview" ? qsTrId("preview.continue") : root.prompt.kind === "open" ? qsTrId("password.openContinue") : root.prompt.kind === "check" ? qsTrId("integrity.continue") : qsTrId("password.continue")
                primary: true
                enabled: !root.pending && !root.tooLong && root.shownPromptId.length > 0
                onClicked: root.submit()
            }
        }
    }
}
