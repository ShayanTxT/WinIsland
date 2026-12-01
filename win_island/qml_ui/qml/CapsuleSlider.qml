import QtQuick

Item {
    id: root
    property real value: 0.5        // Bound from model/bridge; never overwritten internally!
    property real _dragValue: 0.5
    property bool _holdDrag: false
    property int holdMs: 220
    readonly property real shownValue: (ma.pressed || _holdDrag) ? _dragValue : Math.max(0.0, Math.min(1.0, value))

    property bool enabledControl: true
    property color fillColor: "#FFFFFF"
    property color trackColor: "#28FFFFFF"
    property real baseHeight: 5
    property real activeHeight: 8
    property bool showThumbOnHover: false
    readonly property bool pressed: ma.pressed
    readonly property bool hovered: ma.containsMouse

    signal moved(real newValue)
    signal finished(real newValue)

    implicitHeight: 20
    implicitWidth: 160

    Timer {
        id: holdTimer
        interval: root.holdMs
        onTriggered: root._holdDrag = false
    }

    onValueChanged: {
        if (!ma.pressed && _holdDrag && Math.abs(value - _dragValue) < 0.025) {
            _holdDrag = false;
            holdTimer.stop();
        }
    }

    function _updateFromX(mx) {
        var frac = Math.max(0.0, Math.min(1.0, mx / Math.max(1.0, width)));
        _dragValue = frac;
        moved(frac);
    }

    Rectangle {
        id: track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        height: (ma.containsMouse || ma.pressed) && root.enabledControl ? root.activeHeight : root.baseHeight
        radius: height / 2
        color: root.trackColor
        clip: true

        Behavior on height {
            NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
        }

        Rectangle {
            id: fill
            height: parent.height
            width: Math.max(height * 0.5, Math.min(parent.width, parent.width * root.shownValue))
            radius: height / 2
            color: root.enabledControl ? root.fillColor : "#44FFFFFF"

            Behavior on width {
                enabled: !ma.pressed
                NumberAnimation { duration: 75; easing.type: Easing.OutCubic }
            }
        }
    }

    Rectangle {
        visible: root.showThumbOnHover && root.enabledControl
        width: 11
        height: 11
        radius: 5.5
        color: "#FFFFFF"
        anchors.verticalCenter: parent.verticalCenter
        x: Math.max(0, Math.min(parent.width - width, parent.width * root.shownValue - width / 2))
        opacity: (ma.containsMouse || ma.pressed) ? 1.0 : 0.0
        scale: ma.pressed ? 1.15 : 1.0
        Behavior on opacity { NumberAnimation { duration: 120 } }
        Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
    }

    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        preventStealing: true
        enabled: root.enabledControl
        cursorShape: root.enabledControl ? Qt.PointingHandCursor : Qt.ArrowCursor
        onPressed: function(mouse) {
            root._holdDrag = false;
            holdTimer.stop();
            root._updateFromX(mouse.x);
        }
        onPositionChanged: function(mouse) { if (pressed) root._updateFromX(mouse.x); }
        onReleased: function(mouse) {
            root._updateFromX(mouse.x);
            root._holdDrag = true;
            holdTimer.restart();
            root.finished(root._dragValue);
        }
        onCanceled: {
            root._holdDrag = false;
            holdTimer.stop();
        }
    }
}
