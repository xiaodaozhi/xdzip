import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    Window { id: ownerWindow; visible: true; width: 1024; height: 720 }
    Ui.QuitWindow { id: quit; owner: ownerWindow }
    Ui.OpenDiagnosticWindow {
        id: diagnostic
        owner: ownerWindow
        controller: QtObject {
            property string sourcePath: "backup.gho"
            readonly property string openErrorCode: "unsupported_feature"
            readonly property string message: ""
            readonly property bool busy: false
            property bool cancelled: false
            property string selectedParent: ""
            signal ghostStatus(string stage)
            signal volumeReport(var report)
            function diagnoseVolumes() {}
            function chooseImageFile(kind, owner) { return "base.vhdx"; }
            function retryWithParent(parent) { selectedParent = parent; }
            function importGhost(options) { return options.capacity === "128" && options.password.length === 6; }
            function cancelGhostImport() { cancelled = true; }
        }
    }
    Ui.MaintenanceWindow {
        id: maintenance
        owner: ownerWindow
        sizeLabel: size => size + " B"
        controller: QtObject {
            readonly property bool canEditEntries: true
            readonly property string sessionId: "1"
            signal maintenanceLoaded(int value, var report)
            function undoNotice() { return "128 MiB"; }
            function requestMaintenance(mode, path, proof, ids) {
                return true;
            }
        }
    }
    Ui.RestartWindow { id: restart; owner: ownerWindow }
    Ui.SaveEntryTextWindow {
        id: save
        owner: ownerWindow
        archiveLocation: "project.zip / notes.txt"
        saveAvailable: true
    }
    Ui.ArchiveEntryEditWindow {
        id: entry
        owner: ownerWindow
        controller: QtObject {
            readonly property bool canEditEntries: true
            readonly property string sessionId: "1"
            function discardEntryEdit(token) {}
            function undoNotice() { return "128 MiB"; }
            function entryEditCurrent(token) { return token === "test"; }
            property string editContext: "current"
            function prepareEntryEdit(row, session, id, rename) {
                return {token: "fresh", name: "notes.txt", rename: rename};
            }
            function startEntryEdit(token, name) { return true; }
            function validEntryName(name) { return name.length > 0; }
            function previewNames(token, mode, pattern, value) {
                return {valid: true, rows: [{before: "note.txt", after: "note.md"}]};
            }
        }
    }
    SignalSpy { id: copySpy; target: entry; signalName: "saveSelectionRequested" }
    SignalSpy { id: waitSpy; target: quit; signalName: "waitRequested" }
    SignalSpy { id: cancelSpy; target: quit; signalName: "cancelAndQuitRequested" }
    SignalSpy { id: restartSpy; target: restart; signalName: "restartRequested" }
    TestCase {
        name: "ConfirmationWindows"
        when: windowShown
        function cleanup() {
            diagnostic.close(); entry.close(); quit.close(); restart.close(); save.close(); quit.stopping = false;
            quit.availableClientHeight = Screen.desktopAvailableHeight - 80;
            restart.availableClientHeight = Screen.desktopAvailableHeight - 80;
            Ui.Theme.fontScale = 1; Ui.Theme.dark = false;
            waitSpy.clear(); cancelSpy.clear(); restartSpy.clear();
        }
        function test_images_data() {
            const rows = [];
            for (const scale of [1, 1.25, 1.5])
                for (const dark of [false, true])
                    rows.push({tag: scale + "-" + dark, scale, dark});
            return rows;
        }
        function test_images(data) {
            Ui.Theme.fontScale = data.scale;
            Ui.Theme.dark = data.dark;
            const host = diagnostic.controller;
            host.sourcePath = "backup.gho";
            host.cancelled = false;
            diagnostic.offer();
            tryVerify(() => diagnostic.visible);
            wait(150);
            if (diagnostic.ghostImage) {
                diagnostic.paths = { ghost: "Ghost.exe", boot: "FreeDOS.img", output: "backup.vhd" };
                const capacity = findChild(diagnostic, "imageCapacity");
                const secret = findChild(diagnostic, "imagePassword");
                const action = findChild(diagnostic, "imageImport");
                verify(capacity && secret && action);
                capacity.text = "128";
                verify(action.enabled);
                compare(secret.echoMode, TextInput.Password);
                verify(TestFixture.screenshotReady(diagnostic.contentItem));
                grabImage(diagnostic.contentItem).save("import-" + data.tag + ".png");
                secret.text = "Sample";
                action.clicked();
                verify(diagnostic.importing);
                compare(secret.text, "");
                host.ghostStatus("restore");
                compare(diagnostic.stage, "restore");
                action.clicked();
                verify(host.cancelled);
                host.ghostStatus("failed");
                compare(diagnostic.stage, "cancelled");
                verify(!diagnostic.importing);
            }
            diagnostic.close();
            host.sourcePath = "child.vhdx";
            diagnostic.offer();
            tryVerify(() => diagnostic.visible);
            wait(150);
            const parent = findChild(diagnostic, "selectParentDisk");
            verify(parent && parent.visible);
            verify(TestFixture.screenshotReady(diagnostic.contentItem));
            grabImage(diagnostic.contentItem).save("parent-" + data.tag + ".png");
            parent.clicked();
            compare(host.selectedParent, "base.vhdx");
        }
        function test_entry_roles_data() {
            const rows = [];
            for (const scale of [1, 1.25, 1.5])
                for (const kind of ["folder", "file", "rename", "batch", "delete", "delete-single", "external"])
                    rows.push({tag: kind + "-" + scale, kind, scale});
            return rows;
        }
        function test_entry_roles(data) {
            Ui.Theme.fontScale = data.scale;
            const kind = data.kind;
            const deleting = kind === "delete" || kind === "delete-single";
            const paths = kind === "delete-single" ? ["agents"] : deleting ? ["agents", "SKILL.md"]
                : ["note.txt", "docs/note.txt"];
            entry.configure({token: "test", session: "1", name: "note.txt",
                creating: kind === "file" || kind === "folder", directory: kind === "folder",
                rename: kind === "rename" || kind === "batch", batch: kind === "batch",
                external: kind === "external", path: "draft/note.txt",
                count: paths.length, paths, includesDirectory: deleting, directories: [true, false]});
            tryVerify(() => entry.visible);
            const px = Math.round(13 * data.scale);
            compare(entry.headingItem.font.pixelSize, Math.round(20 * data.scale));
            compare(entry.messageItem.font.pixelSize, px);
            if (entry.renaming || entry.batch) {
                const fields = entry.batch ? ["batchRenameMode", "batchRenamePattern", "batchRenameReplacement"]
                                           : ["archiveEntryNameField"];
                for (const name of fields) {
                    const field = findChild(entry.contentItem, name);
                    verify(field && field.visible, name);
                    compare(field.font.pixelSize, px, name);
                    tryCompare(field, "height", Math.max(28, field.fieldLineHeight + 8));
                }
            }
            if (entry.batch || deleting || kind === "external") {
                tryVerify(() => findChild(entry.contentItem, "entryChangePath") !== null);
                const path = findChild(entry.contentItem, "entryChangePath");
                if (kind === "external")
                    compare(path.text, Qt.platform.os === "windows" ? "draft\\note.txt" : "draft/note.txt");
                compare(path.font.pixelSize, px);
                compare(path.maximumLineCount, 1);
                compare(path.elide, Qt.ElideMiddle);
                fuzzyCompare(path.parent.height, Math.max(38, 13 * data.scale * 1.4 + 12), 1);
            }
            if (deleting) {
                verify(entry.message.indexOf("128 MiB") >= 0);
                verify(findChild(entry.contentItem, "saveBeforeDelete").visible);
                const panel = entry.extraItem;
                const list = findChild(panel, "entryChangeListView");
                compare(panel.color, Ui.Theme.surface);
                compare(list.count, paths.length);
                compare(panel.implicitHeight, panel.rowHeight * paths.length + 4);
                tryVerify(() => Math.abs(panel.height - panel.implicitHeight) <= 1);
                for (let index = 0; index < paths.length; ++index) {
                    tryVerify(() => list.itemAtIndex(index));
                    const row = list.itemAtIndex(index);
                    const icon = findChild(row, "entryChangeFileIcon");
                    const path = findChild(row, "entryChangePath");
                    tryCompare(icon, "status", Image.Ready);
                    verify(icon.source.toString().endsWith(index === 0 ? "/folder.png" : "/file-markdown.png"));
                    compare(path.Accessible.name, paths[index]);
                    compare(findChild(row, "entryChangeDivider").visible, index < paths.length - 1);
                }
                tryCompare(findChild(entry.contentItem, "archiveEntryEditCancel"), "activeFocus", true);
            }
            checkFooter(entry, data.scale);
        }
        function test_delete_scrolls_long_paths() {
            const previousLanguage = AppSettings.language;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage("en-US"));
                Ui.Theme.fontScale = 1.5;
                Ui.Theme.dark = true;
                const longPath = "项目/" + "folder/".repeat(30) + "<notes>.txt";
                const paths = [longPath, "docs", "report.pdf", "photo.png", "notes.txt"];
                entry.configure({token: "test", count: paths.length, paths,
                    includesDirectory: true, directories: [false, true, false, false, false]});
                const list = findChild(entry.extraItem, "entryChangeListView");
                tryVerify(() => list.itemAtIndex(0));
                const path = findChild(list.itemAtIndex(0), "entryChangePath");
                tryVerify(() => path.truncated);
                compare(path.lineCount, 1);
                compare(path.Accessible.name, longPath);
                fuzzyCompare(list.height, entry.extraItem.rowHeight * 4, 1);
                list.positionViewAtEnd();
                tryVerify(() => list.atYEnd && list.itemAtIndex(paths.length - 1));
                verify(!findChild(list.itemAtIndex(paths.length - 1), "entryChangeDivider").visible);
                checkFooter(entry, 1.5);
                keyClick(Qt.Key_Escape);
                tryCompare(entry, "visible", false);
            } finally {
                verify(setLanguage(previousLanguage));
            }
        }
        function checkFooter(window, scale) {
            const footer = window.footerItem;
            const row = findChild(footer, "operationFooterActions");
            const buttons = Array.from(row.children).filter(item => item.visible && item.contentItem);
            verify(buttons.length > 0);
            // A change of action set or font scale schedules a second RowLayout polish.
            tryVerify(() => buttons.every((button, i) => button.height === row.height &&
                (!i || Math.abs(button.x - buttons[i-1].x - buttons[i-1].width - 10) <= 1)) &&
                Math.abs(footer.height - row.height - 20) <= 1);
            verify(footer.height >= 52);
            fuzzyCompare(row.y, 10, 1);
            fuzzyCompare(footer.height - row.y - row.height, 10, 1);
            fuzzyCompare(footer.width - row.x - row.width, 18, 1);
            verify(row.x >= 17);
            let previous = null;
            for (const button of buttons) {
                compare(button.contentItem.font.pixelSize, Math.round(13 * scale));
                compare(button.background.radius, 5);
                compare(button.leftPadding, 12);
                compare(button.rightPadding, 12);
                compare(button.topPadding, 4);
                compare(button.bottomPadding, 4);
                verify(button.width >= (button.primary ? 94 : 77));
                compare(button.height, row.height);
                verify(button.height >= 32);
                if (previous)
                    fuzzyCompare(button.x - previous.x - previous.width, 10, 1);
                previous = button;
            }
        }
        function test_geometry_data() {
            const rows = [];
            for (const dark of [false, true])
                for (const scale of [1, 1.25, 1.5])
                    for (const english of [false, true])
                        for (const kind of ["quit", "stopping", "restart"])
                            rows.push({tag: kind + "-" + dark + "-" + scale + "-" + english, kind, dark, scale, english});
            return rows;
        }
        function test_geometry(data) {
            Ui.Theme.dark = data.dark; Ui.Theme.fontScale = data.scale;
            const window = data.kind === "restart" ? restart : quit;
            quit.stopping = data.kind === "stopping";
            if (data.kind === "restart") {
                window.heading = data.english ? "Restart the application to apply settings?" : "是否要重启应用使设置生效？";
                findChild(restart,"restartLater").text = data.english ? "Later" : "稍后";
                findChild(restart,"restartNow").text = data.english ? "Restart now" : "现在重启";
            } else {
                window.heading = data.kind === "stopping" ? (data.english ? "Stopping tasks" : "正在停止任务") : (data.english ? "Tasks are still running" : "仍有任务正在进行");
                window.message = data.kind === "stopping" ? (data.english ? "Waiting for the current file commit and temporary-data cleanup before quitting." : "等待当前文件提交与暂存清理完成后退出。") : (data.english ? "Wait for tasks to finish, or cancel unfinished work and quit. Committed files will be kept." : "可以等待任务完成，或取消未完成的工作后退出。已提交的文件会保留。");
                findChild(quit,"quitReturn").text = data.english ? "Return to app" : "返回应用";
                findChild(quit,"quitWait").text = data.english ? "Wait until finished" : "等待完成";
                findChild(quit,"quitCancel").text = data.english ? "Cancel and quit" : "取消并退出";
            }
            window.present(); verify(waitForRendering(window.contentItem));
            // Text changes can require another layout polish after the first rendered frame.
            // Check the settled native layout without weakening the normal-height contract.
            if (data.scale === 1) {
                const normalNames = data.kind === "restart" ? ["restartLater","restartNow"] : ["quitReturn","quitWait","quitCancel"];
                for (const name of normalNames)
                    tryCompare(findChild(window,name),"height",32);
            }
            const client = findChild(window, "operationClientArea");
            compare(client.width,491);
            compare(window.headingItem.font.pixelSize,20 * data.scale);
            compare(window.messageItem.font.pixelSize,Math.round(13 * data.scale));
            compare(window.modality,Qt.ApplicationModal);
            verify(client.height <= Math.min(600,Screen.desktopAvailableHeight-80));
            verify(client.height < 350, "Short confirmation must not retain legacy blank height");
            checkFooter(window, data.scale);
            const footer = window.footerItem;
            verify(Math.abs(footer.y + footer.height - client.height) <= 1);
            const names = data.kind === "restart" ? ["restartLater","restartNow"] : ["quitReturn","quitWait","quitCancel"];
            let top = -1;
            for (const name of names) {
                const button = findChild(window,name);
                const pos = button.mapToItem(client,0,0);
                if (top < 0) top = pos.y;
                verify(Math.abs(pos.y-top) <= 1,"Footer actions stay on one row");
                verify(pos.x >= 0 && pos.x+button.width <= client.width+1,"Footer action must remain inside client area");
                verify(button.contentItem.paintedWidth <= button.availableWidth+1,"Button label must fit, using wrapping when needed");
                verify(button.contentItem.paintedHeight <= button.availableHeight+1,"Wrapped footer label must not be clipped");
                compare(button.contentItem.font.pixelSize,Math.round(13 * data.scale));
                compare(button.background.radius,5);
                if (data.scale === 1) compare(button.height,32,"Normal footer actions retain the approved 32-pixel height");
                compare(button.enabled,data.kind !== "stopping");
            }
            console.info("CONFIRMATION_GEOMETRY " + JSON.stringify({kind:data.kind,dark:data.dark,english:data.english,fontScale:data.scale,dpr:Screen.devicePixelRatio,width:client.width,height:client.height,footerHeight:footer.height,titleSize:window.headingItem.font.pixelSize,bodySize:window.messageItem.font.pixelSize}));
            verify(TestFixture.screenshotReady(window.contentItem));
            grabImage(window.contentItem).save("confirmation-"+data.tag+".png");
        }
        function test_confirm_impact() {
            maintenance.openMode(6, "");
            maintenance.controller.maintenanceLoaded(6, {changes: 4, rows: [
                {name: "old", status: "removed"}, {name: "older", status: "removed"},
                {name: "replace", status: "changed"}, {name: "new", status: "added"},
                {name: "same", status: "equal"}]});
            maintenance.submit();
            verify(maintenance.confirming);
            verify(maintenance.message.includes(qsTrId("manage.mirrorScope").arg(2).arg(1).arg(1)));
            verify(maintenance.message.includes("128 MiB"));
            maintenance.close();
            maintenance.openMode(8, "");
            maintenance.controller.maintenanceLoaded(8, {rows: [
                {kind: "preview", state: "available", size: 12, modified: 100},
                {kind: "preview", state: "active", size: 64, modified: 100}]});
            maintenance.submit();
            verify(maintenance.message.includes(qsTrId("manage.clearScope").arg(maintenance.title).arg(1)));
            maintenance.close();
        }
        function test_correct_rename() {
            entry.configure({token: "old", name: "notes.txt", rename: true});
            findChild(entry.contentItem, "archiveEntryNameField").text = "report.txt";
            entry.submit();
            verify(!entry.visible);
            entry.controller.editContext = "changed";
            entry.correct();
            verify(!entry.visible);
            entry.controller.editContext = "current";
            entry.correct();
            compare(entry.token, "fresh");
            compare(entry.proposedName, "report.txt");
            entry.close();
        }
        function test_copy_before_delete() {
            entry.configure({token: "test", session: "1", name: "note.txt",
                             count: 1, paths: ["note.txt"], directories: [false]});
            copySpy.clear();
            tryVerify(() => entry.visible);
            findChild(entry.contentItem, "saveBeforeDelete").click();
            compare(copySpy.count, 1);
            verify(!entry.visible);
        }
        function test_save_path_and_warning() {
            Ui.Theme.fontScale = 1.5;
            save.ask();
            verify(waitForRendering(save.contentItem));
            const label = findChild(save, "confirmationPath");
            const height = save.requestedHeight;
            const message = save.messageItem.text;
            verify(message.length > 0);
            save.archiveLocation = "project.zip / " + "folder/".repeat(50) + "<notes>.txt";
            tryVerify(() => label.truncated);
            verify(waitForRendering(save.contentItem));
            compare(label.lineCount, 1);
            compare(label.Accessible.name, save.archiveLocation);
            compare(save.requestedHeight, height);
            compare(save.messageItem.text, message);
            verify(save.messageItem.visible && !save.messageItem.truncated);
            verify(label.y + label.height <= save.messageItem.y);
        }
        function test_small_screen_scroll_keeps_footer_reachable() {
            Ui.Theme.fontScale = 1.5;
            quit.heading = "Tasks are still running";
            quit.message = "Committed files will be kept. ".repeat(100);
            quit.availableClientHeight = 210;
            quit.present(); verify(waitForRendering(quit.contentItem));
            const client = findChild(quit, "operationClientArea");
            compare(client.height,210);
            verify(quit.bodyItem.contentHeight > quit.bodyItem.height);
            verify(quit.footerItem.y >= 0);
            verify(TestFixture.screenshotReady(quit.contentItem));
            grabImage(quit.contentItem).save("small-screen.png");
            verify(Math.abs(quit.footerItem.y+quit.footerItem.height-client.height)<=1);
            const compact = quit.height;
            quit.message = "Files will be kept.";
            verify(waitForRendering(quit.contentItem));
            verify(quit.height <= compact);
        }
        function test_decision_signals() {
            quit.present(); verify(waitForRendering(quit.contentItem));
            const waitButton=findChild(quit,"quitWait"), cancelButton=findChild(quit,"quitCancel");
            mouseClick(waitButton);compare(waitSpy.count,1);compare(cancelSpy.count,0);
            mouseClick(cancelButton);compare(cancelSpy.count,1);
            quit.stopping=true;verify(!waitButton.enabled);verify(!cancelButton.enabled);verify(!quit.escapeClosesWindow);
            quit.close();restart.present();verify(waitForRendering(restart.contentItem));
            mouseClick(findChild(restart,"restartNow"));compare(restartSpy.count,1);
        }
    }
}
