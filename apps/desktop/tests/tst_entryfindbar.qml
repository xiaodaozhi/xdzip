import QtQuick
import QtTest
import "../ui" as Ui

Item {
    id: scene
    width: 640
    height: 120

    Ui.EntryFindBar {
        id: bar
        x: 12
        y: 12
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

    SignalSpy {
        id: dismissal
        target: bar
        signalName: "dismiss"
    }

    TestCase {
        name: "EntryFindBar"
        when: windowShown

        function cleanup() {
            bar.width = bar.implicitWidth;
            bar.query = "";
            bar.caseSensitive = false;
            bar.wholeWord = false;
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

        function test_floating_close() {
            const query = findChild(bar, "entryFindQuery");
            const next = findChild(bar, "entryFindNext");
            const close = findChild(bar, "entryFindClose");
            verify(close.Accessible.name.length > 0);
            compare(close.width, close.height);
            compare(close.background.radius, close.width / 2);
            verify(close.x < bar.width && close.x + close.width > bar.width && close.y < 0);
            const trailingInset = bar.width - next.mapToItem(bar, next.width, 0).x;
            verify(Math.abs(trailingInset - Ui.Theme.entryViewerFindPanelInset) < 1);
            mouseClick(query);
            mouseMove(scene, scene.width - 5, scene.height - 5);
            tryCompare(close, "opacity", 0);
            mouseMove(query, query.width / 2, query.height / 2);
            tryCompare(close, "opacity", 1);
            mouseMove(close, close.width - 2, close.height / 2);
            tryCompare(close, "opacity", 1);
            dismissal.clear();
            navigation.clear();
            mouseClick(next);
            compare(navigation.count, 1);
            compare(dismissal.count, 0);
            // The corner of Next under the circle belongs to Close.
            mouseClick(next, next.width - 3, 3);
            compare(navigation.count, 1);
            compare(dismissal.count, 1);
            mouseMove(scene, scene.width - 5, scene.height - 5);
            tryCompare(close, "opacity", 0);
            next.forceActiveFocus();
            keyClick(Qt.Key_Tab);
            tryCompare(close, "activeFocus", true);
            compare(close.opacity, 1);
            keyClick(Qt.Key_Space);
            compare(dismissal.count, 2);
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
            const caseSensitive = findChild(query, "editorCaseSensitive");
            const wholeWord = findChild(query, "editorWholeWord");
            const regex = findChild(query, "editorRegex");
            const counter = findChild(query, "entryFindCounter");
            const previous = findChild(bar, "entryFindPrevious");
            const next = findChild(bar, "entryFindNext");
            const replacement = findChild(bar, "entryFindReplacement");
            const preserveCase = findChild(replacement, "editorPreserveCase");
            const replace = findChild(bar, "entryFindReplace");
            const replaceAll = findChild(bar, "entryFindReplaceAll");
            for (const button of [caseSensitive, wholeWord, regex]) {
                verify(button.Accessible.name.length > 0);
                tryCompare(findChild(button, button.objectName + "Glyph"), "status", Image.Ready);
                compare(button.width, regex.width);
                compare(button.background.border.width, 0);
                compare(button.background.color, Qt.rgba(0, 0, 0, 0));
            }
            tryCompare(findChild(preserveCase, "editorPreserveCaseGlyph"), "status", Image.Ready);
            tryVerify(() => {
                const start = caseSensitive.mapToItem(query, 0, 0).x;
                const middle = wholeWord.mapToItem(query, 0, 0).x;
                const end = regex.mapToItem(query, 0, 0).x;
                return query.width - query.rightPadding > query.leftPadding &&
                    start >= query.width - query.rightPadding &&
                    start + caseSensitive.width < middle && middle + wholeWord.width < end &&
                    end + regex.width < counter.mapToItem(query, 0, 0).x;
            });
            tryVerify(() => replace.y > previous.y && replaceAll.y > next.y &&
                replace.x === previous.x && replaceAll.x === next.x);
            compare(replace.width, previous.width);
            compare(replaceAll.width, next.width);
            verify(Math.abs(bar.width - replaceAll.mapToItem(bar, replaceAll.width, 0).x
                - Ui.Theme.entryViewerFindPanelInset) < 1);
            for (const button of [replace, replaceAll]) {
                compare(button.text, "");
                verify(button.Accessible.name.length > 0);
                tryCompare(findChild(button, "actionIcon"), "status", Image.Ready);
            }

            query.forceActiveFocus();
            const filters = [[caseSensitive, "caseSensitive"], [wholeWord, "wholeWord"], [regex, "regex"]];
            for (const [button, property] of filters) {
                mouseClick(button);
                verify(query.activeFocus && bar[property]);
                compare(button.background.color, Ui.Theme.selection);
            }
            for (const [button, property] of filters) {
                keyClick(Qt.Key_Tab);
                tryCompare(button, "activeFocus", true);
                keyClick(Qt.Key_Space);
                compare(bar[property], false);
            }

            tryVerify(() => {
                const right = preserveCase.mapToItem(replacement, preserveCase.width, 0).x;
                return Math.abs(right - (replacement.width - Ui.Theme.entryViewerFindToggleInset)) < 0.5 &&
                    right - preserveCase.width >= replacement.width - replacement.rightPadding +
                        Ui.Theme.entryViewerFindFieldInset;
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
            verify(caseSensitive.visible && wholeWord.visible && regex.visible);
            tryVerify(() => Math.abs(regex.mapToItem(query, regex.width, 0).x -
                (query.width - Ui.Theme.entryViewerFindFieldInset)) < 0.5);
        }
    }
}
