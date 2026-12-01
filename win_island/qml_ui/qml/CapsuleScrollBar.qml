import QtQuick
import QtQuick.Controls

ScrollBar {
    id: root
    z: 20
    policy: ScrollBar.AlwaysOn
    enabled: size > 0.0 && size < 0.999
    minimumSize: 0.14
    hoverEnabled: true
    interactive: true
    padding: 1
    implicitWidth: orientation === Qt.Vertical ? 8 : 0
    implicitHeight: orientation === Qt.Horizontal ? 8 : 0

    contentItem: Rectangle {
        visible: root.size > 0.0 && root.size < 0.999
        radius: 3.5
        color: root.pressed ? "#AAFFFFFF" : (root.hovered ? "#78FFFFFF" : "#46FFFFFF")
        Behavior on color { ColorAnimation { duration: 110 } }
    }

    background: Rectangle {
        visible: root.size > 0.0 && root.size < 0.999
        radius: 3.5
        color: (root.hovered || root.pressed) ? "#18FFFFFF" : "transparent"
    }
}
