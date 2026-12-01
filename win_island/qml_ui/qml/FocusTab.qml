import QtQuick
import QtQuick.Layouts
import QtQuick.Shapes

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 14

            // Progress ring + Big clock + Mode segmented toggle
            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Item {
                    width: 56; height: 56
                    Shape {
                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer
                        ShapePath {
                            fillColor: "transparent"
                            strokeColor: "#28FFFFFF"
                            strokeWidth: 4.0
                            PathAngleArc { centerX: 28; centerY: 28; radiusX: 23; radiusY: 23; startAngle: 0; sweepAngle: 360 }
                        }
                        ShapePath {
                            fillColor: "transparent"
                            strokeColor: bridge.timerRunning ? "#FF9F0A" : "#7E8096"
                            strokeWidth: 4.0
                            capStyle: ShapePath.RoundCap
                            PathAngleArc {
                                centerX: 28; centerY: 28; radiusX: 23; radiusY: 23
                                startAngle: -90
                                sweepAngle: bridge.timerProgress * 360
                            }
                        }
                    }
                }

                ColumnLayout {
                    spacing: 3
                    Text {
                        text: bridge.timerText
                        color: "#F8F8FD"
                        font.family: "Cascadia Mono"
                        font.pixelSize: 25
                        font.weight: Font.Bold
                    }
                    Row {
                        spacing: 4
                        Rectangle {
                            height: 21; radius: 10.5
                            width: cdTxt.implicitWidth + 16
                            color: bridge.timerMode === "countdown" ? "#E0FF9F0A" : "#18FFFFFF"
                            Text {
                                id: cdTxt
                                anchors.centerIn: parent
                                text: bridge.language === "fa" ? "تایمر" : "Timer"
                                color: "#FFFFFF"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.timerSetMode("countdown")
                            }
                        }
                        Rectangle {
                            height: 21; radius: 10.5
                            width: swTxt.implicitWidth + 16
                            color: bridge.timerMode === "stopwatch" ? "#E0FF9F0A" : "#18FFFFFF"
                            Text {
                                id: swTxt
                                anchors.centerIn: parent
                                text: bridge.tr("stopwatch", bridge.language)
                                color: "#FFFFFF"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.timerSetMode("stopwatch")
                            }
                        }
                    }
                }
            }

            // Presets + Action pills
            ColumnLayout {
                spacing: 6
                Row {
                    spacing: 5
                    Repeater {
                        model: [5, 15, 25, 45]
                        delegate: Rectangle {
                            required property int modelData
                            width: 44; height: 25; radius: 12.5
                            color: preMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                            border.color: "#22FFFFFF"; border.width: 1
                            Text {
                                anchors.centerIn: parent
                                text: modelData + "m"
                                color: "#F2F2FA"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                id: preMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.timerPreset(modelData)
                            }
                        }
                    }
                }

                Row {
                    spacing: 5

                    Rectangle {
                        width: 38; height: 26; radius: 13
                        color: minusMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                        border.color: "#22FFFFFF"; border.width: 1
                        Text { anchors.centerIn: parent; text: "-1m"; color: "#FFFFFF"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                        MouseArea { id: minusMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.timerAdjust(-1) }
                    }

                    Rectangle {
                        width: 38; height: 26; radius: 13
                        color: plusMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                        border.color: "#22FFFFFF"; border.width: 1
                        Text { anchors.centerIn: parent; text: "+1m"; color: "#FFFFFF"; font.family: "Segoe UI Variable Text"; font.pixelSize: 11; font.weight: Font.DemiBold }
                        MouseArea { id: plusMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.timerAdjust(1) }
                    }

                    Rectangle {
                        width: 64; height: 26; radius: 13
                        color: startMa.containsMouse ? "#FFFFAD28" : "#E8FF9F0A"
                        border.color: "#44FFFFFF"; border.width: 1
                        Text {
                            anchors.centerIn: parent
                            text: bridge.timerRunning
                                ? bridge.tr("pause", bridge.language)
                                : (bridge.timerActive ? bridge.tr("resume", bridge.language) : bridge.tr("start", bridge.language))
                            color: "#FFFFFF"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                        }
                        MouseArea { id: startMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.timerToggle() }
                    }

                    Rectangle {
                        width: 48; height: 26; radius: 13
                        color: resetMa.containsMouse ? "#28FFFFFF" : "#14FFFFFF"
                        border.color: "#22FFFFFF"; border.width: 1
                        Text {
                            anchors.centerIn: parent
                            text: bridge.tr("reset", bridge.language)
                            color: "#FFFFFF"
                            font.family: "Segoe UI Variable Text"
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                        }
                        MouseArea { id: resetMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.timerReset() }
                    }
                }
            }
        }

        // Scratchpad + Live Math Calculator
        RowLayout {
            Layout.fillWidth: true
            spacing: 7

            Rectangle {
                Layout.fillWidth: true
                height: 34
                radius: 11
                color: "#12FFFFFF"
                border.color: noteField.activeFocus ? "#A0FF9F0A" : "#22FFFFFF"
                border.width: 1

                TextInput {
                    id: noteField
                    anchors.fill: parent
                    anchors.leftMargin: 11
                    anchors.rightMargin: 11
                    verticalAlignment: TextInput.AlignVCenter
                    horizontalAlignment: /[\u0590-\u08FF]/.test(text) ? TextInput.AlignRight : TextInput.AlignLeft
                    color: "#F4F4FA"
                    selectionColor: "#FF9F0A"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 12
                    clip: true
                    Component.onCompleted: text = bridge.quickNote
                    onTextEdited: bridge.setQuickNote(text)
                    onActiveFocusChanged: {
                        if (activeFocus) bridge.activateWindowFocus();
                    }

                    Connections {
                        target: bridge
                        function onTimerChanged() {
                            if (!noteField.activeFocus && noteField.text !== bridge.quickNote)
                                noteField.text = bridge.quickNote;
                        }
                    }

                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton
                        cursorShape: Qt.IBeamCursor
                        onPressed: function(mouse) {
                            bridge.activateWindowFocus();
                            noteField.forceActiveFocus();
                            mouse.accepted = false;
                        }
                    }

                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: !noteField.text
                        text: bridge.tr("quick_note", bridge.language)
                        color: "#76788C"
                        font.family: "Segoe UI Variable Text"
                        font.pixelSize: 11
                    }
                }
            }

            Rectangle {
                visible: bridge.calcResult !== ""
                height: 32; radius: 11
                width: Math.max(70, calcTxt.implicitWidth + 20)
                color: calcMa.containsMouse ? "#FFFFAD28" : "#E6FF9F0A"
                border.color: "#44FFFFFF"; border.width: 1
                Text {
                    id: calcTxt
                    anchors.centerIn: parent
                    text: bridge.calcResult
                    color: "#FFFFFF"
                    font.family: "Cascadia Mono"
                    font.pixelSize: 12
                    font.weight: Font.Bold
                }
                MouseArea {
                    id: calcMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: bridge.copyCalcResult()
                }
            }
        }
    }
}
