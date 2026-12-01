import QtQuick

Item {
    id: root
    property bool checked: false
    property string label: ""
    property color activeColor: "#7C5CFF"
    signal toggled(bool value)

    implicitHeight: 24
    implicitWidth: 180

    Row {
        anchors.fill: parent
        spacing: 8

        Item {
            width: 36
            height: 20
            anchors.verticalCenter: parent.verticalCenter

            Rectangle {
                anchors.fill: parent
                radius: 10
                color: root.checked ? root.activeColor : "#2AFFFFFF"
                border.color: root.checked ? "#44FFFFFF" : "#22FFFFFF"
                border.width: 1

                Behavior on color { ColorAnimation { duration: 150 } }

                Rectangle {
                    width: 14
                    height: 14
                    radius: 7
                    y: 3
                    x: root.checked ? parent.width - width - 3 : 3
                    color: "#FFFFFF"

                    Behavior on x {
                        SpringAnimation { spring: 24.0; damping: 0.65; epsilon: 0.2 }
                    }
                }
            }
        }

        Text {
            anchors.verticalCenter: parent.verticalCenter
            text: root.label
            color: root.checked ? "#F0F0FA" : "#A6A8BA"
            font.family: "Segoe UI Variable Text"
            font.pixelSize: 11
            font.weight: Font.Medium
            elide: Text.ElideRight
            width: Math.max(40, root.width - 44)
        }
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: root.toggled(!root.checked)
    }
}
