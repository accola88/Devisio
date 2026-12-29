import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// One property of the item, with the range that a listing needs.
RowLayout {
    id: row
    required property var filter
    signal edited()
    /// Counts the changes of the user, since those inside of `filter` go unnoticed.
    property int revision: 0
    /// What the item costs with and without the modifier as `{ price, is_sure, with, without }`, or null when nobody asked yet.
    property var worth: null
    /// The button that asks for it can be shown.
    property bool canAsk: false
    property bool asking: false
    signal asked()
    /// With the value of the item in place of the `#`, unless there are several.
    readonly property string shownText: filter.value !== null && template.split("#").length === 2
        ? template.replace("#", Texts.number(Math.abs(filter.value))) : template
    readonly property string template: filter.name ? Texts.t(filter.name) + (["p_block", "p_crit"].includes(filter.name) ? ": #%" : ": #") : filter.text
    readonly property real u: Window.window?.u ?? 1

    spacing: 6 * u
    Tick {
        id: tick
        checked: row.revision >= 0 && row.filter.enabled
        onToggled: { row.filter.enabled = checked; row.revision++; row.edited(); }
    }
    // Whether it is a prefix or a suffix, the tier, and how good the roll is within it
    Item {
        implicitWidth: 60 * row.u
        implicitHeight: place.implicitHeight
        RowLayout {
            id: place
            spacing: 5 * row.u
            Caption {
                visible: row.filter.tier !== null
                text: (row.filter.place ? Texts.t(row.filter.place)[0] : "T") + row.filter.tier
                color: row.filter.tier === 1 ? Theme.bright : Theme.dim
                font.bold: row.filter.tier === 1
                size: 13.5
            }
            Caption {
                visible: row.filter.roll !== null && row.filter.tag !== "property"
                text: row.filter.roll + " %"
                color: row.filter.roll >= 90 ? Theme.good : Theme.dim
                size: 12
            }
        }
        HoverHandler { id: overPlace }
        Hint {
            visible: overPlace.hovered && text !== ""
            text: [row.filter.place ? Texts.t(row.filter.place) : "", row.filter.tier !== null ? Texts.t("tier") + " " + row.filter.tier : "", row.filter.roll !== null && row.filter.tag !== "property" ? Texts.t("roll", row.filter.roll) : ""].filter(part => part).join("  ·  ")
        }
    }
    Caption {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        text: (row.filter.not ? "≠ " : "") + row.shownText
        color: !tick.checked ? Theme.dim : row.filter.tag === "property" ? Theme.text : row.filter.tag === "rune" ? Theme.rune : Theme.stat
        size: 15
        wrapMode: Text.Wrap
        maximumLineCount: 2
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: { tick.toggle(); tick.toggled(); } }
    }
    // As wide as what stands left of the text, so that this is in the middle
    RowLayout {
        Layout.fillWidth: false
        Layout.minimumWidth: 70 * row.u
        spacing: 6 * row.u
        Item { Layout.fillWidth: true }
        // The limits, while their fields are folded away
        Caption {
            readonly property var ends: [["≥ ", row.filter.min], ["≤ ", row.filter.max]].filter(([, end]) => end !== null && end !== undefined)
            visible: tick.checked && row.filter.has_range && ends.length > 0 && Window.window?.showsLimits === false
            text: ends.map(([sign, end]) => sign + Texts.number(end)).join(" ")
            size: 13
            color: Theme.dim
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
    }
    Outside {
        Repeater {
            model: row.filter.has_range ? ["min", "max"] : []
            NumberInput {
                required property string modelData
                value: row.revision >= 0 ? row.filter[modelData] : null
                color: tick.checked ? Theme.bright : Theme.dim
                placeholderText: Texts.t(modelData)
                onEdited: value => { row.filter[modelData] = value; row.filter.enabled = true; row.revision++; row.edited(); }
            }
        }
    }
}
