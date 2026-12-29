import QtQuick

/// The three profiles for the ratings of waystones.
Row {
    id: profiles
    required property real u
    property int value: 0
    signal edited(int value)
    spacing: 3 * u

    Repeater {
        model: ["I", "II", "III"]
        Rectangle {
            id: entry
            required property string modelData
            required property int index
            readonly property bool isChosen: profiles.value === index
            implicitWidth: 26 * profiles.u
            implicitHeight: 22 * profiles.u
            color: isChosen ? Theme.chosen : over.hovered ? Theme.pointed : "transparent"
            border { width: 1; color: isChosen ? Theme.gold : Theme.edge }
            Accessible.role: Accessible.RadioButton
            Accessible.name: Texts.t("map_profile") + " " + modelData
            Accessible.checked: isChosen
            HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: if (!entry.isChosen) profiles.edited(entry.index) }
            Hint { visible: over.hovered; text: Texts.t("map_profile_hint") }
            Caption { anchors.centerIn: parent; text: entry.modelData; size: 13; color: entry.isChosen ? Theme.bright : Theme.dim }
        }
    }
}
