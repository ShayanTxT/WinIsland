import QtQuick
import QtQuick.Layouts

Item {
    id: root

    ColumnLayout {
        anchors.fill: parent
        spacing: 7

        // Top row: Style Segmented Pill + Monitor + Language
        RowLayout {
            Layout.fillWidth: true
            spacing: 6

            Rectangle {
                implicitHeight: 26; radius: 13
                implicitWidth: styleRow.implicitWidth + 6
                color: "#14FFFFFF"
                border.color: "#20FFFFFF"; border.width: 1

                Row {
                    id: styleRow
                    anchors.centerIn: parent
                    spacing: 2

                    Repeater {
                        model: ["pill", "notch"]
                        delegate: Rectangle {
                            required property string modelData
                            height: 20; radius: 10
                            width: stLbl.implicitWidth + 16
                            color: bridge.styleMode === modelData ? "#7C5CFF" : "transparent"
                            Behavior on color { ColorAnimation { duration: 140 } }
                            Text {
                                id: stLbl
                                anchors.centerIn: parent
                                text: bridge.tr(modelData === "pill" ? "style_pill" : "style_notch", bridge.language)
                                color: bridge.styleMode === modelData ? "#FFFFFF" : "#A6A8BA"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.setStyleMode(modelData)
                            }
                        }
                    }
                }
            }

            Rectangle {
                visible: bridge.monitorCount > 1
                implicitHeight: 26; radius: 13
                implicitWidth: monTxt.implicitWidth + 16
                color: monMa.containsMouse ? "#26FFFFFF" : "#14FFFFFF"
                border.color: "#20FFFFFF"; border.width: 1
                Text {
                    id: monTxt
                    anchors.centerIn: parent
                    text: "Display " + (bridge.monitorIndex + 1)
                    color: "#EAEAF5"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }
                MouseArea { id: monMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bridge.cycleMonitor() }
            }

            Item { Layout.fillWidth: true }

            Rectangle {
                implicitHeight: 26; radius: 13
                implicitWidth: langTxt.implicitWidth + 18
                color: langMa.containsMouse ? "#26FFFFFF" : "#14FFFFFF"
                border.color: "#20FFFFFF"; border.width: 1
                Text {
                    id: langTxt
                    anchors.centerIn: parent
                    text: bridge.language === "en" ? "فارسی" : "English"
                    color: "#EAEAF5"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }
                MouseArea {
                    id: langMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: bridge.setLanguage(bridge.language === "en" ? "fa" : "en")
                }
            }
        }

        // Sliders row: Scale / Top Gap / Offset X (apply geometry on release so window never jumps mid-drag!)
        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    text: bridge.tr("scale", bridge.language) + ": " + Math.round((0.85 + scaleSlider.shownValue * 0.40) * 100) + "%"
                    color: "#B4B6C8"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                }
                CapsuleSlider {
                    id: scaleSlider
                    Layout.fillWidth: true
                    value: (bridge.uiScale - 0.85) / 0.40
                    fillColor: "#7C5CFF"
                    baseHeight: 4; activeHeight: 7; showThumbOnHover: true
                    onFinished: function(v) { bridge.setSetting("ui_scale", 0.85 + v * 0.40); }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                opacity: bridge.styleMode === "notch" ? 0.42 : 1.0
                Text {
                    text: bridge.tr("top_margin", bridge.language) + ": " + Math.round(2 + gapSlider.shownValue * 26) + "px"
                    color: "#B4B6C8"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                }
                CapsuleSlider {
                    id: gapSlider
                    Layout.fillWidth: true
                    enabledControl: bridge.styleMode !== "notch"
                    value: (bridge.topMargin - 2) / 26.0
                    fillColor: "#7C5CFF"
                    baseHeight: 4; activeHeight: 7; showThumbOnHover: true
                    onFinished: function(v) { bridge.setSetting("top_margin", Math.round(2 + v * 26)); }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    readonly property int previewOff: Math.round(-320 + offSlider.shownValue * 640)
                    text: bridge.tr("h_offset", bridge.language) + ": " + (previewOff >= 0 ? "+" : "") + previewOff + "px"
                    color: "#B4B6C8"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                }
                CapsuleSlider {
                    id: offSlider
                    Layout.fillWidth: true
                    value: (bridge.horizontalOffset + 320) / 640.0
                    fillColor: "#7C5CFF"
                    baseHeight: 4; activeHeight: 7; showThumbOnHover: true
                    onFinished: function(v) { bridge.setSetting("horizontal_offset", Math.round(-320 + v * 640)); }
                }
            }
        }

        // Apple PillSwitches 2x4 Grid
        GridLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            columns: 2
            rowSpacing: 4
            columnSpacing: 12

            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("fullscreen_hide", bridge.language)
                checked: bridge.autoHideFullscreen
                onToggled: function(v) { bridge.setSetting("auto_hide_fullscreen", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("show_osd", bridge.language).replace("&&", "&")
                checked: bridge.showOsd
                onToggled: function(v) { bridge.setSetting("show_volume_osd", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("show_notifs", bridge.language)
                checked: bridge.showNotifications
                onToggled: function(v) { bridge.setSetting("show_notifications", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("ambient_glow", bridge.language)
                checked: bridge.ambientGlow
                onToggled: function(v) { bridge.setSetting("ambient_glow", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("hover_controls", bridge.language)
                checked: bridge.hoverControls
                onToggled: function(v) { bridge.setSetting("hover_controls", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("hover_expand", bridge.language)
                checked: bridge.hoverAutoExpand
                onToggled: function(v) { bridge.setSetting("hover_auto_expand", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("privacy_osd", bridge.language).replace("&&", "&")
                checked: bridge.showPrivacyOsd
                onToggled: function(v) { bridge.setSetting("show_privacy_osd", v); }
            }
            PillSwitch {
                Layout.fillWidth: true
                label: bridge.tr("autostart", bridge.language)
                checked: bridge.startWithWindows
                activeColor: "#30D158"
                onToggled: function(v) { bridge.setSetting("start_with_windows", v); }
            }
        }
    }
}
