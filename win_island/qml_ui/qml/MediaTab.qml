import QtQuick
import QtQuick.Layouts

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 8

        // Artwork + Track Info + Live Equalizer
        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Rectangle {
                id: artCard
                width: 72; height: 72
                radius: 16
                clip: true
                color: "#1B1B26"
                scale: artMa.containsMouse ? 1.03 : 1.0
                Behavior on scale { SpringAnimation { spring: 24.0; damping: 0.64 } }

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
                        GradientStop { position: 1.0; color: "#151520" }
                    }
                    VectorIcon {
                        anchors.centerIn: parent
                        glyph: "note"
                        iconSize: 28
                        color: "#EEFFFFFF"
                    }
                }

                Rectangle {
                    anchors.fill: parent
                    radius: 16
                    color: "transparent"
                    border.color: artMa.containsMouse ? "#55FFFFFF" : "#26FFFFFF"
                    border.width: 1
                }

                MouseArea {
                    id: artMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: bridge.focusMediaApp()
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 5

                    Rectangle {
                        implicitHeight: 19
                        implicitWidth: Math.min(148, appTxt.implicitWidth + 14)
                        Layout.maximumWidth: 148
                        radius: 9.5
                        clip: true
                        color: Qt.alpha(bridge.accentColor, 0.30)
                        border.color: Qt.alpha(bridge.accentColor, 0.55)
                        border.width: 1
                        Text {
                            id: appTxt
                            anchors.centerIn: parent
                            width: Math.min(implicitWidth, parent.width - 12)
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            text: bridge.mediaActive ? bridge.mediaApp : "Idle"
                            color: "#F5F5FC"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 10
                            font.weight: Font.Bold
                        }
                    }

                    // Multi-session switcher chips
                    Repeater {
                        model: bridge.mediaSessions
                        delegate: Rectangle {
                            required property var modelData
                            visible: !modelData.active && bridge.mediaSessions.length > 1
                            implicitHeight: 18
                            implicitWidth: Math.min(96, sessTxt.implicitWidth + 12)
                            Layout.maximumWidth: 96
                            radius: 9
                            clip: true
                            color: sessMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                            border.color: "#20FFFFFF"; border.width: 1
                            Text {
                                id: sessTxt
                                anchors.centerIn: parent
                                width: Math.min(implicitWidth, parent.width - 10)
                                horizontalAlignment: Text.AlignHCenter
                                elide: Text.ElideRight
                                text: modelData.app
                                color: "#C6C8DA"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 10
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                id: sessMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.selectMediaSession(modelData.appId)
                            }
                        }
                    }

                    Item { Layout.fillWidth: true }

                    // 9-bar GPU spectrum
                    Row {
                        spacing: 2.5
                        height: 20
                        Repeater {
                            model: 9
                            delegate: Rectangle {
                                required property int index
                                width: 3; radius: 1.5
                                anchors.verticalCenter: parent.verticalCenter
                                height: {
                                    var arr = bridge.spectrumLevels;
                                    var lvl = (arr && arr.length > index) ? arr[index] : 0.14;
                                    return Math.max(4, Math.min(18, lvl * 18));
                                }
                                color: bridge.accentColor
                                opacity: bridge.mediaPlaying ? 0.96 : 0.45
                                Behavior on height { NumberAnimation { duration: 75; easing.type: Easing.OutCubic } }
                            }
                        }
                    }
                }

                // Marquee track title
                Item {
                    id: mTitleBox
                    Layout.fillWidth: true
                    height: 22
                    clip: true
                    property real scrollX: 0
                    property real pauseT: 1.4
                    readonly property real tw: mTitleMeas.implicitWidth
                    readonly property bool overflow: tw > width + 2
                    readonly property bool rtl: /[\u0590-\u08FF]/.test(bridge.mediaTitle)

                    onOverflowChanged: { scrollX = 0; pauseT = 1.4; }
                    Connections {
                        target: bridge
                        function onStateChanged() { mTitleBox.scrollX = 0; mTitleBox.pauseT = 1.4; }
                    }
                    FrameAnimation {
                        running: mTitleBox.overflow && bridge.mediaPlaying && bridge.expanded && bridge.activeTab === "media"
                        onTriggered: {
                            if (mTitleBox.pauseT > 0) { mTitleBox.pauseT -= frameTime; return; }
                            mTitleBox.scrollX += frameTime * 28.0;
                            if (mTitleBox.scrollX >= mTitleBox.tw + 38.0) {
                                mTitleBox.scrollX = 0;
                                mTitleBox.pauseT = 1.4;
                            }
                        }
                    }
                    Text {
                        id: mTitleMeas
                        visible: false
                        text: bridge.mediaTitle
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 14
                        font.weight: Font.Bold
                    }
                    Text {
                        visible: !mTitleBox.overflow
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        horizontalAlignment: mTitleBox.rtl ? Text.AlignRight : Text.AlignLeft
                        text: bridge.mediaTitle
                        color: "#F8F8FD"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 14
                        font.weight: Font.Bold
                    }
                    Item {
                        visible: mTitleBox.overflow
                        anchors.fill: parent
                        Text {
                            y: (parent.height - height) / 2
                            x: -mTitleBox.scrollX
                            text: bridge.mediaTitle
                            color: "#F8F8FD"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 14
                            font.weight: Font.Bold
                        }
                        Text {
                            y: (parent.height - height) / 2
                            x: (mTitleBox.tw + 38.0) - mTitleBox.scrollX
                            text: bridge.mediaTitle
                            color: "#F8F8FD"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 14
                            font.weight: Font.Bold
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: bridge.mediaArtist
                    color: "#A0A2B6"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    horizontalAlignment: /[\u0590-\u08FF]/.test(bridge.mediaArtist) ? Text.AlignRight : Text.AlignLeft
                }
            }
        }

        // Interactive Seek Bar + Timestamps
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1

            CapsuleSlider {
                id: seekSlider
                Layout.fillWidth: true
                enabledControl: bridge.canSeek
                holdMs: 650
                value: bridge.mediaDur > 0.5 ? (bridge.mediaPos / bridge.mediaDur) : 0.0
                fillColor: bridge.accentColor
                baseHeight: 4
                activeHeight: 7
                showThumbOnHover: true
                onFinished: function(frac) {
                    if (bridge.canSeek && bridge.mediaDur > 0.5)
                        bridge.mediaSeek(frac * bridge.mediaDur);
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Text {
                    text: bridge.mediaPosText
                    color: "#7E8096"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 10
                }
                Item { Layout.fillWidth: true }
                Text {
                    text: bridge.mediaDurText
                    color: "#7E8096"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 10
                }
            }
        }

        // Transport Controls + Master Volume
        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Rectangle {
                width: 32; height: 32; radius: 16
                opacity: bridge.mediaActive ? 1.0 : 0.40
                color: prevMa.containsMouse ? "#22FFFFFF" : "transparent"
                scale: prevMa.pressed ? 0.90 : 1.0
                Behavior on scale { SpringAnimation { spring: 28; damping: 0.68 } }
                VectorIcon { anchors.centerIn: parent; glyph: "prev"; iconSize: 16; color: "#F2F2FA" }
                MouseArea {
                    id: prevMa
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: bridge.mediaActive
                    cursorShape: bridge.mediaActive ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: bridge.mediaPrev()
                }
            }

            Rectangle {
                width: 38; height: 38; radius: 19
                opacity: bridge.mediaActive ? 1.0 : 0.45
                color: playMa.containsMouse ? "#32FFFFFF" : "#1CFFFFFF"
                border.color: "#28FFFFFF"; border.width: 1
                scale: playMa.pressed ? 0.90 : 1.0
                Behavior on scale { SpringAnimation { spring: 28; damping: 0.68 } }
                VectorIcon {
                    anchors.centerIn: parent
                    glyph: bridge.mediaPlaying ? "pause" : "play"
                    iconSize: 18
                    color: "#FFFFFF"
                }
                MouseArea {
                    id: playMa
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: bridge.mediaActive
                    cursorShape: bridge.mediaActive ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: bridge.mediaToggle()
                }
            }

            Rectangle {
                width: 32; height: 32; radius: 16
                opacity: bridge.mediaActive ? 1.0 : 0.40
                color: nextMa.containsMouse ? "#22FFFFFF" : "transparent"
                scale: nextMa.pressed ? 0.90 : 1.0
                Behavior on scale { SpringAnimation { spring: 28; damping: 0.68 } }
                VectorIcon { anchors.centerIn: parent; glyph: "next"; iconSize: 16; color: "#F2F2FA" }
                MouseArea {
                    id: nextMa
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: bridge.mediaActive
                    cursorShape: bridge.mediaActive ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: bridge.mediaNext()
                }
            }

            Item { width: 8 }

            Rectangle {
                width: 26; height: 26; radius: 13
                color: muteMa.containsMouse ? "#22FFFFFF" : "transparent"
                VectorIcon {
                    anchors.centerIn: parent
                    glyph: bridge.masterMuted ? "muted" : "speaker"
                    iconSize: 15
                    color: bridge.masterMuted ? "#FF453A" : "#B4B6C8"
                }
                MouseArea {
                    id: muteMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: bridge.toggleMute()
                }
            }

            CapsuleSlider {
                id: volSlider
                Layout.fillWidth: true
                value: bridge.masterMuted ? 0.0 : bridge.masterVolume
                fillColor: bridge.masterMuted ? "#FF453A" : "#E8E8F4"
                baseHeight: 5
                activeHeight: 8
                showThumbOnHover: true
                onMoved: function(v) { bridge.setVolume(v); }
            }

            Text {
                Layout.preferredWidth: 36
                horizontalAlignment: Text.AlignRight
                text: (bridge.masterMuted && !volSlider.pressed) ? "Mute" : Math.round(volSlider.shownValue * 100) + "%"
                color: (bridge.masterMuted && !volSlider.pressed) ? "#FF453A" : "#B8BACB"
                font.family: "Cascadia Mono"
                font.pixelSize: 11
                font.weight: Font.DemiBold
            }
        }
    }
}
