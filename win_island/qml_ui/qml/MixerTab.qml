import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Text {
                text: bridge.tr("tab_mixer", bridge.language)
                color: "#EAEAF5"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
                font.weight: Font.Bold
            }
            Item { Layout.fillWidth: true }
            Text {
                text: bridge.audioDeviceName
                color: "#9A9CAE"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 11
                elide: Text.ElideRight
                Layout.maximumWidth: 260
            }
        }

        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 5
            model: bridge.mixerModel
            ScrollBar.vertical: CapsuleScrollBar { id: mixerSb }

            Text {
                anchors.centerIn: parent
                visible: bridge.mixerCount === 0
                text: bridge.tr("no_audio_apps", bridge.language)
                color: "#7E8096"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
            }

            delegate: Rectangle {
                required property int pid
                required property string name
                required property real volume
                required property bool muted
                required property real peak

                width: Math.max(120, ListView.view.width - 10)
                height: 34
                radius: 10
                color: "#11FFFFFF"
                border.color: "#1CFFFFFF"
                border.width: 1
                clip: true

                // Real-time peak glow meter inside row
                Rectangle {
                    height: parent.height
                    width: parent.width * Math.min(1.0, peak)
                    color: Qt.rgba(0.49, 0.36, 1.0, 0.16)
                    Behavior on width { NumberAnimation { duration: 70 } }
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 10
                    spacing: 8

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: appMuteMa.containsMouse ? "#24FFFFFF" : "transparent"
                        VectorIcon {
                            anchors.centerIn: parent
                            glyph: muted ? "muted" : "speaker"
                            iconSize: 13
                            color: muted ? "#FF453A" : "#B0B2C4"
                        }
                        MouseArea {
                            id: appMuteMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: bridge.toggleAppMute(pid)
                        }
                    }

                    Text {
                        Layout.preferredWidth: 100
                        text: name
                        color: "#F0F0FA"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    CapsuleSlider {
                        id: appSlider
                        Layout.fillWidth: true
                        value: volume
                        fillColor: muted ? "#FF453A" : "#8A6EFF"
                        baseHeight: 5
                        activeHeight: 8
                        showThumbOnHover: true
                        onMoved: function(v) { bridge.setAppVolume(pid, v); }
                    }

                    Text {
                        Layout.preferredWidth: 34
                        horizontalAlignment: Text.AlignRight
                        text: (muted && !appSlider.pressed) ? "Mute" : Math.round(appSlider.shownValue * 100) + "%"
                        color: (muted && !appSlider.pressed) ? "#FF453A" : "#B4B6C8"
                        font.family: "Cascadia Mono"
                        font.pixelSize: 11
                        font.weight: Font.Bold
                    }
                }
            }
        }
    }
}
