import QtQuick
import QtQuick.Effects

Item {
    id: root
    property string glyph: "note"
    property color color: "#F5F5FC"
    property int iconSize: 16

    implicitWidth: iconSize
    implicitHeight: iconSize

    Image {
        id: img
        anchors.centerIn: parent
        width: root.iconSize
        height: root.iconSize
        source: "image://island/glyph/" + root.glyph
        sourceSize: Qt.size(root.iconSize * 2, root.iconSize * 2)
        smooth: true
        visible: false
    }

    MultiEffect {
        anchors.fill: img
        source: img
        colorization: 1.0
        colorizationColor: root.color
    }
}
