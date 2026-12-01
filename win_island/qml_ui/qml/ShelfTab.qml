import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 7

        RowLayout {
            Layout.fillWidth: true
            spacing: 5

            Text {
                Layout.fillWidth: true
                text: bridge.tr("drop_hint", bridge.language)
                color: "#C8CADC"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 11
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            // + Add button
            Rectangle {
                implicitWidth: 26; implicitHeight: 24; radius: 12
                color: addMa.containsMouse ? "#FF52CCFF" : "#D938BDF8"
                Text { anchors.centerIn: parent; text: "+"; color: "#FFFFFF"; font.pixelSize: 14; font.weight: Font.Bold }
                MouseArea { id: addMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.browseAddShelfFiles() }
            }

            // Drag All button
            Rectangle {
                visible: bridge.shelfCount > 0
                implicitHeight: 24; radius: 12
                implicitWidth: dragAllTxt.implicitWidth + 16
                color: dragAllMa.containsMouse ? "#FF52CCFF" : "#D938BDF8"
                Text {
                    id: dragAllTxt
                    anchors.centerIn: parent
                    text: bridge.tr("drag_all", bridge.language) + " (" + bridge.shelfCount + ")"
                    color: "#FFFFFF"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.Bold
                }
                MouseArea {
                    id: dragAllMa
                    anchors.fill: parent
                    hoverEnabled: true
                    preventStealing: true
                    cursorShape: Qt.OpenHandCursor
                    onPressed: bridge.startAllFilesDrag()
                }
            }

            // Zip button
            Rectangle {
                visible: bridge.shelfCount > 0
                implicitHeight: 24; radius: 12
                implicitWidth: zipTxt.implicitWidth + 16
                color: zipMa.containsMouse ? "#28FFFFFF" : "#15FFFFFF"
                border.color: "#22FFFFFF"; border.width: 1
                Text { id: zipTxt; anchors.centerIn: parent; text: bridge.tr("zip_all", bridge.language); color: "#EFEFF8"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                MouseArea { id: zipMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.zipShelfFiles() }
            }

            // Copy paths
            Rectangle {
                implicitHeight: 24; radius: 12
                implicitWidth: cpTxt.implicitWidth + 16
                color: cpMa.containsMouse ? "#28FFFFFF" : "#15FFFFFF"
                border.color: "#22FFFFFF"; border.width: 1
                Text { id: cpTxt; anchors.centerIn: parent; text: bridge.tr("copy_paths", bridge.language); color: "#EFEFF8"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                MouseArea { id: cpMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.copyShelfPaths() }
            }

            // Clear
            Rectangle {
                implicitHeight: 24; radius: 12
                implicitWidth: clrTxt.implicitWidth + 16
                color: clrMa.containsMouse ? "#28FFFFFF" : "#15FFFFFF"
                border.color: "#22FFFFFF"; border.width: 1
                Text { id: clrTxt; anchors.centerIn: parent; text: bridge.tr("clear_all", bridge.language); color: "#EFEFF8"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                MouseArea { id: clrMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.clearShelf() }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: 13
            color: "#0DFFFFFF"
            border.color: "#24FFFFFF"
            border.width: 1
            clip: true

            Text {
                anchors.centerIn: parent
                visible: bridge.shelfCount === 0
                text: bridge.tr("drop_sub", bridge.language)
                color: "#7E8096"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 12
            }

            ListView {
                id: shelfList
                anchors.fill: parent
                anchors.margins: 8
                orientation: ListView.Horizontal
                spacing: 8
                clip: true
                model: bridge.shelfItems
                ScrollBar.horizontal: CapsuleScrollBar { id: shelfSb }

                WheelHandler {
                    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                    onWheel: function(ev) {
                        var maxX = Math.max(0, shelfList.contentWidth - shelfList.width);
                        var delta = Math.abs(ev.angleDelta.y) > Math.abs(ev.angleDelta.x) ? ev.angleDelta.y : ev.angleDelta.x;
                        shelfList.contentX = Math.max(0, Math.min(maxX, shelfList.contentX - delta * 0.55));
                    }
                }

                delegate: Rectangle {
                    required property var modelData
                    width: 104
                    height: Math.max(60, ListView.view.height - 10)
                    radius: 11
                    color: cardMa.containsMouse ? "#1EFFFFFF" : "#12FFFFFF"
                    border.color: cardMa.containsMouse ? "#38FFFFFF" : "#20FFFFFF"
                    border.width: 1

                    MouseArea {
                        id: cardMa
                        anchors.fill: parent
                        hoverEnabled: true
                        preventStealing: true
                        cursorShape: Qt.OpenHandCursor
                        property point pressPt: Qt.point(0, 0)
                        onPressed: function(mouse) { pressPt = Qt.point(mouse.x, mouse.y); }
                        onPositionChanged: function(mouse) {
                            if (pressed && (Math.abs(mouse.x - pressPt.x) + Math.abs(mouse.y - pressPt.y) > 8)) {
                                pressPt = Qt.point(99999, 99999);
                                bridge.startFileDrag(modelData.path);
                            }
                        }
                    }

                    // Remove button
                    Rectangle {
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.margins: 5
                        width: 18; height: 18; radius: 9
                        color: rmMa.containsMouse ? "#30FFFFFF" : "transparent"
                        z: 2
                        VectorIcon { anchors.centerIn: parent; glyph: "close"; iconSize: 10; color: "#C2C4D4" }
                        MouseArea {
                            id: rmMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: bridge.removeShelfFile(modelData.path)
                        }
                    }

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 7
                        spacing: 3

                        Rectangle {
                            width: 34; height: 34; radius: 8
                            color: "transparent"
                            clip: true
                            Image {
                                anchors.fill: parent
                                source: modelData.thumbUrl
                                fillMode: Image.PreserveAspectCrop
                                smooth: true
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.name
                            color: "#F2F2FA"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.size
                            color: "#8E90A4"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 10
                        }
                    }
                }
            }
        }
    }
}
