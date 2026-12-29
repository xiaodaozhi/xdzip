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

    TestCase {
        name: "EntryFindBar"
        when: windowShown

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
    }
}
