import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

/// The bosses of a guide one at a time: how to get there, the fight and what can drop.
RowLayout {
    id: view
    required property var host
    readonly property real u: host.u
    readonly property var guide: host.guide
    readonly property var steps: guide?.steps ?? []
    /// The one in whose arena the player is, or that the user chose.
    readonly property string chosen: picked || arena
    property string picked
    readonly property string arena: guide?.arena?.id ?? ""
    // A new fight comes first
    onArenaChanged: if (arena) picked = ""
    readonly property var boss: steps.find(s => s.id === chosen) ?? steps[0]
    property string part: "moves"
    spacing: 14 * u

    function nameOf(step: var): string { return step.boss || step.place || step.text; }

    Rows {
        Layout.preferredWidth: Math.min(172 * view.u, view.width * 0.38)
        Layout.maximumWidth: Layout.preferredWidth
        Layout.fillHeight: true
        model: view.steps
        delegate: Rectangle {
            id: entry
            required property var modelData
            readonly property bool isCurrent: modelData.id === view.boss?.id
            width: ListView.view.width - 6 * view.u
            height: Math.max(28 * view.u, label.implicitHeight + 8 * view.u)
            color: isCurrent ? Theme.chosen : over.hovered || activeFocus ? Theme.pointed : "transparent"
            activeFocusOnTab: true
            Accessible.role: Accessible.PageTab
            Accessible.name: label.text
            Keys.onSpacePressed: view.picked = modelData.id
            HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: view.picked = entry.modelData.id }
            Rectangle { visible: entry.isCurrent; width: 2 * view.u; height: parent.height; color: Theme.bright }
            Caption {
                id: label
                anchors { left: parent.left; right: mark.left; leftMargin: 10 * view.u; verticalCenter: parent.verticalCenter }
                text: view.nameOf(entry.modelData)
                size: 14
                wrapMode: Text.Wrap
                maximumLineCount: 2
                color: entry.isCurrent ? Theme.bright : entry.modelData.done ? Theme.dim : Theme.text
            }
            Caption { id: mark; anchors { right: parent.right; rightMargin: 6 * view.u; verticalCenter: parent.verticalCenter } text: entry.modelData.done ? "✓" : ""; size: 13; color: Theme.good }
        }
    }
    Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: Theme.edge }
    ColumnLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredWidth: 1
        spacing: 8 * view.u
        visible: view.boss !== undefined

        Caption { Layout.fillWidth: true; text: view.boss ? view.nameOf(view.boss) : ""; font.family: Theme.title; size: 18; color: Theme.bright; wrapMode: Text.Wrap }
        Caption { Layout.fillWidth: true; visible: text !== "" && view.boss?.boss !== ""; text: view.boss?.place ?? ""; size: 14; color: Theme.dim }
        Flow {
            Layout.fillWidth: true
            visible: (view.boss?.damage.length ?? 0) > 0
            spacing: 6 * view.u
            Repeater {
                model: view.boss?.damage ?? []
                Rectangle {
                    id: kind
                    required property string modelData
                    implicitWidth: name.implicitWidth + 14 * view.u
                    implicitHeight: name.implicitHeight + 4 * view.u
                    color: "transparent"
                    border { width: 1; color: Theme.damage(kind.modelData) }
                    Caption { id: name; anchors.centerIn: parent; text: Texts.t("g_" + kind.modelData); size: 13; color: Theme.damage(kind.modelData) }
                }
            }
        }
        RowLayout {
            spacing: 18 * view.u
            Repeater {
                model: [["way", "guide_way"], ["moves", "guide_fight"], ["loot", "loot"]]
                Choose {
                    required property var modelData
                    size: 15
                    text: Texts.t(modelData[1])
                    current: view.part === modelData[0]
                    onChosen: view.part = modelData[0]
                }
            }
        }
        Flickable {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: lines.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            ScrollBar.vertical: ScrollBar { policy: scroll.contentHeight > scroll.height + 1 ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff; contentItem: Rectangle { implicitWidth: 3 * view.u; color: Theme.gold } }
            ColumnLayout {
                id: lines
                width: scroll.width - 10 * view.u
                spacing: 7 * view.u
                Caption { Layout.fillWidth: true; visible: view.part === "moves"; text: view.boss?.text ?? ""; wrapMode: Text.Wrap; size: 14.5 }
                Moves { Layout.fillWidth: true; visible: view.part === "moves"; pairs: view.boss?.moves ?? [] }
                Repeater {
                    model: view.part === "moves" ? [] : view.boss?.[view.part] ?? []
                    RowLayout {
                        required property string modelData
                        required property int index
                        spacing: 8 * view.u
                        Caption { Layout.alignment: Qt.AlignTop; text: view.part === "way" ? (parent.index + 1) + "." : "◆"; size: 14; color: Theme.gold }
                        Caption { Layout.fillWidth: true; text: parent.modelData; wrapMode: Text.Wrap; size: 14.5 }
                    }
                }
                Caption { Layout.fillWidth: true; visible: view.part === "loot" && !!view.boss?.reward; text: "◆ " + (view.boss?.reward ?? ""); wrapMode: Text.Wrap; size: 14.5; color: Theme.good }
            }
        }
        Tick {
            text: Texts.t("guide_beaten")
            checked: view.boss?.done ?? false
            onToggled: view.host.request({ kind: "guide_step", id: view.boss.id, done: checked })
        }
    }
}
