import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: root
    property bool justCopied: false

    Timer {
        id: copiedReset
        interval: 1400
        onTriggered: root.justCopied = false
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Text {
                text: bridge.tr("tab_clip", bridge.language)
                color: "#EAEAF5"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
                font.weight: Font.Bold
            }
            Item { Layout.fillWidth: true }
            Text {
                visible: root.justCopied
                text: bridge.tr("copied", bridge.language) + " ✓"
                color: "#30D158"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 11
                font.weight: Font.Bold
            }
            Rectangle {
                implicitHeight: 22; radius: 11
                implicitWidth: clrLbl.implicitWidth + 16
                color: clrMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                border.color: "#22FFFFFF"; border.width: 1
                Text { id: clrLbl; anchors.centerIn: parent; text: bridge.tr("clear_all", bridge.language); color: "#EFEFF8"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                MouseArea { id: clrMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.clearUnpinnedClips() }
            }
        }

        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 5
            model: bridge.clipboardItems
            ScrollBar.vertical: CapsuleScrollBar { id: clipSb }

            Text {
                anchors.centerIn: parent
                visible: parent.count === 0
                text: bridge.tr("no_clipboard", bridge.language)
                color: "#7E8096"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
            }

            delegate: Rectangle {
                required property var modelData
                width: Math.max(120, ListView.view.width - 10)
                height: 35
                radius: 10
                color: rowMa.containsMouse ? "#18FFFFFF" : "#11FFFFFF"
                border.color: "#1CFFFFFF"
                border.width: 1

                MouseArea {
                    id: rowMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        bridge.copyClipItem(modelData.id);
                        root.justCopied = true;
                        copiedReset.restart();
                    }
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 7
                    anchors.rightMargin: 7
                    spacing: 6

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: pinMa.containsMouse ? "#26FFFFFF" : "transparent"
                        VectorIcon {
                            anchors.centerIn: parent
                            glyph: "pin"
                            iconSize: 12
                            color: modelData.pinned ? "#FF9F0A" : "#6E7084"
                        }
                        MouseArea {
                            id: pinMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: bridge.pinClipItem(modelData.id)
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        text: modelData.text
                        color: "#F0F0FA"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        horizontalAlignment: /[\u0590-\u08FF]/.test(modelData.text) ? Text.AlignRight : Text.AlignLeft
                    }

                    Text {
                        text: modelData.time
                        color: "#76788C"
                        font.family: "Cascadia Mono"
                        font.pixelSize: 10
                    }

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: cpyMa.containsMouse ? "#26FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: "copy"; iconSize: 12; color: "#38BDF8" }
                        MouseArea {
                            id: cpyMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                bridge.copyClipItem(modelData.id);
                                root.justCopied = true;
                                copiedReset.restart();
                            }
                        }
                    }

                    Rectangle {
                        width: 20; height: 20; radius: 10
                        color: delMa.containsMouse ? "#26FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: "close"; iconSize: 10; color: "#A2A4B6" }
                        MouseArea {
                            id: delMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: bridge.deleteClipItem(modelData.id)
                        }
                    }
                }
            }
        }
    }
}
