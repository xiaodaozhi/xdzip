// apps/desktop/tests/tst_archivetabs.qml

import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    id: surface
    width: 1024; height: 600
    property color savedWindowColor
    WallpaperView { id: testBackdrop; visible: false; anchors.fill: parent }
    Ui.ArchiveTabs {
        id: bar
        width: surface.width
        archiveTitle: ""
        sessionControls: true
        onTabSelected: identity => { tabs = tabs.map(tab => ({id:tab.id,title:tab.title,selected:tab.id === identity})); }
        onTabMoved: (identity, target) => {
            const next = tabs.slice(), from = next.findIndex(tab => tab.id === identity);
            next.splice(target,0,next.splice(from,1)[0]); tabs = next;
        }
    }
    SignalSpy { id: moves; target: bar; signalName: "tabMoved" }
    SignalSpy { id: windowDrags; target: bar; signalName: "dragRequested" }
    SignalSpy { id: scrollClicks; signalName: "clicked" }
    TestCase {
        name: "ArchiveTabs"
        when: windowShown
        function test_numbered_shortcuts_follow_current_order() {
            bar.forceActiveFocus();
            keyClick(Qt.Key_3, Qt.ControlModifier);
            tryVerify(() => bar.tabs[2].selected);
            keyClick(Qt.Key_1, Qt.ControlModifier);
            tryVerify(() => bar.tabs[0].selected);
        }
        function populate(count, selected) {
            bar.tabs = Array.from({length:count}, (_, index) => ({id:"tab"+index,title:"archive-"+index+".zip",selected:index === selected}));
        }
        function init() { surface.savedWindowColor=surface.Window.window.color; Ui.Theme.fontScale=1; Ui.Theme.dark=false; bar.width=1024; bar.windowsControls=false; bar.linuxControls=false; bar.integratedTitlebar=false; bar.idleWelcome=false; bar.frameCornerRadius=0; moves.clear(); windowDrags.clear(); populate(3,0); }
        function cleanup() { surface.Window.window.color=surface.savedWindowColor; bar.wallpaperBackdrop=null; bar.maximized=false; bar.cancelReorder(); Ui.Theme.fontScale=1; }
        function test_brand_wordmark_data() {
            const rows = [];
            for (const integrated of [false, true])
                for (const scale of [1, 1.25, 1.5])
                    rows.push({tag: (integrated ? "integrated-" : "standard-") + scale, integrated, scale});
            return rows;
        }
        function test_brand_wordmark(data) {
            bar.width = 832;
            bar.integratedTitlebar = data.integrated;
            Ui.Theme.fontScale = data.scale;
            const brand = findChild(bar, "titlebarBrandWordmark");
            const strip = findChild(bar, "archiveTabStrip");
            tryCompare(brand, "status", Image.Ready);
            verify(brand.source.toString().endsWith("brand-wordmark-light.svg"));
            compare(brand.height, 24 * data.scale);
            fuzzyCompare(brand.y + brand.height / 2, bar.height / 2, 0.01);
            verify(strip.x >= brand.x + brand.width + Ui.Theme.mainUnits(24) - 0.01);
            Ui.Theme.dark = true;
            tryCompare(brand, "status", Image.Ready);
            verify(brand.source.toString().endsWith("brand-wordmark-dark.svg"));
        }
        function test_linux_rounded_corner_alpha() {
            surface.Window.window.color="#ff00ff";
            bar.width=400;
            bar.windowsControls=true;
            bar.linuxControls=true;
            bar.frameCornerRadius=Ui.Theme.mainLinuxCornerRadius;
            compare(bar.topLeftRadius,Ui.Theme.mainLinuxCornerRadius);
            verify(waitForRendering(bar));
            let image=grabImage(surface);
            compare(image.red(0,0),255);
            compare(image.green(0,0),0);
            compare(image.blue(0,0),255);
            const edge=Math.ceil(bar.frameCornerRadius*Screen.devicePixelRatio);
            for (const right of [false,true]) {
                let partial=false;
                for (let y=0; y<edge; ++y)
                    for (let x=0; x<edge; ++x) {
                        const green=image.green(right ? Math.ceil(bar.width*Screen.devicePixelRatio)-1-x : x,y);
                        if (green>0 && green<Math.round(Ui.Theme.canvas.g*255)-1) partial=true;
                    }
                verify(partial,"rounded titlebar edge must blend with its background");
            }
            bar.wallpaperBackdrop = testBackdrop;
            verify(waitForRendering(bar));
            image = grabImage(surface);
            compare(image.green(0, 0), 0);
            const innerY = Math.floor((bar.height - 3) * Screen.devicePixelRatio);
            verify(image.green(0, innerY) > 0, "the glass must reach the square inner edge");
            bar.wallpaperBackdrop = null;
            bar.frameCornerRadius=0;
            verify(waitForRendering(bar));
            image=grabImage(surface);
            compare(image.green(0,0),Math.round(Ui.Theme.canvas.g*255));
        }
        function test_glass_caption_restore_and_hover() {
            bar.windowsControls = true;
            bar.wallpaperBackdrop = testBackdrop;
            bar.maximized = true;
            const restore = findChild(bar, "windowMaximize");
            verify(restore && restore.visible);
            compare(restore.captionAction, "restore");
            mouseMove(surface, 4, bar.height + 20);
            tryCompare(restore, "exposedGlass", true);
            compare(restore.faceColor.a, 0);
            mouseMove(restore, restore.width / 2, restore.height / 2);
            tryCompare(restore, "hovered", true);
            compare(restore.faceColor, Ui.Theme.controlHover);
            bar.wallpaperBackdrop = null;
            mouseMove(surface, 4, bar.height + 20);
            tryCompare(restore, "hovered", false);
            compare(restore.faceColor, Ui.Theme.canvas);
        }
        function test_restore_caption_strokes_match_data() {
            return [
                {tag: "light", dark: false, glass: false},
                {tag: "dark", dark: true, glass: false},
                {tag: "light-glass", dark: false, glass: true},
                {tag: "dark-glass", dark: true, glass: true}
            ];
        }
        function test_restore_caption_strokes_match(data) {
            bar.width = 400;
            bar.windowsControls = true;
            bar.maximized = true;
            Ui.Theme.dark = data.dark;
            surface.Window.window.color = Ui.Theme.canvas;
            bar.wallpaperBackdrop = data.glass ? testBackdrop : null;
            mouseMove(surface, 4, bar.height + 20);
            const restore = findChild(bar, "windowMaximize");
            verify(restore && waitForRendering(restore));
            const size = 18;
            const origin = restore.contentItem.mapToItem(surface,
                (restore.contentItem.width - size) / 2, (restore.contentItem.height - size) / 2);
            const dpr = Screen.devicePixelRatio;
            const image = grabImage(surface);
            const background = image.red(Math.floor(origin.x * dpr), Math.floor(origin.y * dpr));
            function strokeWeight(x, y, horizontal) {
                const fixed = Math.floor((horizontal ? origin.x + x : origin.y + y) * dpr);
                const center = horizontal ? origin.y + y : origin.x + x;
                let weight = 0;
                for (let sample = Math.floor((center - 1.3) * dpr); sample < Math.ceil((center + 1.3) * dpr); ++sample) {
                    const red = horizontal ? image.red(fixed, sample) : image.red(sample, fixed);
                    weight += Math.abs(red - background);
                }
                return weight;
            }
            for (const horizontal of [true, false]) {
                const front = horizontal ? strokeWeight(9, 6.125, true) : strokeWeight(11.875, 9, false);
                const rear = horizontal ? strokeWeight(9, 3.125, true) : strokeWeight(14.875, 9, false);
                verify(front > 100);
                verify(Math.abs(rear - front) <= front * 0.15,
                    "Restore stroke weights at DPR " + dpr + ": front " + front + ", rear " + rear);
            }
            if (!data.glass) {
                const controls = findChild(bar, "windowCaptionControls");
                let saved = false;
                verify(TestFixture.screenshotReady(controls));
                verify(controls.grabToImage(result => { saved = result.saveToFile("restore-caption-" + data.tag + ".png"); }));
                tryVerify(() => saved);
            }
        }
        function test_close_hover_is_circular_data() {
            const rows=[];
            for (const dark of [false,true])
                for (const scale of [1,1.25,1.5])
                    rows.push({tag:(dark ? "dark-" : "light-")+scale,dark,scale});
            return rows;
        }
        function test_close_hover_is_circular(data) {
            Ui.Theme.dark=data.dark; Ui.Theme.fontScale=data.scale; populate(1,0);
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null && strip.itemAtIndex(0).identity==="tab0");
            const close=findChild(strip.itemAtIndex(0),"archiveTabClose");
            const background=findChild(close,"actionBackground");
            verify(close && background && close.visible);
            compare(close.width,close.height);
            compare(background.radius,close.width/2);
            mouseMove(surface,2,bar.height+40);
            mouseMove(close,close.width/2,close.height/2);
            tryCompare(close,"hovered",true);
            compare(background.color.toString(),Ui.Theme.controlHover.toString());
            mouseMove(surface,2,bar.height+40);
        }
        function test_idle_single_welcome_hides_close() {
            bar.idleWelcome=true;
            bar.tabs=[{id:"welcome",title:"",selected:true}];
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null && strip.itemAtIndex(0).identity==="welcome");
            let close=findChild(strip.itemAtIndex(0),"archiveTabClose");
            verify(close!==null);
            tryCompare(close,"visible",false);
            verify(!close.enabled);
            compare(close.focusPolicy,Qt.NoFocus);
            verify(!close.activeFocus);
            mouseMove(strip.itemAtIndex(0),strip.itemAtIndex(0).width-5,strip.height/2);
            verify(!close.visible);
            bar.idleWelcome=false;
            tryCompare(close,"visible",true);
            bar.idleWelcome=true;
            bar.tabs=[{id:"welcome",title:"",selected:true},{id:"other",title:"other.zip",selected:false}];
            tryCompare(close,"visible",true);
            bar.tabs=[{id:"welcome",title:"",selected:true}];
            tryCompare(close,"visible",false);
            bar.idleWelcome=false;
            bar.tabs=[{id:"welcome",title:"archive.zip",selected:true}];
            tryCompare(close,"visible",true);
        }
        function test_full_filename_tooltip_uses_stationary_delay() {
            bar.tabs = [{id:"tab0", title:"<b>很长的原始归档文件名</b>.zip", selected:true},
                        {id:"tab1", title:"other.zip", selected:false}];
            const strip = findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null);
            const first = strip.itemAtIndex(0);
            const tip = findChild(first,"archiveTabTooltip-0");
            verify(tip!==null);
            mouseMove(first,30,first.height/2);
            wait(700); verify(!tip.visible);
            mouseMove(first,40,first.height/2);
            wait(700); verify(!tip.visible,"Moving within a tab restarts the full delay");
            tryCompare(tip,"visible",true,2500);
            compare(tip.text,"<b>很长的原始归档文件名</b>.zip");
            compare(tip.contentItem.textFormat,Text.PlainText);
            mousePress(first,40,first.height/2,Qt.LeftButton);
            tryCompare(tip,"visible",false);
            mouseRelease(first,40,first.height/2,Qt.LeftButton);
            mouseMove(surface,2,bar.height+40);
            wait(1300); verify(!tip.visible);
        }
        function test_release_position_controls_drop_data() {
            return [{tag:"final-tab",outside:false},{tag:"outside-titlebar",outside:true}];
        }
        function test_release_position_controls_drop(data) {
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null && strip.itemAtIndex(2)!==null);
            waitForRendering(bar,100);
            verify(waitForPolish(surface.Window.window));
            tryCompare(bar,"capsuleWidth",bar.preferredTabWidth);
            tryVerify(()=>Math.abs(strip.contentX-strip.originX)<.01);
            const first=strip.itemAtIndex(0), second=strip.itemAtIndex(1), third=strip.itemAtIndex(2);
            const start=first.mapToItem(surface,first.width/2,first.height/2);
            const intermediate=second.mapToItem(surface,second.width/2,second.height/2);
            const finish=third.mapToItem(surface,third.width/2,third.height/2);
            mousePress(surface,start.x,start.y,Qt.LeftButton);
            mouseMove(surface,intermediate.x,intermediate.y,20);
            tryCompare(bar,"reordering",true);
            tryCompare(bar,"dropIndex",1);
            const beforeRelease = {start, intermediate, finish, offset:bar.dragOffset,
                capsuleWidth:bar.capsuleWidth, stripX:strip.x, contentX:strip.contentX,
                originX:strip.originX, firstX:first.x, thirdX:third.x};
            // A release carries its own final position without requiring another move.
            mouseRelease(surface,finish.x,data.outside ? bar.height+20 : finish.y,Qt.LeftButton);
            tryCompare(bar,"reordering",false);
            compare(moves.count,data.outside ? 0 : 1);
            if (!data.outside) {
                compare(moves.signalArguments[0][0],"tab0");
                compare(moves.signalArguments[0][1],2,JSON.stringify({beforeRelease,
                    releasedPointer:[bar.dragPointerX,bar.dragPointerY],
                    capsuleWidth:bar.capsuleWidth,stripX:strip.x,
                    contentX:strip.contentX,originX:strip.originX}));
            }
            compare(bar.tabs.map(tab=>tab.id).join(","),data.outside ? "tab0,tab1,tab2" : "tab1,tab2,tab0");
            compare(bar.tabs.find(tab=>tab.selected).id,"tab0");
            compare(windowDrags.count,0);
        }
        function test_weight_and_drag() {
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null && strip.itemAtIndex(2)!==null);
            waitForRendering(bar,100);
            compare(findChild(bar,"archiveTabLabel-0").font.weight,Font.DemiBold);
            compare(findChild(bar,"archiveTabLabel-1").font.weight,Font.Normal);
            const first=strip.itemAtIndex(0), third=strip.itemAtIndex(2);
            const start=first.mapToItem(surface,first.width/2,first.height/2);
            const finish=third.mapToItem(surface,third.width/2,third.height/2);
            mousePress(surface,start.x,start.y,Qt.LeftButton);
            mouseMove(surface,start.x+20,start.y,20);
            mouseMove(surface,finish.x,finish.y,20);
            tryVerify(()=>findChild(bar,"archiveTabDragPreview").visible);
            verify(findChild(bar,"archiveTabDropIndicator").visible);
            mouseRelease(surface,finish.x,finish.y,Qt.LeftButton);
            tryCompare(moves,"count",1);
            compare(moves.signalArguments[0][0],"tab0"); compare(moves.signalArguments[0][1],2);
            compare(bar.tabs.map(tab=>tab.id).join(","),"tab1,tab2,tab0");
            compare(bar.tabs.find(tab=>tab.selected).id,"tab0");
            compare(windowDrags.count,0);
            keyClick(Qt.Key_PageUp,Qt.ControlModifier|Qt.ShiftModifier);
            tryCompare(moves,"count",2);
            compare(bar.tabs.map(tab=>tab.id).join(","),"tab1,tab0,tab2");
        }
        function test_escape_cancels_drag() {
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>strip.itemAtIndex(0)!==null && strip.itemAtIndex(2)!==null);
            waitForRendering(bar,100);
            const first=strip.itemAtIndex(0), third=strip.itemAtIndex(2);
            const start=first.mapToItem(surface,first.width/2,first.height/2);
            const finish=third.mapToItem(surface,third.width/2,third.height/2);
            mousePress(surface,start.x,start.y,Qt.LeftButton);
            mouseMove(surface,finish.x,finish.y,30);
            tryVerify(()=>bar.reordering);
            keyClick(Qt.Key_Escape);
            tryCompare(bar,"reordering",false);
            mouseRelease(surface,finish.x,finish.y,Qt.LeftButton);
            compare(moves.count,0);
            compare(bar.tabs[0].id,"tab0");
        }
        function test_drag_scrolls_at_edge() {
            populate(16,0);
            const strip=findChild(bar,"archiveTabStrip");
            tryVerify(()=>bar.overflowing && strip.itemAtIndex(0)!==null);
            const item=strip.itemAtIndex(0), start=item.mapToItem(surface,item.width/2,item.height/2);
            const edge=strip.mapToItem(surface,strip.width-2,strip.height/2);
            mousePress(surface,start.x,start.y,Qt.LeftButton);
            mouseMove(surface,edge.x,edge.y,20);
            tryVerify(()=>bar.reordering && strip.contentX>strip.originX);
            keyClick(Qt.Key_Escape);
            mouseRelease(surface,edge.x,edge.y,Qt.LeftButton);
            compare(moves.count,0);
            compare(bar.tabs[0].id,"tab0");
        }
        function test_overflow_data() {
            return [{tag:"normal",width:1024,scale:1,windows:false,mac:false},
                {tag:"windows-large",width:832,scale:1.5,windows:true,mac:false},
                {tag:"mac-large-dark",width:832,scale:1.5,windows:false,mac:true}];
        }
        function test_overflow(data) {
            Ui.Theme.fontScale=data.scale; Ui.Theme.dark=data.mac;
            bar.width=data.width; bar.windowsControls=data.windows; bar.integratedTitlebar=data.mac;
            populate(32,31);
            const strip=findChild(bar,"archiveTabStrip"), add=findChild(bar,"archiveNewTab");
            const list=findChild(bar,"archiveTabList"), settings=findChild(bar,"archiveSettings");
            tryVerify(()=>bar.overflowing && list.visible && strip.itemAtIndex(31)!==null);
            const active=strip.itemAtIndex(31);
            tryVerify(()=>active.mapToItem(strip,0,0).x>=-.5 && active.mapToItem(strip,active.width,0).x<=strip.width+.5);
            verify(add.x+add.width<=list.mapToItem(bar,0,0).x);
            verify(list.mapToItem(bar,list.width,0).x<=settings.x);
            verify(active.width>=bar.minimumTabWidth);
            waitForRendering(bar,100);
            const previous=findChild(bar,"archiveTabsPrevious");
            scrollClicks.target=previous; scrollClicks.clear();
            mouseClick(previous);
            tryCompare(scrollClicks,"count",1);
            tryVerify(()=>strip.contentX<strip.originX+strip.contentWidth-strip.width-.5);
            mouseClick(list);
            const menu=findChild(bar,"archiveTabListMenu");
            tryVerify(()=>menu.visible);
            const target=findChild(menu,"archiveTabListItem-tab2");
            verify(target!==null);
            keyClick(Qt.Key_Home); keyClick(Qt.Key_Down); keyClick(Qt.Key_Down); keyClick(Qt.Key_Return);
            tryCompare(menu,"visible",false);
            tryVerify(()=>bar.tabs[2].selected && strip.itemAtIndex(2)!==null);
            const selected=strip.itemAtIndex(2);
            tryVerify(()=>selected.mapToItem(strip,0,0).x>=-.5 && selected.mapToItem(strip,selected.width,0).x<=strip.width+.5);
            waitForRendering(bar,100);
            verify(TestFixture.screenshotReady(bar));
            grabImage(bar).save("archive-tabs-"+data.tag+".png");
        }
    }
}
