import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 6

        Text {
            text: bridge.tr("notifications", bridge.language)
            color: "#EAEAF5"
            font.family: "Segoe UI Variable Text"
            font.pixelSize: 12
            font.weight: Font.Bold
        }

        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 5
            model: bridge.notifications
            ScrollBar.vertical: CapsuleScrollBar { id: alertsSb }

            Text {
                anchors.centerIn: parent
                visible: parent.count === 0
                text: bridge.tr("no_notifs", bridge.language)
                color: "#7E8096"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
            }

            delegate: Rectangle {
                required property var modelData
                width: Math.max(120, ListView.view.width - 10)
                height: bodyTxt.visible ? 46 : 32
                radius: 10
                color: "#11FFFFFF"
                border.color: "#1CFFFFFF"
                border.width: 1

                readonly property bool rtl: /[\u0590-\u08FF]/.test((modelData.title || "") + (modelData.body || ""))

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 7
                    spacing: 6

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Text {
                            Layout.fillWidth: true
                            text: (modelData.title && modelData.title !== modelData.app)
                                  ? (modelData.app + " — " + modelData.title)
                                  : (modelData.title || modelData.app)
                            color: "#F4F4FA"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 11
                            font.weight: Font.Bold
                            elide: Text.ElideRight
                            horizontalAlignment: rtl ? Text.AlignRight : Text.AlignLeft
                        }
                        Text {
                            id: bodyTxt
                            visible: (modelData.body || "") !== ""
                            Layout.fillWidth: true
                            text: modelData.body || ""
                            color: "#A4A6B8"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 10
                            elide: Text.ElideRight
                            horizontalAlignment: rtl ? Text.AlignRight : Text.AlignLeft
                        }
                    }

                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: disMa.containsMouse ? "#28FFFFFF" : "transparent"
                        VectorIcon { anchors.centerIn: parent; glyph: "close"; iconSize: 10; color: "#A2A4B6" }
                        MouseArea {
                            id: disMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: bridge.dismissNotification(modelData.id)
                        }
                    }
                }
            }
        }
    }
}
