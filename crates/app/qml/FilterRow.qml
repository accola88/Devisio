import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// One property of the item, with the range that a listing needs.
RowLayout {
    id: row
    required property var filter
    signal edited()
    /// What the item costs with and without the modifier as `{ price, is_sure, with, without }`, or null when nobody asked yet.
    property var worth: null
    /// The button that asks for it can be shown.
    property bool canAsk: false
    property bool asking: false
    signal asked()
    /// With the value of the item in place of the `#`, unless there are several.
    readonly property string shownText: filter.value !== null && filter.text.split("#").length === 2
        ? filter.text.replace("#", Texts.number(Math.abs(filter.value))) : filter.text
    readonly property real u: Window.window?.u ?? 1

    spacing: 6 * u
    Tick {
        id: tick
        checked: row.filter.enabled
        onToggled: { row.filter.enabled = checked; row.edited(); }
    }
    ColumnLayout {
        Layout.fillWidth: true
        spacing: 0
        Caption {
            Layout.fillWidth: true
            text: (row.filter.not ? "≠ " : "") + row.shownText
            color: tick.checked ? Theme.stat : Theme.dim
            size: 14.5
            wrapMode: Text.Wrap
            maximumLineCount: 2
            TapHandler { onTapped: { tick.toggle(); tick.toggled(); } }
        }
    }
    Caption {
        id: rune
        // The modifier of a rune says so itself, and of a total the hint tells the part
        readonly property bool isWhole: row.filter.tag === "rune" || Math.abs((row.filter.from_runes ?? 0) - (row.filter.value ?? 0)) < 0.01
        visible: row.filter.from_runes !== null || row.filter.tag === "rune"
        text: Texts.t(isWhole ? "rune" : "with_rune")
        color: Theme.rune
        size: 12.5
        HoverHandler { id: overRune }
        Hint { visible: overRune.hovered && !rune.isWhole; text: Texts.t("from_runes", Texts.number(row.filter.from_runes ?? 0)) }
    }
    Caption {
        visible: row.filter.tier !== null
        text: "T" + row.filter.tier
        color: row.filter.tier === 1 ? Theme.bright : Theme.dim
        size: 12.5
    }
    ActionButton {
        quiet: true
        visible: row.canAsk && row.filter.enabled && !row.worth
        enabled: !row.asking
        text: row.asking ? "…" : "+?"
        Accessible.name: Texts.t("ask_value")
        onClicked: row.asked()
        hint: Texts.t("ask_value")
    }
    // Only the number, and below the cursor what it means
    Caption {
        id: difference
        visible: !!row.worth
        text: Texts.difference(row.worth)
        size: 13.5
        color: !(row.worth?.price?.exalted > 0) ? Theme.dim : row.worth.is_sure ? Theme.good : Theme.text
        Accessible.name: text + ". " + Texts.without(row.worth)
        HoverHandler { id: over }
        Hint { visible: over.hovered; text: Texts.without(row.worth) + (row.worth?.price ? "\n" + Texts.t("value_note") : "") }
    }
    NumberInput {
        visible: row.filter.has_range
        value: row.filter.min
        placeholderText: Texts.t("min")
        onEdited: value => { row.filter.min = value; row.filter.enabled = tick.checked = true; row.edited(); }
    }
    NumberInput {
        visible: row.filter.has_range
        value: row.filter.max
        placeholderText: Texts.t("max")
        onEdited: value => { row.filter.max = value; row.filter.enabled = tick.checked = true; row.edited(); }
    }
}
