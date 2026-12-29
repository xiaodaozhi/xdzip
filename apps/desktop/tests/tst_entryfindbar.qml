import QtQuick
import QtTest
import "../ui" as Ui

Item {
    width: 640
    height: 120

    Ui.EntryFindBar {
        id: bar
        width: implicitWidth
        current: 1
        total: 3
    }

    SignalSpy {
        id: navigation
        target: bar
        signalName: "navigate"
    }

    SignalSpy {
        id: replacementActions
        target: bar
        signalName: "replaceRequested"
    }

    TestCase {
        name: "EntryFindBar"
        when: windowShown

        function cleanup() {
            bar.width = bar.implicitWidth;
            bar.query = "";
            bar.regex = false;
            bar.preserveCase = false;
            bar.editable = false;
            bar.editEnabled = false;
            Ui.Theme.fontScale = 1;
            Ui.Theme.dark = false;
        }

        function test_keyboard_navigation_keeps_query_focus_data() {
            return [
                { tag: "return", key: Qt.Key_Return, modifiers: Qt.NoModifier, forward: true },
                { tag: "enter", key: Qt.Key_Enter, modifiers: Qt.NoModifier, forward: true },
                { tag: "keypad-enter", key: Qt.Key_Enter, modifiers: Qt.KeypadModifier, forward: true },
                { tag: "shift-return", key: Qt.Key_Return, modifiers: Qt.ShiftModifier, forward: false },
                { tag: "shift-keypad-enter", key: Qt.Key_Enter,
                  modifiers: Qt.ShiftModifier | Qt.KeypadModifier, forward: false }
            ];
        }

        function test_keyboard_navigation_keeps_query_focus(data) {
            const query = findChild(bar, "entryFindQuery");
            verify(query);
            bar.query = "word";
            navigation.clear();
            query.forceActiveFocus();
            tryCompare(query, "activeFocus", true);
            query.cursorPosition = query.length;

            keyClick(data.key, data.modifiers);
            wait(0); // Process the focus policy's deferred release handler.
            compare(navigation.count, 1);
            compare(navigation.signalArguments[0][0], data.forward);
            verify(query.activeFocus);
            keyClick(Qt.Key_X);
            compare(bar.query, "wordx");

            keyClick(Qt.Key_Escape);
            tryCompare(query, "activeFocus", false);
        }

        function test_inline_actions_data() {
            return [
                { tag: "wide-light", width: 446, fontScale: 1, dark: false },
                { tag: "narrow-dark", width: 396, fontScale: 1.5, dark: true }
            ];
        }

        function test_inline_actions(data) {
            Ui.Theme.fontScale = data.fontScale;
            Ui.Theme.dark = data.dark;
            bar.width = data.width;
            bar.query = "word";
            bar.editable = true;
            bar.editEnabled = true;
            bar.replacing = true;
            replacementActions.clear();

            const query = findChild(bar, "entryFindQuery");
            const regex = findChild(query, "editorRegex");
            const counter = findChild(query, "entryFindCounter");
            const previous = findChild(bar, "entryFindPrevious");
            const next = findChild(bar, "entryFindNext");
            const replacement = findChild(bar, "entryFindReplacement");
            const preserveCase = findChild(replacement, "editorPreserveCase");
            const replace = findChild(bar, "entryFindReplace");
            const replaceAll = findChild(bar, "entryFindReplaceAll");
            tryCompare(findChild(regex, "editorRegexGlyph"), "status", Image.Ready);
            tryCompare(findChild(preserveCase, "editorPreserveCaseGlyph"), "status", Image.Ready);
            tryVerify(() => {
                const regexLeft = regex.mapToItem(query, 0, 0).x;
                return regexLeft >= query.width - query.rightPadding &&
                    regexLeft + regex.width < counter.mapToItem(query, 0, 0).x;
            });
            tryVerify(() => replace.y > previous.y && replaceAll.y > next.y &&
                replace.x === previous.x && replaceAll.x === next.x);
            compare(replace.width, previous.width);
            compare(replaceAll.width, next.width);
            for (const button of [replace, replaceAll]) {
                compare(button.text, "");
                verify(button.Accessible.name.length > 0);
                tryCompare(findChild(button, "actionIcon"), "status", Image.Ready);
            }

            query.forceActiveFocus();
            mouseMove(regex, regex.width / 2, regex.height / 2);
            compare(regex.background.border.width, 0);
            compare(regex.background.color, Qt.rgba(0, 0, 0, 0));
            mouseClick(regex);
            verify(query.activeFocus);
            verify(bar.regex);
            compare(regex.background.color, Ui.Theme.selection);
            keyClick(Qt.Key_Tab);
            tryCompare(regex, "activeFocus", true);
            keyClick(Qt.Key_Space);
            compare(bar.regex, false);

            tryVerify(() => {
                const right = preserveCase.mapToItem(replacement, preserveCase.width, 0).x;
                return Math.abs(right - (replacement.width - Ui.Theme.entryViewerFindFieldInset)) < 0.5 &&
                    right - preserveCase.width > replacement.width - replacement.rightPadding;
            });
            replacement.forceActiveFocus();
            compare(preserveCase.background.border.width, 0);
            compare(preserveCase.background.color, Qt.rgba(0, 0, 0, 0));
            mouseClick(preserveCase);
            verify(replacement.activeFocus && bar.preserveCase);
            compare(preserveCase.background.color, Ui.Theme.selection);
            keyClick(Qt.Key_Tab);
            tryCompare(preserveCase, "activeFocus", true);
            keyClick(Qt.Key_Space);
            compare(bar.preserveCase, false);

            mouseClick(replace);
            mouseClick(replaceAll);
            compare(replacementActions.count, 2);
            compare(replacementActions.signalArguments[0][0], false);
            compare(replacementActions.signalArguments[1][0], true);

            bar.query = "";
            bar.editable = false;
            tryCompare(counter, "visible", false);
            tryCompare(replace, "visible", false);
            tryCompare(replaceAll, "visible", false);
            tryCompare(preserveCase, "visible", false);
            verify(regex.visible);
            tryVerify(() => Math.abs(regex.mapToItem(query, regex.width, 0).x -
                (query.width - Ui.Theme.entryViewerFindFieldInset)) < 0.5);
        }
    }
}
