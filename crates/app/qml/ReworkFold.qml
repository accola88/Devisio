import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// Tries other runes, more quality or a catalyst on the item, before anything is spent.
Fold {
    id: rework
    /// What can be done, or null.
    required property var choices
    /// What came out of the last change, or null.
    property var outcome: null
    signal tried(var change)

    property var change: ({ quality: null, catalyst: null, runes: null })
    readonly property var prices: (choices?.prices ?? []).reduce((all, [id, price]) => Object.assign(all, { [id]: price }), {})
    readonly property bool isChanged: change.quality !== null || change.catalyst !== null || change.runes !== null
    /// The runes the item has, with an empty text for each empty socket.
    readonly property var present: Array(choices?.most_sockets ?? 0).fill("").map((none, i) => choices.fitted[i] ?? none)
    /// The number of the socket whose rune is chosen now, or -1.
    property int socket: -1

    text: Texts.t("rework")
    summary: outcome && isChanged ? (outcome.costs.length ? Texts.t("costs", outcome.sum ? Texts.price(outcome.sum) : "?") : "") : ""

    onChoicesChanged: {
        change = { quality: null, catalyst: null, runes: null };
        socket = -1;
        outcome = null;
    }

    function set(field: string, value: var) {
        change = Object.assign({}, change, { [field]: value });
        tried(change);
    }

    function setRune(id: string) {
        const runes = (change.runes ? present.map((none, i) => change.runes[i] ?? none) : present).slice();
        // A rune cannot be taken out, only replaced
        runes[socket] = id || present[socket];
        // An empty socket at the end is none that would have to be made
        let used = runes.length;
        while (used > choices.sockets && !runes[used - 1])
            used -= 1;
        socket = -1;
        filter.clear();
        set("runes", runes.some((r, i) => r !== present[i]) ? runes.slice(0, used) : null);
    }

    SettingRow {
        // Quality of jewellery is nothing without its catalyst
        visible: !rework.choices?.catalysts.length || rework.change.catalyst !== null
        text: Texts.t("quality")
        Repeater {
            model: rework.choices?.quality ?? []
            ActionButton {
                required property int modelData
                readonly property bool isSet: (rework.change.quality ?? (rework.change.catalyst ? 20 : rework.choices?.now ?? 0)) === modelData
                quiet: true
                text: (isSet ? "◆ " : "") + modelData + " %"
                onClicked: rework.set("quality", modelData)
            }
        }
    }
    SettingRow {
        visible: (rework.choices?.catalysts.length ?? 0) > 0
        text: Texts.t("catalyst")
        Choice {
            Layout.preferredWidth: 270 * rework.u
            model: [{ value: null, text: "–" }].concat((rework.choices?.catalysts ?? []).map(c => ({ value: c.id, text: c.effect + "  ·  " + c.name })))
            value: rework.change.catalyst
            onEdited: value => rework.set("catalyst", value)
        }
    }
    Repeater {
        model: rework.choices?.most_sockets ?? 0
        SettingRow {
            id: slot
            required property int index
            readonly property string rune: rework.change.runes?.[index] ?? rework.present[index] ?? ""
            readonly property var info: rework.choices?.runes.find(r => r.id === rune) ?? null
            text: Texts.t("socket_n", index + 1) + (index >= (rework.choices?.sockets ?? 0) ? "  " + Texts.t("socket_new") : "")
            ActionButton {
                quiet: true
                text: rework.socket === slot.index ? Texts.t("close") : slot.info ? slot.info.effect : Texts.t(rework.change.runes ? "empty" : "choose_rune")
                onClicked: rework.socket = rework.socket === slot.index ? -1 : slot.index
            }
            ActionButton { visible: slot.rune !== "" && slot.rune !== rework.present[slot.index]; quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: { rework.socket = slot.index; rework.setRune(""); } }
        }
    }
    ColumnLayout {
        visible: rework.socket >= 0
        TextLine {
            id: filter
            Layout.fillWidth: true
            visible: Window.window?.canType ?? true
            placeholderText: Texts.t("search_runes")
            onPressed: Window.window.typing = true
        }
        ListView {
            id: runes
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 220 * rework.u)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: {
                if (rework.socket < 0)
                    return [];
                const wanted = filter.text.trim().toLowerCase();
                return (rework.choices?.runes ?? []).filter(r => !wanted || r.effect.toLowerCase().includes(wanted) || r.name.toLowerCase().includes(wanted));
            }
            delegate: Rectangle {
                id: rune
                required property var modelData
                width: ListView.view.width
                height: 40 * rework.u
                color: hover.hovered ? Theme.pointed : "transparent"
                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: rework.setRune(rune.modelData.id) }
                ColumnLayout {
                    anchors { left: parent.left; right: price.left; verticalCenter: parent.verticalCenter; margins: 6 * rework.u }
                    spacing: 0
                    Caption { Layout.fillWidth: true; text: rune.modelData.effect.replace(/\n/g, ", "); size: 14; color: Theme.stat }
                    Caption { Layout.fillWidth: true; text: rune.modelData.name + (rune.modelData.bound ? "  ·  " + Texts.t("bound") : ""); size: 13; color: Theme.dim }
                }
                Caption {
                    id: price
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter; margins: 6 * rework.u }
                    text: Texts.price(rework.prices[rune.modelData.id])
                    size: 14
                }
            }
        }
    }
    Repeater {
        model: rework.isChanged ? (rework.outcome?.properties ?? []).filter(p => Math.abs(p.new - p.old) > 0.005) : []
        RowLayout {
            required property var modelData
            Caption { Layout.fillWidth: true; text: Texts.t(parent.modelData.key); size: 14 }
            Caption { text: Texts.number(parent.modelData.old) + " → " + Texts.number(parent.modelData.new); size: 14; color: parent.modelData.new >= parent.modelData.old ? Theme.good : Theme.bad }
        }
    }
    Repeater {
        model: rework.isChanged ? rework.outcome?.costs ?? [] : []
        RowLayout {
            required property var modelData
            Caption { Layout.fillWidth: true; text: modelData.count + "× " + modelData.name; size: 14; color: Theme.dim }
            Caption { text: Texts.price(modelData.price); size: 14; color: Theme.dim }
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: rework.isChanged
        text: Texts.t((rework.choices?.catalysts.length ?? 0) > 0 ? "rework_about_catalyst" : "rework_about")
        size: 13
        color: Theme.dim
        wrapMode: Text.Wrap
    }
    ActionButton {
        Layout.alignment: Qt.AlignRight
        visible: rework.isChanged
        quiet: true
        text: Texts.t("as_it_is")
        onClicked: {
            rework.change = { quality: null, catalyst: null, runes: null };
            rework.socket = -1;
            rework.tried(rework.change);
        }
    }
}
