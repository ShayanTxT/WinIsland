import QtQuick
import QtQuick.Layouts

Item {
    id: root

    component StatCard: Rectangle {
        property string title: ""
        property string valueText: "0%"
        property string subText: ""
        property real ratio: 0.0
        property color barColor: "#38BDF8"

        Layout.fillWidth: true
        height: 54
        radius: 12
        color: "#11FFFFFF"
        border.color: "#1DFFFFFF"
        border.width: 1

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 10
            spacing: 4

            RowLayout {
                Layout.fillWidth: true
                Text {
                    text: title
                    color: "#9EA0B4"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }
                Item { Layout.fillWidth: true }
                Text {
                    text: valueText
                    color: "#F6F6FC"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 12
                    font.weight: Font.Bold
                }
            }

            Rectangle {
                Layout.fillWidth: true
                height: 5
                radius: 2.5
                color: "#24FFFFFF"
                clip: true
                Rectangle {
                    height: parent.height
                    radius: 2.5
                    width: parent.width * Math.max(0.0, Math.min(1.0, ratio))
                    color: barColor
                    Behavior on width { NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
                }
            }

            Text {
                visible: subText !== ""
                text: subText
                color: "#787A8E"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 10
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 8

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            rowSpacing: 8
            columnSpacing: 8

            StatCard {
                title: bridge.tr("cpu", bridge.language)
                valueText: Math.round(bridge.cpuPct) + "%"
                ratio: bridge.cpuPct / 100.0
                barColor: "#38BDF8"
            }

            StatCard {
                title: bridge.tr("ram", bridge.language)
                valueText: Math.round(bridge.ramPct) + "%"
                subText: bridge.ramSub
                ratio: bridge.ramPct / 100.0
                barColor: "#A855F7"
            }

            StatCard {
                title: bridge.gpuLabel
                valueText: bridge.gpuText
                subText: bridge.gpuSub
                ratio: bridge.gpuPct / 100.0
                barColor: "#30D158"
            }

            StatCard {
                title: bridge.tr("net", bridge.language)
                valueText: bridge.netDownText
                subText: bridge.netUpText
                ratio: bridge.netRatio
                barColor: "#FF9F0A"
            }
        }

        Item { Layout.fillHeight: true }

        Rectangle {
            Layout.fillWidth: true
            height: 28
            radius: 10
            color: "#0FFFFFFF"
            border.color: "#18FFFFFF"
            border.width: 1

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 6
                VectorIcon { glyph: bridge.masterMuted ? "muted" : "speaker"; iconSize: 13; color: "#9EA0B4" }
                Text {
                    Layout.fillWidth: true
                    text: (bridge.language === "fa" ? "خروجی صدا: " : "Audio Output: ") + bridge.audioDeviceName
                    color: "#B8BACB"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    elide: Text.ElideRight
                }
            }
        }
    }
}
