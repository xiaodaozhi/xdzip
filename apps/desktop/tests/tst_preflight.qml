import QtQuick
import QtTest
import "../ui" as Ui

Item {
    Window { id: ownerWindow; visible: true; width: 1024; height: 720 }
    Ui.PreflightWindow { id: reportWindow; owner: ownerWindow }
    Ui.OperationFooter {
        id: referenceFooter
        width: 491
        height: implicitHeight
        opacity: 0
        Ui.OperationFooterButton { text: qsTrId("ui.26867436321f"); primary: true }
    }
    TestCase {
        name: "PreflightWindow"
        when: windowShown
        function init() {
            Ui.Theme.fontScale = 1;
            reportWindow.report = {entries:"9",bytes:"77619200",findingCount:"0",findings:[]};
            reportWindow.present();
            waitForRendering(reportWindow.contentItem);
        }
        function cleanup() { reportWindow.close(); Ui.Theme.fontScale = 1; }
        function test_compact_and_scroll_body() {
            const client = findChild(reportWindow, "operationClientArea");
            compare(client.width,491);
            compare(reportWindow.transientParent,ownerWindow);
            compare(findChild(reportWindow,"preflightHeading").font.pixelSize,20);
            verify(client.height < 450);
            const compactHeight = client.height;
            reportWindow.report = {entries:"10000",bytes:"unknown",findingCount:"64",findings:Array(64).fill("Record 1: The name needs filesystem review.")};
            // At high DPR the offscreen desktop can already cap the compact report.
            tryCompare(client,"height",Math.min(600, Screen.desktopAvailableHeight - 80));
            verify(client.height>=compactHeight);
            verify(client.height<=600);
            const body = findChild(reportWindow,"preflightBody");
            verify(body.contentItem.contentHeight>body.height);
            const button = findChild(reportWindow,"preflightClose");
            const point = button.mapToItem(client,0,0);
            verify(point.y+button.height<=client.height);
            mouseClick(button);
            compare(reportWindow.visible,false);
        }
        function test_outcome_counts_and_full_paths() {
            reportWindow.report = {target:"C:/docs", entries:"4", conflicts:"2", blocked:"1",
                items:["rename", "skip", "blocked", "create"].map((action, i) => ({
                    path:"folder/" + i + ".txt", leaf:i + ".txt", action:action, operation:action,
                    reason:i === 2 ? "Unsupported" : "", conflict:i < 2, directory:false, depth:1
                }))};
            const list = findChild(reportWindow, "plannedPaths");
            const filter = findChild(reportWindow, "planFilter");
            for (const [index, count] of [4, 2, 1, 1, 1].entries()) {
                filter.activateOption(index);
                tryCompare(list, "count", count);
            }
            tryVerify(() => list.itemAtIndex(0) !== null);
            const row = list.itemAtIndex(0);
            compare(findChild(row, "planOutputName").text, Qt.platform.os === "windows" ? "folder\\0.txt" : "folder/0.txt");
            reportWindow.report = {target:"C:/docs", entries:"100003", batches:"2", items:[]};
            tryCompare(filter, "visible", false);
            compare(list.count, 0);
        }
        function test_projected_names_and_hierarchy_data() {
            return [{tag:"100",scale:1},{tag:"125",scale:1.25},{tag:"150",scale:1.5},
                {tag:"150-wrapped", scale:1.5, reason:"A conflicting file already exists in the selected destination folder."}];
        }
        function test_projected_names_and_hierarchy(data) {
            Ui.Theme.fontScale = data.scale;
            reportWindow.report = {archive:"photos.zip", target:"example", entries:"2", conflicts:"1",
                blocked:"0", bytes:"5120", available:"unknown", findingCount:"0", findings:[],
                items:[{source:"docs",path:"docs",directory:true,leaf:"docs",action:"Create",reason:"",conflict:false,depth:0},
                    {source:"docs/readme.txt",path:"docs/readme (1).txt",directory:false,leaf:"readme (1).txt",
                     action:"Rename",reason:data.reason || "",conflict:true,depth:1,originalName:"readme.txt"}]};
            const list = findChild(reportWindow, "plannedPaths");
            tryCompare(list,"count",2);
            tryVerify(() => list.itemAtIndex(1) !== null);
            const folder = list.itemAtIndex(0);
            const row = list.itemAtIndex(1);
            verify(row.indent > folder.indent);
            const original = findChild(row,"planOriginalName");
            const output = findChild(row,"planOutputName");
            verify(original.visible && output.visible);
            compare(original.text,"readme.txt");
            compare(output.fullPath, Qt.platform.os === "windows" && !data.reason
                    ? "docs\\readme (1).txt" : "docs/readme (1).txt");
            compare(output.text,"readme (1).txt");
            tryVerify(() => original.mapToItem(row,original.width,0).x < output.mapToItem(row,0,0).x);
            // System font metrics can make the second row taller than the estimated row height.
            list.positionViewAtIndex(1, ListView.End);
            tryVerify(() => row.y + row.height <= list.contentY + list.height + 1);
            list.positionViewAtIndex(1, ListView.Beginning);
            tryVerify(() => row.y >= list.contentY - 1);
        }
        function test_footer_height_data() {
            return [{tag:"100",scale:1},{tag:"125",scale:1.25},{tag:"150",scale:1.5}];
        }
        function test_footer_height(data) {
            Ui.Theme.fontScale = data.scale;
            const footer = findChild(reportWindow,"preflightFooter");
            const client = findChild(reportWindow, "operationClientArea");
            const note = findChild(reportWindow,"preflightNote");
            verify(note);
            const actions = findChild(footer, "operationFooterActions");
            compare(actions.children.filter(action => action.visible).length, 1);
            verify(findChild(footer, "preflightClose").visible);
            verify(!findChild(footer, "confirmLargeExtraction").visible);
            // Font changes schedule a layout pass in each window.
            waitForRendering(reportWindow.contentItem);
            tryVerify(() => footer.height === referenceFooter.implicitHeight
                      && footer.height === Math.max(52, actions.implicitHeight + 20));
            compare(actions.y, 10);
            compare(footer.height - actions.y - actions.height, 10);
            const height = footer.height;
            const body = findChild(reportWindow,"preflightBody");
            const flick = body.contentItem;
            flick.contentY = Math.max(0,flick.contentHeight-flick.height);
            tryVerify(function(){return note.mapToItem(client,0,note.height).y <= footer.y+1;});
            reportWindow.report = {entries:"10000",bytes:"unknown",findingCount:"64",findings:Array(64).fill("Record 1: The name needs filesystem review.")};
            waitForRendering(reportWindow.contentItem);
            compare(footer.height,height);
            compare(findChild(reportWindow,"preflightClose").mapToItem(client,0,0).y >= footer.y,true);
        }
        function test_large_text_and_error() {
            Ui.Theme.fontScale = 1.5;
            reportWindow.report = {error:"The archive changed. Read it again.",findings:[]};
            waitForRendering(reportWindow.contentItem);
            compare(findChild(reportWindow,"preflightHeading").font.pixelSize,30);
            const client = findChild(reportWindow, "operationClientArea");
            verify(client.height<=600);
            const button = findChild(reportWindow,"preflightClose");
            verify(button.mapToItem(client,0,button.height).y<=client.height);
        }
    }
}
