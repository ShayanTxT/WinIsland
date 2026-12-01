import QtQuick
import QtQuick.Shapes

Item {
    id: root
    property bool hovered: false
    property bool showHoverControls: hovered && bridge.mediaActive && bridge.osdKind === "" && bridge.hoverControls

    readonly property bool isRtl: /[\u0590-\u08FF]/.test(bridge.mediaTitle)
    readonly property bool notifRtl: /[\u0590-\u08FF]/.test(bridge.osdTitle + bridge.osdBody)

    // ------------------------------------------------------------------
    // Normal Compact Pill Content (Idle / Media / Timer)
    // ------------------------------------------------------------------
    Item {
        id: compactLayer
        anchors.fill: parent
        visible: bridge.osdKind === ""

        // 1. MEDIA ACTIVE COMPACT
        Item {
            anchors.fill: parent
            visible: bridge.mediaActive

            // Mini album cover on left
            Rectangle {
                id: miniArtBox
                x: 10
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(22, parent.height - 10)
                height: width
                radius: 6
                clip: true
                color: "#1B1B26"

                Image {
                    anchors.fill: parent
                    visible: bridge.hasArt
                    source: bridge.hasArt ? ("image://island/art?v=" + bridge.artRev) : ""
                    fillMode: Image.PreserveAspectCrop
                    smooth: true
                }

                Rectangle {
                    anchors.fill: parent
                    visible: !bridge.hasArt
                    gradient: Gradient {
                        GradientStop { position: 0.0; color: bridge.accentColor }
                        GradientStop { position: 1.0; color: "#181822" }
                    }
                    VectorIcon {
                        anchors.centerIn: parent
                        glyph: "note"
                        iconSize: 12
                        color: "#FFFFFF"
                    }
                }
            }

            // Right side: Spectrum + Privacy dots OR Hover Quick Transport
            Item {
                id: rightCluster
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                height: parent.height
                width: root.showHoverControls ? 74 : (specRow.width + (privDots.visible ? privDots.width + 6 : 0))

                // Privacy dots (Mic Orange / Cam Green)
                Row {
                    id: privDots
                    visible: !root.showHoverControls && (bridge.micActive || bridge.camActive)
                    anchors.right: specRow.left
                    anchors.rightMargin: 6
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 4

                    Rectangle {
                        visible: bridge.micActive
                        width: 6; height: 6; radius: 3
                        color: "#FF9500"
                    }
                    Rectangle {
                        visible: bridge.camActive
                        width: 6; height: 6; radius: 3
                        color: "#30D158"
                    }
                }

                // 5-bar real-time spectrum
                Row {
                    id: specRow
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2.5
                    opacity: root.showHoverControls ? 0.0 : 1.0
                    visible: opacity > 0.02
                    Behavior on opacity { NumberAnimation { duration: 130 } }

                    Repeater {
                        model: 5
                        delegate: Rectangle {
                            required property int index
                            width: 2.8
                            radius: 1.4
                            anchors.verticalCenter: parent.verticalCenter
                            height: {
                                var arr = bridge.spectrumLevels;
                                var lvl = (arr && arr.length > index) ? arr[index] : 0.16;
                                return Math.max(4, Math.min(16, lvl * 16));
                            }
                            color: bridge.accentColor
                            opacity: bridge.mediaPlaying ? 0.95 : 0.48
                            Behavior on height { NumberAnimation { duration: 75; easing.type: Easing.OutCubic } }
                        }
                    }
                }

                // Hover Mini Transport Controls [◀ | ⏸/▶ | ▶] (static items so toggle never destroys delegate)
                Row {
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2
                    opacity: root.showHoverControls ? 1.0 : 0.0
                    visible: opacity > 0.02
                    Behavior on opacity { NumberAnimation { duration: 140 } }

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: hPrevMa.containsMouse ? "#30FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: "prev"; iconSize: 12; color: "#F5F5FC" }
                        MouseArea {
                            id: hPrevMa
                            anchors.fill: parent
                            hoverEnabled: true
                            preventStealing: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: function(mouse) { mouse.accepted = true; bridge.mediaPrev(); }
                        }
                    }

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: hPlayMa.containsMouse ? "#30FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: bridge.mediaPlaying ? "pause" : "play"; iconSize: 12; color: "#F5F5FC" }
                        MouseArea {
                            id: hPlayMa
                            anchors.fill: parent
                            hoverEnabled: true
                            preventStealing: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: function(mouse) { mouse.accepted = true; bridge.mediaToggle(); }
                        }
                    }

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: hNextMa.containsMouse ? "#30FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: "next"; iconSize: 12; color: "#F5F5FC" }
                        MouseArea {
                            id: hNextMa
                            anchors.fill: parent
                            hoverEnabled: true
                            preventStealing: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: function(mouse) { mouse.accepted = true; bridge.mediaNext(); }
                        }
                    }
                }
            }

            // Center title with 100Hz GPU marquee scroll
            Item {
                id: titleClip
                anchors.left: miniArtBox.right
                anchors.leftMargin: 8
                anchors.right: rightCluster.left
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                height: parent.height
                clip: true

                property real scrollX: 0
                property real pauseTimer: 1.4
                readonly property real textW: titleMeasure.implicitWidth
                readonly property bool needsScroll: textW > width + 2

                onNeedsScrollChanged: { scrollX = 0; pauseTimer = 1.4; }
                Connections {
                    target: bridge
                    function onStateChanged() {
                        titleClip.scrollX = 0;
                        titleClip.pauseTimer = 1.4;
                    }
                }

                FrameAnimation {
                    running: titleClip.visible && titleClip.needsScroll && bridge.mediaPlaying && !root.hovered && !bridge.expanded
                    onTriggered: {
                        if (titleClip.pauseTimer > 0) {
                            titleClip.pauseTimer -= frameTime;
                            return;
                        }
                        titleClip.scrollX += frameTime * 26.0;
                        var cycle = titleClip.textW + 34.0;
                        if (titleClip.scrollX >= cycle) {
                            titleClip.scrollX = 0;
                            titleClip.pauseTimer = 1.4;
                        }
                    }
                }

                Text {
                    id: titleMeasure
                    visible: false
                    text: bridge.mediaTitle
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }

                Text {
                    visible: !titleClip.needsScroll
                    anchors.fill: parent
                    verticalAlignment: Text.AlignVCenter
                    horizontalAlignment: root.isRtl ? Text.AlignRight : Text.AlignLeft
                    text: bridge.mediaTitle
                    color: bridge.mediaPlaying ? "#F4F4FA" : "#A6A8BA"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }

                Item {
                    visible: titleClip.needsScroll
                    anchors.fill: parent
                    Text {
                        y: (parent.height - height) / 2
                        x: -titleClip.scrollX
                        text: bridge.mediaTitle
                        color: bridge.mediaPlaying ? "#F4F4FA" : "#A6A8BA"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                    Text {
                        y: (parent.height - height) / 2
                        x: (titleClip.textW + 34.0) - titleClip.scrollX
                        text: bridge.mediaTitle
                        color: bridge.mediaPlaying ? "#F4F4FA" : "#A6A8BA"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                }
            }
        }

        // 2. TIMER ONLY COMPACT
        Item {
            anchors.fill: parent
            visible: !bridge.mediaActive && bridge.timerActive

            Item {
                x: 11
                anchors.verticalCenter: parent.verticalCenter
                width: 19; height: 19
                Shape {
                    anchors.fill: parent
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        fillColor: "transparent"
                        strokeColor: "#33FFFFFF"
                        strokeWidth: 2.2
                        PathAngleArc { centerX: 9.5; centerY: 9.5; radiusX: 7.5; radiusY: 7.5; startAngle: 0; sweepAngle: 360 }
                    }
                    ShapePath {
                        fillColor: "transparent"
                        strokeColor: "#FF9F0A"
                        strokeWidth: 2.2
                        capStyle: ShapePath.RoundCap
                        PathAngleArc {
                            centerX: 9.5; centerY: 9.5; radiusX: 7.5; radiusY: 7.5
                            startAngle: -90
                            sweepAngle: bridge.timerProgress * 360
                        }
                    }
                }
            }

            Row {
                anchors.right: parent.right
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6

                Rectangle {
                    visible: bridge.micActive
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6; height: 6; radius: 3; color: "#FF9500"
                }
                Rectangle {
                    visible: bridge.camActive
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6; height: 6; radius: 3; color: "#30D158"
                }
                Text {
                    text: bridge.timerText
                    color: bridge.timerRunning ? "#FF9F0A" : "#A6A8BA"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 12
                    font.weight: Font.Bold
                }
            }
        }

        // 3. IDLE PILL
        Item {
            anchors.fill: parent
            visible: !bridge.mediaActive && !bridge.timerActive

            Row {
                x: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 7

                Rectangle {
                    id: idleDot
                    anchors.verticalCenter: parent.verticalCenter
                    width: 7; height: 7; radius: 3.5
                    color: bridge.camActive ? "#30D158" : (bridge.micActive ? "#FF9500" : (bridge.shelfCount > 0 ? "#38BDF8" : "#30D158"))
                    SequentialAnimation on opacity {
                        loops: Animation.Infinite
                        running: !bridge.mediaActive && !bridge.timerActive
                        NumberAnimation { to: 0.45; duration: 1300; easing.type: Easing.InOutSine }
                        NumberAnimation { to: 1.0; duration: 1300; easing.type: Easing.InOutSine }
                    }
                }

                Text {
                    visible: bridge.shelfCount > 0
                    anchors.verticalCenter: parent.verticalCenter
                    text: bridge.shelfCount + "F"
                    color: "#38BDF8"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 11
                    font.weight: Font.Bold
                }
            }

            Text {
                anchors.right: parent.right
                anchors.rightMargin: 13
                anchors.verticalCenter: parent.verticalCenter
                text: bridge.clockText
                color: "#F2F2FA"
                font.family: "Cascadia Mono"
                font.pixelSize: 12
                font.weight: Font.DemiBold
            }
        }
    }

    // ------------------------------------------------------------------
    // Transient OSD Overlay (Volume / Lock / Privacy / Timer Done / Notif)
    // ------------------------------------------------------------------
    Item {
        id: osdLayer
        anchors.fill: parent
        visible: bridge.osdKind !== ""

        // Volume OSD
        Item {
            anchors.fill: parent
            visible: bridge.osdKind === "volume"

            VectorIcon {
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                glyph: bridge.osdFlag ? "muted" : "speaker"
                iconSize: 18
                color: bridge.osdFlag ? "#FF453A" : "#FFFFFF"
            }

            CapsuleSlider {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.leftMargin: 42
                anchors.right: volPct.left
                anchors.rightMargin: 10
                enabledControl: false
                value: bridge.osdFlag ? 0.0 : bridge.osdValue
                fillColor: bridge.accentColor
                baseHeight: 6
            }

            Text {
                id: volPct
                anchors.right: parent.right
                anchors.rightMargin: 14
                anchors.verticalCenter: parent.verticalCenter
                text: bridge.osdFlag ? bridge.tr("muted", bridge.language) : Math.round(bridge.osdValue * 100) + "%"
                color: bridge.osdFlag ? "#FF453A" : "#F5F5FC"
                font.family: "Cascadia Mono"
                font.pixelSize: 12
                font.weight: Font.Bold
            }
        }

        // Lock Key OSD
        Row {
            anchors.centerIn: parent
            visible: bridge.osdKind === "lock"
            spacing: 8
            VectorIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: "lock"
                iconSize: 16
                color: bridge.osdFlag ? "#30D158" : "#9A9CAE"
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: bridge.osdTitle
                color: bridge.osdFlag ? "#F5F5FC" : "#A0A2B4"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
                font.weight: Font.Bold
            }
        }

        // Privacy OSD
        Row {
            anchors.centerIn: parent
            visible: bridge.osdKind === "privacy"
            spacing: 8
            VectorIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: bridge.osdApp === "cam" ? "cam" : "mic"
                iconSize: 17
                color: bridge.osdApp === "cam" ? "#30D158" : "#FF9500"
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: bridge.osdTitle
                color: bridge.osdApp === "cam" ? "#30D158" : "#FF9500"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
                font.weight: Font.Bold
            }
        }

        // Timer Done OSD
        Row {
            anchors.centerIn: parent
            visible: bridge.osdKind === "timer_done"
            spacing: 8
            VectorIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: "timer"
                iconSize: 18
                color: "#FF9F0A"
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: bridge.osdTitle
                color: "#FF9F0A"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 13
                font.weight: Font.Bold
            }
        }

        // Notification Banner OSD
        Item {
            anchors.fill: parent
            visible: bridge.osdKind === "notif"

            Rectangle {
                id: notifBadge
                x: 13
                anchors.verticalCenter: parent.verticalCenter
                width: 28; height: 28; radius: 14
                color: Qt.rgba(0.49, 0.36, 1.0, 0.25)
                VectorIcon {
                    anchors.centerIn: parent
                    glyph: "bell"
                    iconSize: 15
                    color: "#D0C4FF"
                }
            }

            Column {
                anchors.left: notifBadge.right
                anchors.leftMargin: 10
                anchors.right: parent.right
                anchors.rightMargin: 14
                anchors.verticalCenter: parent.verticalCenter
                spacing: 1

                Text {
                    width: parent.width
                    text: (bridge.osdTitle && bridge.osdTitle !== bridge.osdApp)
                          ? (bridge.osdApp + " • " + bridge.osdTitle)
                          : (bridge.osdTitle || bridge.osdApp)
                    color: "#F6F6FC"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 12
                    font.weight: Font.Bold
                    elide: Text.ElideRight
                    horizontalAlignment: root.notifRtl ? Text.AlignRight : Text.AlignLeft
                }
                Text {
                    visible: bridge.osdBody !== ""
                    width: parent.width
                    text: bridge.osdBody
                    color: "#A4A6B8"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    elide: Text.ElideRight
                    horizontalAlignment: root.notifRtl ? Text.AlignRight : Text.AlignLeft
                }
            }
        }
    }
}
