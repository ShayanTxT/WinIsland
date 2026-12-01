import QtQuick
import QtQuick.Layouts

Item {
    id: root

    readonly property var tabs: [
        { id: "media", glyph: "note", key: "tab_media" },
        { id: "mixer", glyph: "mixer", key: "tab_mixer" },
        { id: "timer", glyph: "timer", key: "tab_timer" },
        { id: "shelf", glyph: "folder", key: "tab_shelf" },
        { id: "clip", glyph: "clipboard", key: "tab_clip" },
        { id: "system", glyph: "system", key: "tab_system" },
        { id: "alerts", glyph: "bell", key: "tab_alerts" },
        { id: "settings", glyph: "settings", key: "tab_settings" }
    ]

    readonly property var tabIds: ["media", "mixer", "timer", "shelf", "clip", "system", "alerts", "settings"]

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 12
        anchors.bottomMargin: 13
        spacing: 10

        // Top Bar: Date + Privacy Pill + Segmented Icon-Pill Navigation + Close
        RowLayout {
            Layout.fillWidth: true
            spacing: 6

            Text {
                text: bridge.headerDateText
                color: "#B8BACB"
                font.family: "Segoe UI Variable Text"
                font.pixelSize: 11
                font.weight: Font.DemiBold
            }

            Rectangle {
                visible: bridge.micActive || bridge.camActive
                implicitHeight: 18; radius: 9
                implicitWidth: Math.min(110, privLbl.implicitWidth + 14)
                Layout.maximumWidth: 110
                clip: true
                color: bridge.camActive ? "#2630D158" : "#26FF9500"
                Text {
                    id: privLbl
                    anchors.centerIn: parent
                    width: Math.min(implicitWidth, parent.width - 10)
                    horizontalAlignment: Text.AlignHCenter
                    text: bridge.privacyText
                    color: bridge.camActive ? "#30D158" : "#FF9500"
                    font.family: "Segoe UI Variable Text"
                    font.pixelSize: 10
                    font.weight: Font.Bold
                    elide: Text.ElideRight
                }
            }

            Item { Layout.fillWidth: true }

            // Icon-pill navigation container
            Rectangle {
                implicitHeight: 30
                radius: 15
                implicitWidth: navRow.implicitWidth + 6
                color: "#11FFFFFF"
                border.color: "#1EFFFFFF"
                border.width: 1

                Row {
                    id: navRow
                    anchors.centerIn: parent
                    spacing: 2

                    Repeater {
                        model: root.tabs
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool isActive: bridge.activeTab === modelData.id
                            readonly property int badgeCount: modelData.id === "shelf"
                                ? bridge.shelfCount
                                : (modelData.id === "alerts" ? bridge.notifCount : 0)

                            height: 24
                            radius: 12
                            width: isActive ? Math.max(58, Math.min(108, 26 + tabMeas.implicitWidth + 12)) : 25
                            color: isActive ? "#26FFFFFF" : (tabMa.containsMouse ? "#14FFFFFF" : "transparent")
                            border.color: isActive ? "#30FFFFFF" : "transparent"
                            border.width: 1

                            Behavior on width { NumberAnimation { duration: 210; easing.type: Easing.OutCubic } }
                            Behavior on color { ColorAnimation { duration: 120 } }

                            Text {
                                id: tabMeas
                                visible: false
                                text: bridge.tr(modelData.key, bridge.language)
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.Bold
                            }

                            VectorIcon {
                                x: isActive ? 7 : (parent.width - width) / 2
                                anchors.verticalCenter: parent.verticalCenter
                                glyph: modelData.glyph
                                iconSize: 14
                                color: isActive ? "#FFFFFF" : (tabMa.containsMouse ? "#E4E6F4" : "#9698AC")
                            }

                            Text {
                                id: tabTxt
                                visible: isActive
                                anchors.verticalCenter: parent.verticalCenter
                                x: 25
                                width: Math.max(10, parent.width - 31)
                                text: tabMeas.text
                                color: "#FFFFFF"
                                font.family: "Segoe UI Variable Text"
                                font.pixelSize: 11
                                font.weight: Font.Bold
                                elide: Text.ElideRight
                            }

                            Rectangle {
                                visible: !isActive && badgeCount > 0
                                width: 5; height: 5; radius: 2.5
                                anchors.top: parent.top
                                anchors.right: parent.right
                                anchors.margins: 3
                                color: modelData.id === "shelf" ? "#38BDF8" : "#FF453A"
                            }

                            MouseArea {
                                id: tabMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: bridge.selectTab(modelData.id)
                            }
                        }
                    }
                }
            }

            Rectangle {
                width: 26; height: 26; radius: 13
                color: closeMa.containsMouse ? "#24FFFFFF" : "transparent"
                VectorIcon { anchors.centerIn: parent; glyph: "close"; iconSize: 12; color: "#A8AAB8" }
                MouseArea {
                    id: closeMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: bridge.collapse()
                }
            }
        }

        // Stacked Content Pages
        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: Math.max(0, root.tabIds.indexOf(bridge.activeTab))

            MediaTab { }
            MixerTab { }
            FocusTab { }
            ShelfTab { }
            ClipboardTab { }
            SystemTab { }
            AlertsTab { }
            SettingsTab { }
        }
    }
}
