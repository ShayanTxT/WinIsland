import QtQuick
import QtQuick.Effects
import QtQuick.Shapes

Item {
    id: root
    width: canvasW
    height: canvasH

    readonly property real sc: bridge.uiScale
    readonly property bool isNotch: bridge.styleMode === "notch"
    readonly property real baseY: isNotch ? 0.0 : bridge.topMargin
    readonly property bool isHovered: pillHover.hovered

    readonly property real expW: 528.0 * sc
    readonly property real expH: 264.0 * sc

    readonly property real targetW: {
        if (bridge.expanded) return expW;
        if (bridge.osdKind === "volume") return 256.0 * sc;
        if (bridge.osdKind === "lock") return 196.0 * sc;
        if (bridge.osdKind === "privacy") return 246.0 * sc;
        if (bridge.osdKind === "timer_done") return 260.0 * sc;
        if (bridge.osdKind === "notif") return 372.0 * sc;

        var peek = root.isHovered ? 12.0 : 0.0;
        if (bridge.mediaActive) {
            var ctrlBoost = (root.isHovered && bridge.hoverControls) ? 48.0 : 0.0;
            return 236.0 * sc + Math.max(peek, ctrlBoost);
        }
        if (bridge.timerActive) return 154.0 * sc + peek;
        return 168.0 * sc + peek;
    }

    readonly property real targetH: {
        if (bridge.expanded) return expH;
        if (bridge.osdKind === "volume") return 40.0 * sc;
        if (bridge.osdKind === "lock") return 36.0 * sc;
        if (bridge.osdKind === "privacy") return 38.0 * sc;
        if (bridge.osdKind === "timer_done") return 44.0 * sc;
        if (bridge.osdKind === "notif") return 56.0 * sc;
        var peek = root.isHovered ? 2.0 : 0.0;
        if (bridge.mediaActive || bridge.timerActive) return 34.0 * sc + peek;
        return 32.0 * sc + peek;
    }

    readonly property real targetRadius: {
        if (bridge.expanded) return isNotch ? 24.0 : 28.0;
        if (bridge.osdKind === "notif") return 24.0;
        return targetH / 2.0;
    }

    readonly property real targetSplitW: (!bridge.expanded && bridge.osdKind === "" && bridge.mediaActive && bridge.timerActive)
                                         ? (76.0 * sc) : 0.0

    // Crisp Apple-tuned 100Hz GPU Spring Physics (~275ms settle, ~4.5% overshoot)
    readonly property real targetY: bridge.fullscreenHidden ? -(targetH + 28.0) : baseY
    property real pillW: targetW
    property real pillH: targetH
    property real pillRadius: targetRadius
    property real pillY: targetY
    property real splitW: targetSplitW

    Behavior on pillW { SpringAnimation { spring: 18.0; damping: 0.62; epsilon: 0.2 } }
    Behavior on pillH { SpringAnimation { spring: 18.0; damping: 0.64; epsilon: 0.2 } }
    Behavior on pillRadius { SpringAnimation { spring: 18.0; damping: 0.66; epsilon: 0.2 } }
    Behavior on pillY { SpringAnimation { spring: 20.0; damping: 0.76; epsilon: 0.2 } }
    Behavior on splitW { SpringAnimation { spring: 17.0; damping: 0.60; epsilon: 0.2 } }

    readonly property real splitRatio: targetSplitW > 1 ? Math.min(1.0, splitW / (76.0 * sc)) : 0.0
    readonly property real splitGap: splitW > 2 ? (-10.0 + 19.0 * splitRatio) : 0.0
    readonly property real totalW: pillW + (splitW > 2 ? Math.max(0.0, splitGap + splitW) : 0.0)
    readonly property real pillX: (width - totalW) / 2.0
    readonly property real splitX: pillX + pillW + splitGap

    readonly property color glowColor: bridge.osdKind === "timer_done" ? "#FF9F0A" : bridge.accentColor
    readonly property color frostedTint: (bridge.ambientGlow && (bridge.mediaActive || bridge.expanded))
                                         ? Qt.tint("#F408080D", Qt.alpha(root.glowColor, bridge.expanded ? 0.16 : 0.08))
                                         : "#F408080D"

    function syncHitRects() {
        bridge.updateHitRects(pillX, pillY, pillW, pillH, splitX, pillY, splitW, pillH);
    }
    onPillXChanged: syncHitRects()
    onPillYChanged: syncHitRects()
    onPillWChanged: syncHitRects()
    onPillHChanged: syncHitRects()
    onSplitWChanged: syncHitRects()
    Component.onCompleted: syncHitRects()

    Timer {
        id: hoverExpandTimer
        interval: 380
        onTriggered: {
            if (bridge.hoverAutoExpand && !bridge.expanded && root.isHovered)
                bridge.expand("");
        }
    }

    // Soft Elliptical Ambient Glow behind capsule (zero FBO reallocation!)
    Item {
        id: glowHost
        visible: bridge.ambientGlow && (bridge.mediaActive || bridge.expanded || bridge.osdKind !== "")
        x: root.pillX - 34
        y: root.pillY - 12
        width: root.pillW + 68
        height: root.pillH + 38
        opacity: bridge.fullscreenHidden ? 0.0 : (bridge.expanded ? 0.42 : (bridge.mediaPlaying ? 0.30 : 0.15))
        Behavior on opacity { NumberAnimation { duration: 200; easing.type: Easing.InOutCubic } }

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: "transparent"
                fillGradient: RadialGradient {
                    centerX: glowHost.width * 0.5
                    centerY: glowHost.height * 0.46
                    centerRadius: Math.max(glowHost.width, glowHost.height) * 0.50
                    focalX: glowHost.width * 0.5; focalY: glowHost.height * 0.46
                    GradientStop { position: 0.0; color: Qt.alpha(root.glowColor, 0.72) }
                    GradientStop { position: 0.55; color: Qt.alpha(root.glowColor, 0.24) }
                    GradientStop { position: 1.0; color: "transparent" }
                }
                PathAngleArc {
                    centerX: glowHost.width * 0.5; centerY: glowHost.height * 0.5
                    radiusX: glowHost.width * 0.49; radiusY: glowHost.height * 0.49
                    startAngle: 0; sweepAngle: 360
                }
            }
        }
    }

    // Liquid Metaball Neck bridging Main Pill & Split Bubble while separating
    Shape {
        id: metaballBridge
        readonly property real pinch: Math.max(0.0, (root.splitRatio - 0.16) / 0.62)
        visible: root.splitW > 4 && pinch < 0.96 && root.splitGap > -8 && root.splitGap <= 14 && !bridge.expanded && !bridge.fullscreenHidden
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            id: metaPath
            fillColor: "#F408080D"
            strokeColor: "transparent"
            readonly property real xLeft: root.pillX + root.pillW - root.pillH * 0.35
            readonly property real xRight: root.splitX + root.pillH * 0.35
            readonly property real cx: (root.pillX + root.pillW + root.splitX) * 0.5
            readonly property real cy: root.pillY + root.pillH * 0.5
            readonly property real neckHalf: Math.max(1.0, (root.pillH * 0.5) * (1.0 - metaballBridge.pinch * 0.92))
            readonly property real yTop: root.pillY + 0.5
            readonly property real yBot: root.pillY + root.pillH - 0.5

            startX: metaPath.xLeft; startY: metaPath.yTop
            PathCubic {
                control1X: metaPath.cx - 2; control1Y: metaPath.yTop
                control2X: metaPath.cx - 1.5; control2Y: metaPath.cy - metaPath.neckHalf
                x: metaPath.cx; y: metaPath.cy - metaPath.neckHalf
            }
            PathCubic {
                control1X: metaPath.cx + 1.5; control1Y: metaPath.cy - metaPath.neckHalf
                control2X: metaPath.cx + 2; control2Y: metaPath.yTop
                x: metaPath.xRight; y: metaPath.yTop
            }
            PathLine { x: metaPath.xRight; y: metaPath.yBot }
            PathCubic {
                control1X: metaPath.cx + 2; control1Y: metaPath.yBot
                control2X: metaPath.cx + 1.5; control2Y: metaPath.cy + metaPath.neckHalf
                x: metaPath.cx; y: metaPath.cy + metaPath.neckHalf
            }
            PathCubic {
                control1X: metaPath.cx - 1.5; control1Y: metaPath.cy + metaPath.neckHalf
                control2X: metaPath.cx - 2; control2Y: metaPath.yBot
                x: metaPath.xLeft; y: metaPath.yBot
            }
            PathLine { x: metaPath.xLeft; y: metaPath.yTop }
        }
    }

    // Detached Live Activity Split Timer Bubble
    Rectangle {
        id: splitBubble
        visible: root.splitW > 8 && !bridge.expanded
        x: root.splitX
        y: root.pillY
        width: root.splitW
        height: root.pillH
        radius: root.isNotch ? Math.min(18, root.pillH * 0.5) : root.pillH / 2
        color: "#F408080D"
        border.color: "#22FFFFFF"
        border.width: 1
        opacity: (bridge.expanded || bridge.fullscreenHidden) ? 0.0 : 1.0
        scale: bridge.fullscreenHidden ? 0.84 : 1.0
        transformOrigin: Item.Top
        clip: true
        Behavior on opacity { NumberAnimation { duration: 200; easing.type: Easing.InOutCubic } }
        Behavior on scale { SpringAnimation { spring: 20.0; damping: 0.75; epsilon: 0.004 } }

        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: "#99000000"
            shadowBlur: 0.65
            shadowVerticalOffset: 4
        }

        Item {
            x: 9
            anchors.verticalCenter: parent.verticalCenter
            width: 18; height: 18
            Shape {
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    fillColor: "transparent"
                    strokeColor: "#2CFFFFFF"
                    strokeWidth: 2.1
                    PathAngleArc { centerX: 9; centerY: 9; radiusX: 7; radiusY: 7; startAngle: 0; sweepAngle: 360 }
                }
                ShapePath {
                    fillColor: "transparent"
                    strokeColor: "#FF9F0A"
                    strokeWidth: 2.1
                    capStyle: ShapePath.RoundCap
                    PathAngleArc {
                        centerX: 9; centerY: 9; radiusX: 7; radiusY: 7
                        startAngle: -90
                        sweepAngle: bridge.timerProgress * 360
                    }
                }
            }
        }

        Text {
            visible: parent.width >= 60
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            text: bridge.timerText
            color: bridge.timerRunning ? "#FF9F0A" : "#A6A8BA"
            font.family: "Cascadia Mono"
            font.pixelSize: 11
            font.weight: Font.Bold
        }

        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: bridge.expand("timer")
        }
    }

    // Main Capsule Shell Container
    Item {
        id: mainShell
        x: root.pillX
        y: root.pillY
        width: root.pillW
        height: root.pillH
        opacity: bridge.fullscreenHidden ? 0.0 : 1.0
        scale: bridge.fullscreenHidden ? 0.84 : 1.0
        transformOrigin: Item.Top
        Behavior on opacity { NumberAnimation { duration: 200; easing.type: Easing.InOutCubic } }
        Behavior on scale { SpringAnimation { spring: 20.0; damping: 0.75; epsilon: 0.004 } }

        HoverHandler {
            id: pillHover
            onHoveredChanged: {
                if (hovered) hoverExpandTimer.restart();
                else hoverExpandTimer.stop();
            }
        }

        // Soft GPU Drop Shadow (Floating Pill Mode)
        Rectangle {
            anchors.fill: parent
            radius: root.pillRadius
            color: "#F408080D"
            visible: !root.isNotch
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: "#B0000000"
                shadowBlur: 0.78
                shadowVerticalOffset: 6
            }
        }

        // Capsule / Notch Surface (single rock-solid Rectangle; Notch clips top radius cleanly)
        Item {
            id: capsuleClip
            anchors.fill: parent
            clip: root.isNotch

            Rectangle {
                x: 0
                y: root.isNotch ? -root.pillRadius : 0
                width: parent.width
                height: root.isNotch ? (parent.height + root.pillRadius) : parent.height
                radius: root.pillRadius
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0.0; color: root.frostedTint }
                    GradientStop { position: 0.45; color: "#F408080D" }
                    GradientStop { position: 1.0; color: "#F408080D" }
                }
                border.color: (root.isHovered || bridge.expanded || dropArea.containsDrag) ? "#40FFFFFF" : "#20FFFFFF"
                border.width: 1.1
            }

            // Subtle top specular highlight line (Floating Pill)
            Rectangle {
                visible: !root.isNotch
                y: 1
                height: 1
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.max(12, parent.width - root.pillRadius * 2)
                color: root.isHovered ? "#30FFFFFF" : "#18FFFFFF"
            }

            // Background Click & Wheel Handler
            MouseArea {
                id: islandMa
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                enabled: !bridge.expanded
                z: 1
                cursorShape: Qt.PointingHandCursor
                onClicked: function(mouse) {
                    if (mouse.button === Qt.RightButton) {
                        bridge.expand("settings");
                        return;
                    }
                    if (bridge.osdKind === "notif") {
                        bridge.expand("alerts");
                    } else if (bridge.osdKind === "timer_done") {
                        bridge.expand("timer");
                    } else {
                        bridge.expand(bridge.mediaActive ? "media" : "");
                    }
                }
                onWheel: function(wheel) {
                    if (!bridge.expanded && wheel.angleDelta.y !== 0) {
                        bridge.stepVolume(wheel.angleDelta.y > 0 ? 0.03 : -0.03);
                        wheel.accepted = true;
                    }
                }
            }

            // Compact / OSD Layer
            CompactContent {
                id: compactContent
                anchors.fill: parent
                z: 5
                hovered: root.isHovered
                opacity: (!bridge.expanded && root.pillW < root.expW * 0.62) ? 1.0 : 0.0
                visible: opacity > 0.01
                Behavior on opacity { NumberAnimation { duration: 95; easing.type: Easing.OutQuad } }
            }

            // Fixed-Size Expanded Hub (fades in cleanly once shell passes 62% width!)
            ExpandedHub {
                id: expandedContainer
                z: 10
                width: root.expW / root.sc
                height: root.expH / root.sc
                anchors.centerIn: parent
                opacity: (bridge.expanded && root.pillW > root.expW * 0.62) ? 1.0 : 0.0
                visible: opacity > 0.01
                scale: bridge.expanded ? root.sc : (0.88 * root.sc)

                Behavior on opacity { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                Behavior on scale { SpringAnimation { spring: 20.0; damping: 0.66; epsilon: 0.005 } }
            }

            DropArea {
                id: dropArea
                anchors.fill: parent
                onEntered: function(drag) {
                    if (drag.hasUrls) {
                        bridge.expand("shelf");
                        drag.acceptProposedAction();
                    }
                }
                onDropped: function(drop) {
                    if (drop.hasUrls) {
                        bridge.addShelfUrls(drop.urls);
                        bridge.expand("shelf");
                        drop.acceptProposedAction();
                    }
                }
            }
        }
    }
}
