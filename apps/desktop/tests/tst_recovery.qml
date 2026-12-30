import QtQuick
import QtTest
import "../ui" as Ui

Item {
    id: scene
    width: 832
    height: 544

    QtObject {
        id: reader
        signal recoveryLoaded(var result)
        property int cancellations: 0
        property string fingerprint: ""
        function chooseRecoveryFile(owner) { return "example.zip"; }
        function chooseTarget(path, owner) { return "destination"; }
        function requestRecovery(path, directory, expected) {
            fingerprint = expected;
            return true;
        }
        function cancelRecovery() { ++cancellations; }
        function openRecoveryDirectory() { return false; }
    }
    Ui.RecoveryWindow {
        id: dialog
        owner: scene.Window.window
        controller: reader
    }
    TestCase {
        name: "ArchiveRepair"
        when: windowShown
        function field(name) { return findChild(dialog.contentItem, "recovery" + name); }
        function init() {
            reader.cancellations = 0;
            dialog.present();
            tryVerify(() => field("Choose").visible);
        }
        function cleanup() { dialog.close(); }
        function test_cancel_and_reopen() {
            field("Choose").click();
            verify(dialog.loading);
            compare(field("Heading").text, qsTrId("recovery.busy"));
            verify(!field("Drop").enabled && !field("Export").visible);
            field("Close").click();
            tryCompare(dialog, "visible", false);
            compare(reader.cancellations, 1);
            reader.recoveryLoaded({error: "late"});
            dialog.present();
            compare(dialog.source, "");
            compare(field("Explanation").text, qsTrId("recovery.intro"));
        }
        function test_no_verified_entries() {
            field("Choose").click();
            reader.recoveryLoaded({entries: [{name: "a", status: "failed", reason: "truncated"}], failed: 1, verified: 0});
            compare(field("ResultHint").text, qsTrId("recovery.none"));
            verify(!field("Export").visible);
            field("Reselect").click();
            reader.recoveryLoaded({error: qsTrId("recovery.invalid")});
            compare(field("Explanation").text, qsTrId("recovery.invalid"));
            verify(field("Choose").visible && !field("Rows").visible);
        }
        function test_structure_only_is_never_exportable() {
            field("Choose").click();
            const row = {name: "document.txt", status: "unverified", reason: "structure_only"};
            reader.recoveryLoaded({entries: [row], verified: 0, unverified: 1});
            compare(dialog.resultLabel(row), qsTrId("recovery.structure"));
            verify(!field("Export").visible);
        }
        function test_partial_save() {
            const rows = [{name: "a", status: "verified"}, {name: "b", status: "verified"}];
            field("Choose").click();
            reader.recoveryLoaded({entries: rows, verified: 2, fingerprint: "original"});
            compare(field("Export").text, qsTrId("recovery.export", 2));
            field("Export").click();
            compare(reader.fingerprint, "original");
            compare(field("Heading").text, qsTrId("recovery.saving"));
            const saved = [{name: "a", status: "verified", output: "a"},
                           {name: "b", status: "verified", reason: "write_error"}];
            reader.recoveryLoaded({directory: "Recovered", entries: saved, verified: 2, exported: 1, write_failed: 1});
            compare(field("GoodCount").text, qsTrId("recovery.saved") + "  1");
            compare(field("FailedCount").text, qsTrId("recovery.writeFailed") + "  1");
            compare(dialog.resultLabel(saved[1]), qsTrId("recovery.writeFailed"));
            compare(field("Output").text, "Recovered");
            field("Export").click();
            compare(field("ResultHint").text, qsTrId("recovery.openFailed"));
            verify(field("Rows").visible);
        }
    }
}
