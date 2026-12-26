// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// A window to try every reaction of the cat in, run by playground.sh. It sees nothing but its own input, so the list at
// the bottom ticks off what the user has done, never what the cat has made of it.
import QtQuick
import QtQuick.Shapes
import QtQuick.Templates as T

Window {
    id: window
    visible: true
    width: 500
    height: 720
    minimumWidth: 420
    minimumHeight: 560
    title: "貓咪遊樂場"
    color: system.window

    // The same tones as on the settings page. The cat is in the well most of the time, where its light rim shows up.
    SystemPalette { id: system }
    readonly property bool dark: system.window.hslLightness < 0.5
    readonly property color card: mix(system.window, "white", dark ? 0.055 : 0.7)
    readonly property color well: mix(system.window, "black", dark ? 0.22 : 0.055)
    readonly property color groove: mix(card, ink, 0.16)
    readonly property color ink: system.windowText
    readonly property color faint: mix(ink, well, 0.32)
    function mix(base, other, amount) { return Qt.tint(base, Qt.alpha(other, amount)); }
    readonly property color amber: "#f2a51f"
    readonly property color amberInk: "#241a0a"

    // Things to do here. Those with a shape are places to go to: they ask for that cursor while the pointer is on them.
    readonly property var entries: [
        {id: "move", name: "移動", reaction: "跟著你跑", how: "動一動滑鼠，貓咪會跟上來。"},
        {id: "left", name: "左鍵", reaction: "揮左掌", how: "在毛線球旁邊按左鍵，把球拍走。"},
        {id: "right", name: "右鍵", reaction: "揮右掌", how: "再按右鍵，貓咪會換另一隻手。"},
        {id: "middle", name: "中鍵", reaction: "雙掌拍下", how: "按下滾輪，貓咪會用兩隻手拍。"},
        {id: "drag", name: "拖曳", reaction: "抓著球走", how: "按住毛線球拖著走，再用力丟出去。"},
        {id: "scroll", name: "捲動", reaction: "打滾", how: "捲動滾輪，貓咪和毛線球一起滾。"},
        {id: "shake", name: "大力甩", reaction: "頭暈跌倒", how: "大力來回甩動滑鼠，要快，也要夠遠。"},
        {id: "stroke", name: "輕輕摸", reaction: "呼嚕呼嚕", how: "慢慢來回移動，幅度和貓咪差不多，像在摸牠。"},
        {id: "volume", name: "音量", reaction: "冒出 MEOW", how: "拉動右邊的音量，調得越高，對話框越大。"},
        {id: "sleep", name: "停 15 秒", reaction: "睡著", how: "放開滑鼠等 15 秒，貓咪會睡著。"},
        {id: "busy", name: "忙碌", reaction: "陪你等", how: "在「忙碌」上停一下，貓咪會坐下來陪你等。", shape: Qt.BusyCursor},
        {id: "hidden", name: "隱藏游標", reaction: "跟著消失", how: "停在「隱藏游標」上，貓咪會跟著不見。", shape: Qt.BlankCursor},
        {id: "text", name: "文字欄位", reaction: "圓點變工字", how: "停在「文字欄位」上看圓點，也可以打字。", shape: Qt.IBeamCursor},
        {id: "link", name: "連結", reaction: "圓點變小手", how: "按下「連結」，毛線球會滾回地毯上。", shape: Qt.PointingHandCursor, press: () => ball.comeHome()},
        {id: "resize", name: "調整大小", reaction: "圓點變箭頭", how: "拖曳「調整大小」，視窗會跟著變大變小。", shape: Qt.SizeFDiagCursor},
        fullscreen ? {id: "fullscreen", name: "離開全螢幕", reaction: "貓咪會回來", how: "再按一下就離開全螢幕，貓咪會回來。", press: toggleFullscreen}
                   : {id: "fullscreen", name: "全螢幕", reaction: "換回箭頭", how: "進入全螢幕時，貓咪會先離開，換回一般游標。", press: toggleFullscreen},
    ]
    property var done: ({})
    property string pointedAt   // id of the entry under the pointer
    readonly property var shown: entries.find(entry => entry.id === pointedAt) ?? entries.find(entry => !done[entry.id])

    function tick(id) {
        if (!done[id])
            done = Object.assign({[id]: true}, done);
    }

    readonly property bool fullscreen: visibility === Window.FullScreen
    property bool wasMaximized: false
    function toggleFullscreen() {
        if (fullscreen) {
            showNormal();
            if (wasMaximized)
                Qt.callLater(showMaximized);   // KWin ignores this while the window is still fullscreen
        } else {
            wasMaximized = visibility === Window.Maximized;
            showFullScreen();
        }
    }
    onFullscreenChanged: if (fullscreen) tick("fullscreen")
    Shortcut {
        sequences: window.fullscreen ? ["F11", "Esc"] : ["F11"]
        onActivated: window.toggleFullscreen()
    }

    // -- What the user does with the mouse, wherever in the window

    // Recognises shaking and stroking like behavior.rs, but with simpler rules: both are a row of strokes that each
    // reverse the one before, far and fast or short and gentle.
    QtObject {
        id: hand
        property point last
        property point start
        property point far
        property real startAt: 0
        property real farAt: 0
        property real movedAt: 0
        property point direction
        property string kind
        property int strokes: 0

        function begin(at, now) {
            start = far = at;
            startAt = farAt = now;
            strokes = 0;
        }
        function move(at) {
            if (at === last)   // Qt repeats hover events while the picture changes
                return;
            const now = Date.now();
            last = at;
            rest.putOff();
            if (now - movedAt > 450)
                begin(at, now);
            movedAt = now;
            const reach = Math.hypot(far.x - start.x, far.y - start.y);
            if (Math.hypot(at.x - start.x, at.y - start.y) >= reach) {
                far = at;
                farAt = now;
                if (reach > 40)
                    window.tick("move");
                return;
            }
            if (Math.hypot(at.x - far.x, at.y - far.y) < 4)
                return;
            const took = farAt - startAt, fast = reach > 0.6 * took;
            const next = fast && reach >= 100 && took <= 350 ? "shake" : reach >= 10 && reach <= (fast ? 75 : 100) && took <= 1400 ? "stroke" : "";
            const along = Qt.point((far.x - start.x) / reach, (far.y - start.y) / reach);
            const reverses = along.x * direction.x + along.y * direction.y < -0.7;
            strokes = next === "" ? 0 : next === kind && reverses ? strokes + 1 : 1;
            kind = next;
            direction = along;
            start = far;
            startAt = farAt;
            far = at;
            farAt = now;
            if (strokes >= (kind === "shake" ? 4 : 6))
                window.tick(kind);
        }
    }
    Timer {
        id: rest
        interval: 16500   // the cat lies down after 15 s, which it counts from the end of its last reaction
        running: hover.hovered && !presses.active && !window.fullscreen && !["busy", "hidden"].includes(window.pointedAt) && !window.done.sleep
        onTriggered: window.tick("sleep")
        function putOff() { if (running) restart(); }
    }
    HoverHandler {
        id: hover
        onPointChanged: if (hovered) hand.move(point.position)
    }
    Item {   // on top, because the items below keep the presses they use to themselves
        anchors.fill: parent
        z: 1
        PointHandler {
            id: presses
            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            onPointChanged: {
                rest.putOff();
                hand.begin(point.position, 0);
                for (const [id, button] of [["left", Qt.LeftButton], ["right", Qt.RightButton], ["middle", Qt.MiddleButton]]) {
                    if (point.pressedButtons & button)
                        window.tick(id);
                }
                if (active && Math.hypot(point.position.x - point.pressPosition.x, point.position.y - point.pressPosition.y) > 24)
                    window.tick("drag");
            }
        }
    }
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: wheel => {
            rest.putOff();
            window.tick("scroll");
            ball.kick(-2 * wheel.angleDelta.x, -2 * wheel.angleDelta.y);
        }
    }

    // -- The room

    Rectangle {
        id: floor
        anchors { left: parent.left; top: parent.top; right: volume.left; bottom: list.top; margins: 16; rightMargin: 8; bottomMargin: 12 }
        radius: 16
        color: window.well
        onWidthChanged: ball.keepInside()
        onHeightChanged: ball.keepInside()

        // A rug, seen at the same angle as the cat.
        Shape {
            id: rug
            anchors.centerIn: parent
            anchors.verticalCenterOffset: 24
            width: Math.min(floor.width * 0.66, 460)
            height: width * 0.42
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                fillColor: window.card
                strokeColor: "transparent"
                PathAngleArc { centerX: rug.width / 2; centerY: rug.height / 2; radiusX: centerX; radiusY: centerY; sweepAngle: 360 }
            }
            ShapePath {
                fillColor: "transparent"
                strokeColor: window.groove
                strokeWidth: 2
                strokeStyle: ShapePath.DashLine
                dashPattern: [4, 4]
                capStyle: ShapePath.RoundCap
                PathAngleArc { centerX: rug.width / 2; centerY: rug.height / 2; radiusX: centerX - 12; radiusY: centerY - 9; sweepAngle: 360 }
            }
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            onPressed: mouse => {
                forceActiveFocus();   // away from the text field
                if (mouse.button === Qt.LeftButton && Math.hypot(mouse.x - ball.cx, mouse.y - ball.cy) < ball.r + 6)
                    ball.grab(mouse.x, mouse.y);
                else
                    ball.swat(mouse.x, mouse.y);
            }
            onPositionChanged: mouse => ball.pull(mouse.x, mouse.y)
            onReleased: mouse => ball.release(mouse.x, mouse.y)
            onCanceled: ball.held = false
        }

        Item {
            id: ball
            readonly property int r: 30
            property real cx
            property real cy
            property real vx: 0   // px per second
            property real vy: 0
            property bool touched: false
            property bool awake: false
            property bool held: false
            property point grabbedAt
            property point goal
            readonly property point home: Qt.point(floor.width / 2, floor.height / 2 + 12)
            readonly property int inset: r + 6     // distance from the walls when it touches them
            readonly property real friction: 560   // px per second^2, as rolling resistance does not depend on the speed
            readonly property real reach: 140      // how far away a swat still moves the ball
            // How far the ball is pressed into the walls, which push back like springs.
            readonly property real dentX: Math.max(0, inset - cx) - Math.max(0, cx - floor.width + inset)
            readonly property real dentY: Math.max(0, inset - cy) - Math.max(0, cy - floor.height + inset)
            // The ball is a few bundles of parallel strands, each wound around its own axis. Rolling turns the axes.
            property var axes: [[0.3, 0.9, 0.3], [0.9, -0.2, 0.4], [-0.5, 0.6, 0.62], [0.55, 0.62, 0.55]].map(axis => {
                const length = Math.hypot(...axis);
                return axis.map(value => value / length);
            })
            property var thread: []   // points on the floor, from the ball to the loose end
            readonly property real threadStep: 10

            function limit(value, size) { return Math.max(inset, Math.min(size - inset, value)); }

            function keepInside() {
                if (touched) {
                    const dx = limit(cx, floor.width) - cx, dy = limit(cy, floor.height) - cy;
                    cx += dx;
                    cy += dy;
                    thread = thread.map(([x, y]) => [limit(x + dx, floor.width), limit(y + dy, floor.height)]);
                } else {
                    cx = home.x;
                    cy = home.y;
                    thread = Array.from({length: 18}, (_, i) => [cx + 7 * i, cy + 0.8 * r + 8 * Math.sin(i * 0.75) + 0.1 * i * i]);
                }
            }
            function kick(x, y) {
                vx += x;
                vy += y;
                touched = awake = true;
            }
            function swat(x, y) {
                const away = Math.hypot(cx - x, cy - y);
                if (away >= reach)
                    return;
                const angle = away < 3 ? Math.random() * 2 * Math.PI : Math.atan2(cy - y, cx - x), speed = 900 * (1 - 0.8 * away / reach);
                kick(speed * Math.cos(angle), speed * Math.sin(angle));
            }
            function comeHome() {
                const angle = Math.atan2(home.y - cy, home.x - cx), speed = Math.sqrt(2 * friction * Math.hypot(home.x - cx, home.y - cy));
                vx = vy = 0;
                kick(speed * Math.cos(angle), speed * Math.sin(angle));
            }
            function grab(x, y) {
                held = true;
                vx = vy = 0;
                grabbedAt = Qt.point(x, y);
                goal = Qt.point(cx, cy);
            }
            function pull(x, y) {
                if (!held)
                    return;
                goal = Qt.point(limit(goal.x + x - grabbedAt.x, floor.width), limit(goal.y + y - grabbedAt.y, floor.height));
                grabbedAt = Qt.point(x, y);
                touched = awake = true;
            }
            function release(x, y) {
                if (held && !awake && Math.hypot(vx, vy) < 1)
                    swat(x, y);
                held = false;
            }

            // A soft wall, which gives back about half of the speed.
            function push(dent, speed) { return dent ? 5000 * dent - 27 * speed : 0; }

            function advance(seconds) {
                const fromX = cx, fromY = cy;
                if (held) {
                    const ease = 1 - Math.exp(-30 * seconds), memory = 1 - Math.exp(-20 * seconds);
                    cx += (goal.x - cx) * ease;
                    cy += (goal.y - cy) * ease;
                    vx += ((cx - fromX) / seconds - vx) * memory;
                    vy += ((cy - fromY) / seconds - vy) * memory;
                    awake = Math.hypot(vx, vy) > 4;
                } else {
                    for (let i = 0; i < 4; ++i) {   // small steps, because the walls are stiff
                        const dt = seconds / 4;
                        vx += push(dentX, vx) * dt;
                        vy += push(dentY, vy) * dt;
                        const speed = Math.hypot(vx, vy), left = speed && Math.min(1500 / speed, Math.max(0, 1 - friction * dt / speed));
                        vx *= left;
                        vy *= left;
                        cx += vx * dt;
                        cy += vy * dt;
                    }
                    awake = vx !== 0 || vy !== 0;
                }
                roll(cx - fromX, cy - fromY);
            }
            function roll(dx, dy) {
                const distance = Math.hypot(dx, dy);
                if (!distance)
                    return;
                const kx = -dy / distance, ky = dx / distance, sin = Math.sin(distance / r), cos = Math.cos(distance / r);
                axes = axes.map(([x, y, z]) => {
                    const along = (kx * x + ky * y) * (1 - cos);
                    return [x * cos + ky * z * sin + kx * along, y * cos - kx * z * sin + ky * along, z * cos + (kx * y - ky * x) * sin];
                });
                // Each point is drawn along by the one before it, once the thread between them is taut.
                let [px, py] = [cx, cy + 0.8 * r];
                thread = thread.map(([x, y], i) => {
                    const slack = i ? threadStep / Math.hypot(x - px, y - py) : 0;
                    if (slack < 1)
                        [x, y] = [px + (x - px) * slack, py + (y - py) * slack];
                    return [px, py] = [x, y];
                });
            }
            onAxesChanged: yarn.requestPaint()

            FrameAnimation {
                running: ball.awake
                onTriggered: ball.advance(Math.min(Math.max(frameTime, 0.001), 0.034))
            }

            Shape {
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: "#d98a0c"
                    strokeWidth: 2.5
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    PathSvg {
                        path: ball.thread.map(([x, y], i, all) => {
                            const [nx, ny] = all[i + 1] ?? [x, y], curl = 0.4 * Math.sin(0.9 * i);   // yarn is never quite straight
                            [x, y] = [x + curl * (y - ny), y - curl * (x - nx)];
                            return `${i ? "Q" : "M"} ${x} ${y} ${i ? `${(x + nx) / 2} ${(y + ny) / 2}` : ""}`;
                        }).join(" ")
                    }
                }
            }
            Rectangle {   // the shadow
                x: ball.cx - ball.r
                y: ball.cy - 0.12 * ball.r
                width: 2 * ball.r
                height: width
                radius: ball.r
                color: window.dark ? "#60000000" : "#1c000000"
                transform: Scale { origin.y: ball.r; yScale: 0.26 }
            }
            Canvas {
                id: yarn
                width: 2 * ball.r + 8
                height: width
                x: ball.cx - width / 2
                y: ball.cy - height / 2
                transform: Scale {
                    origin { x: yarn.width / 2; y: yarn.height / 2 }
                    xScale: Math.min(1, (ball.inset - Math.abs(ball.dentX)) / ball.r)
                    yScale: Math.min(1, (ball.inset - Math.abs(ball.dentY)) / ball.r)
                }
                onPaint: {
                    const g = getContext("2d"), r = ball.r;
                    g.reset();
                    g.translate(width / 2, height / 2);
                    g.beginPath();
                    g.arc(0, 0, r, 0, 2 * Math.PI);
                    g.fillStyle = window.amber;
                    g.fill();
                    g.clip();
                    for (const [ax, ay, az] of ball.axes) {
                        // The strands are circles around the axis, and u and w span their planes. The front half of a circle
                        // is centred on u, the direction that comes closest to the viewer.
                        const flat = Math.hypot(ax, ay) || 1e-6;
                        const ux = -az * ax / flat, uy = -az * ay / flat, wx = -ay / flat, wy = ax / flat;
                        g.beginPath();
                        for (let strand = -3; strand <= 3; ++strand) {
                            const height = strand * 0.15, radius = Math.sqrt(1 - height * height);
                            const half = Math.acos(Math.max(-1, Math.min(1, -az * height / (flat * radius))));
                            for (let i = 0; i <= 16; ++i) {
                                const angle = half * (i / 8 - 1), u = radius * Math.cos(angle), w = radius * Math.sin(angle);
                                const x = r * (ax * height + ux * u + wx * w), y = r * (ay * height + uy * u + wy * w);
                                if (i)
                                    g.lineTo(x, y);
                                else
                                    g.moveTo(x, y);
                            }
                        }
                        // The wide line covers the bundles below.
                        g.lineWidth = 0.17 * r;
                        g.strokeStyle = window.amber;
                        g.stroke();
                        g.lineWidth = 1.5;
                        g.strokeStyle = "#c97a06";
                        g.stroke();
                    }
                }
            }
        }

        Text {
            id: title
            x: 20
            y: 18
            text: window.title
            color: window.ink
            font { pixelSize: 20; weight: Font.Bold }
        }
        Text {
            anchors { left: title.right; leftMargin: 10; baseline: title.baseline }
            text: Object.keys(window.done).length + " / " + window.entries.length
            color: window.faint
            font.pixelSize: 13
        }
        Text {
            anchors { left: title.left; top: title.bottom; topMargin: 6 }
            width: Math.min(floor.width - 40, 420)
            wrapMode: Text.Wrap
            lineHeight: 1.25
            text: window.shown?.how ?? "全部試過了，再陪牠玩一下吧。"
            color: window.faint
            font.pixelSize: 13
        }
    }

    // -- The volume, as a thermometer. playground.sh reads these lines and announces the change like Plasma does.

    T.Slider {
        id: volume
        anchors { top: floor.top; bottom: floor.bottom; right: parent.right; rightMargin: 16 }
        width: 64
        topPadding: 44
        bottomPadding: 58
        orientation: Qt.Vertical
        to: 100
        stepSize: 5
        value: 50
        wheelEnabled: true
        property int percent: 50   // a touchpad scrolls by fractions
        onMoved: {
            rest.putOff();
            if (percent === Math.round(value))
                return;
            percent = Math.round(value);
            console.log("VOLUME " + percent);
            window.tick("volume");
        }
        Accessible.name: "音量"

        background: Rectangle {
            radius: 16
            color: window.card
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 16
                text: "音量"
                color: window.faint
                font.pixelSize: 12
            }
            Repeater {
                model: 5
                Rectangle {
                    required property int index
                    x: tube.x - 11
                    y: volume.topPadding + volume.handle.height / 2 + index / 4 * (volume.availableHeight - volume.handle.height) - 1
                    width: 6
                    height: 2
                    radius: 1
                    color: window.groove
                }
            }
            Rectangle {
                id: tube
                anchors.horizontalCenter: parent.horizontalCenter
                y: volume.topPadding
                width: 12
                height: bulb.y + bulb.height / 2 - y
                radius: 6
                color: window.groove
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: parent.height + tube.y - volume.handle.y - volume.handle.height / 2
                    color: window.amber
                    visible: volume.percent > 0
                }
            }
            Rectangle {
                id: bulb
                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 12 }
                width: 38
                height: 38
                radius: 19
                color: volume.percent > 0 ? window.amber : window.groove
                Text {
                    anchors.centerIn: parent
                    text: volume.percent || "靜音"
                    color: volume.percent > 0 ? window.amberInk : window.ink
                    font { pixelSize: 13; weight: Font.DemiBold }
                }
            }
        }
        handle: Rectangle {
            x: (volume.width - width) / 2
            y: volume.topPadding + volume.visualPosition * (volume.availableHeight - height)
            width: 22
            height: 22
            radius: 11
            color: "#ffffff"
            border { width: volume.visualFocus ? 3 : 1; color: volume.visualFocus ? window.amber : "#22000000" }
        }
    }

    // -- The list

    Grid {
        id: list
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 16 }
        columns: window.width < 820 ? 4 : 8
        spacing: 8
        readonly property int tileWidth: (window.width - 32 + spacing) / columns - spacing

        Repeater {
            model: window.entries.length   // not the entries: their texts change with the window, and that would build new tiles
            Rectangle {
                id: tile
                required property int index
                readonly property var entry: window.entries[index]
                readonly property bool place: entry.shape !== undefined || entry.press !== undefined
                readonly property bool ticked: window.done[entry.id] ?? false
                width: list.tileWidth
                height: 46
                radius: 12
                color: !place ? "transparent" : over.hovered ? window.mix(window.card, window.amber, 0.2) : window.card
                Accessible.role: Accessible.ListItem
                Accessible.name: entry.name + "，" + entry.reaction + (ticked ? "，試過了" : "")

                HoverHandler {
                    id: over
                    cursorShape: tile.entry.shape ?? Qt.ArrowCursor
                    onHoveredChanged: {
                        if (hovered)
                            window.pointedAt = tile.entry.id;
                        else if (window.pointedAt === tile.entry.id)
                            window.pointedAt = "";
                    }
                }
                Timer {   // passing over it does not count
                    interval: 500
                    running: over.hovered && tile.entry.shape !== undefined && !tile.ticked
                    onTriggered: window.tick(tile.entry.id)
                }
                TapHandler {
                    enabled: tile.entry.press !== undefined
                    onTapped: tile.entry.press()
                }
                DragHandler {
                    enabled: tile.entry.id === "resize"
                    target: null
                    onActiveChanged: if (active) window.startSystemResize(Qt.RightEdge | Qt.BottomEdge)
                }

                Column {
                    x: 10
                    anchors.verticalCenter: parent.verticalCenter
                    visible: !field.item?.activeFocus
                    Text {
                        text: tile.entry.name
                        color: window.ink
                        font { pixelSize: 13; weight: Font.Medium }
                    }
                    Text {
                        text: tile.entry.reaction
                        color: window.faint
                        font.pixelSize: 11
                    }
                }
                Loader {
                    id: field
                    anchors { fill: parent; leftMargin: 10; rightMargin: 28 }
                    active: tile.entry.id === "text"
                    sourceComponent: TextInput {
                        onActiveFocusChanged: if (!activeFocus) clear()
                        verticalAlignment: TextInput.AlignVCenter
                        clip: true
                        color: window.ink
                        selectionColor: window.amber
                        selectedTextColor: window.amberInk
                        font.pixelSize: 13
                    }
                }

                Rectangle {   // the tick: a paw print
                    anchors { right: parent.right; top: parent.top; margins: 6 }
                    width: 18
                    height: 18
                    radius: 9
                    color: tile.ticked ? window.amber : window.groove
                    scale: tile.ticked ? 1 : 0.6
                    Behavior on scale { NumberAnimation { duration: 350; easing { type: Easing.OutBack; overshoot: 4 } } }
                    Repeater {
                        model: tile.ticked ? [[5.6, 8.8, 6.8, 5.2], [3.6, 6.6, 2.6, 3], [6, 4, 2.6, 3.2], [9.4, 4, 2.6, 3.2], [11.8, 6.6, 2.6, 3]] : []
                        Rectangle {
                            required property var modelData
                            x: modelData[0]
                            y: modelData[1]
                            width: modelData[2]
                            height: modelData[3]
                            radius: height / 2
                            color: window.amberInk
                        }
                    }
                }
            }
        }
    }
}
