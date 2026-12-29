import QtQuick
import QtQuick.Layouts

/// The item as the game shows it, with the filters of the search. Belongs to the price window `win`.
Rectangle {
    required property var win
    visible: win.item !== null
    Layout.fillWidth: true
    implicitHeight: card.implicitHeight + (win.item?.is_goods ? 2 : 10 * win.u)
    color: Qt.alpha(Theme.sunken, 0.75)
    border { width: 1; color: Theme.edge }
    ColumnLayout {
        id: card
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 1 }
        spacing: 6 * win.u
        Rectangle {
            id: banner
            readonly property color tone: Theme.rarity(win.item?.rarity ?? "")
            Layout.fillWidth: true
            implicitHeight: names.implicitHeight + 12 * win.u
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.alpha(banner.tone, 0.03) }
                GradientStop { position: 0.5; color: Qt.alpha(banner.tone, 0.2) }
                GradientStop { position: 1; color: Qt.alpha(banner.tone, 0.03) }
            }
            HoverHandler { cursorShape: Qt.SizeAllCursor }
            ColumnLayout {
                id: names
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 8 * win.u }
                spacing: 0
                Caption {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: win.item?.name ?? ""
                    color: banner.tone
                    font.family: Theme.title
                    size: 20
                }
                Caption {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    visible: text !== "" && text !== win.item?.name
                    text: win.item?.base ?? ""
                    color: banner.tone
                    font.family: Theme.title
                    size: 15
                }
            }
            Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Qt.alpha(banner.tone, 0.45) }
        }
        ColumnLayout {
            // Goods have a name and nothing else
            visible: !win.item?.is_goods
            Layout.fillWidth: true
            Layout.leftMargin: 9 * win.u
            Layout.rightMargin: 9 * win.u
            spacing: 5 * win.u
            RowLayout {
                visible: win.hasLimits && rarity.name !== ""
                spacing: 0
                Caption {
                    id: rarity
                    readonly property string name: win.item?.rarity ?? ""
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    textFormat: Text.StyledText
                    text: Texts.t("rarity") + ": <font color=\"" + banner.tone + "\">" + (name ? Texts.t("rarity_" + name.toLowerCase()) : "") + "</font>"
                        + (win.showsLimits || !win.options.rarity ? "" : "   → " + Texts.t(win.options.rarity === "nonunique" ? "rarity_any" : "rarity_" + win.options.rarity))
                    color: Theme.dim
                }
                Outside {
                    Choice {
                        // A unique is searched by its name
                        visible: rarity.name !== "Unique"
                        implicitWidth: 120 * win.u
                        implicitHeight: 23 * win.u
                        model: [["", "automatic"], ["nonunique", "rarity_any"], ["normal", "rarity_normal"], ["magic", "rarity_magic"], ["rare", "rarity_rare"]].map(([value, text]) => ({ value: value, text: Texts.t(text) }))
                        value: win.options.rarity ?? ""
                        onEdited: value => win.setOption("rarity", value)
                    }
                }
            }
            RowLayout {
                id: corruption
                readonly property var item: win.item
                // Goods and what has no rarity cannot be corrupted
                visible: win.hasLimits && (rarity.name !== "" || !!item?.gem_level)
                readonly property string usual: item?.corrupted || !!item?.map_tier ? "any" : "no"
                readonly property string wanted: win.options.corrupted || usual
                spacing: 0
                Caption {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    textFormat: Text.StyledText
                    text: Texts.t("corrupted") + ": <font color=\"" + (corruption.item?.corrupted ? Theme.bad : Theme.text) + "\">" + Texts.t(corruption.item?.corrupted ? "yes" : "no") + "</font>"
                        + (win.showsLimits || corruption.wanted === corruption.usual ? "" : "   → " + Texts.t(corruption.wanted === "any" ? "either" : corruption.wanted))
                    color: Theme.dim
                }
                Outside {
                    Choice {
                        implicitWidth: 120 * win.u
                        implicitHeight: 23 * win.u
                        model: [["any", "either"], ["no", "no"], ["yes", "yes"]].map(([value, text]) => ({ value: value, text: Texts.t(text) }))
                        value: corruption.wanted
                        onEdited: value => win.setOption("corrupted", value)
                    }
                }
            }
            Repeater {
                model: win.item ? [["tier", "", win.item.map_tier], ["level", "min_item_level", win.item.item_level], ["quality", "min_quality", win.item.quality],
                    ["gem", "min_gem_level", win.item.gem_level], ["sockets", "min_sockets", win.hasRuneSockets ? null : win.item.sockets]].filter(f => f[2] || (f[0] === "level" && win.item.is_looked_up && win.item.rarity === "Normal")) : []
                RowLayout {
                    id: fact
                    required property var modelData
                    readonly property var limit: fact.modelData[1] ? win.options[fact.modelData[1]] ?? null : null
                    spacing: 0
                    Caption {
                        readonly property var limit: fact.limit
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        textFormat: Text.StyledText
                        text: Texts.t(fact.modelData[0]) + ": <font color=\"" + Theme.text + "\">" + (fact.modelData[2] || "–") + "</font>" + (limit === null || win.showsLimits ? "" : "   ≥ " + limit)
                        color: Theme.dim
                    }
                    Outside {
                        visible: win.hasLimits && fact.modelData[1] !== ""
                        NumberInput {
                            least: 0
                            readonly property var current: win.options[fact.modelData[1]] ?? null
                            placeholderText: Texts.t("min")
                            onCurrentChanged: value = current
                            Component.onCompleted: value = current
                            onEdited: value => win.setOption(fact.modelData[1], value === null ? null : Math.round(value))
                        }
                    }
                }
            }
            RowLayout {
                visible: win.hasRuneSockets
                spacing: 6 * win.u
                Tick {
                    id: countsSockets
                    checked: (win.options.min_sockets ?? null) !== null
                    onToggled: win.setOption("min_sockets", checked ? win.item.sockets : null)
                }
                Caption {
                    readonly property int free: win.insight?.fitted?.free ?? 0
                    Layout.fillWidth: true
                    text: Texts.t("rune_sockets") + " " + (win.item?.sockets ?? 0) + (free > 0 ? "  ·  " + Texts.t("sockets_free", free) : "")
                    color: countsSockets.checked ? Theme.rune : Theme.dim
                    size: 14.5
                    TapHandler { onTapped: { countsSockets.toggle(); countsSockets.toggled(); } }
                }
                Outside {
                    NumberInput {
                        least: 0
                        readonly property var current: win.options.min_sockets ?? null
                        placeholderText: Texts.t("min")
                        onCurrentChanged: value = current
                        Component.onCompleted: value = current
                        onEdited: value => win.setOption("min_sockets", value === null ? null : Math.round(value))
                    }
                }
            }
            Repeater {
                readonly property var fitted: win.item ? win.insight?.fitted ?? null : null
                model: fitted ? fitted.runes.concat(fitted.unnamed.map(effect => ({ name: "", effect: effect, count: 1, is_sure: true, price: null }))) : []
                RowLayout {
                    id: rune
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 6 * win.u
                    Caption {
                        Layout.fillWidth: true
                        text: "◆ " + (rune.modelData.count > 1 ? rune.modelData.count + "× " : "") + (rune.modelData.name || Texts.t("rune") + ": " + rune.modelData.effect) + (rune.modelData.is_sure ? "" : " ?")
                        color: Theme.rune
                        size: 14
                        HoverHandler { id: overRune }
                        Hint {
                            visible: overRune.hovered && rune.modelData.name !== ""
                            text: rune.modelData.effect + (rune.modelData.is_sure ? "" : "\n" + Texts.t("runes_guess"))
                        }
                    }
                    Money { visible: rune.modelData.price !== null; price: rune.modelData.price; size: 13; color: Theme.dim }
                }
            }
            Rule { Layout.fillWidth: true; visible: win.shownFilters.length > 0 }
            Repeater {
                model: win.shownFilters
                delegate: ColumnLayout {
                    id: line
                    required property int modelData
                    required property int index
                    // The values of the base, what always belongs to it, and its modifiers stand apart
                    function part(number: int): string {
                        const tag = win.filters[number]?.tag;
                        return tag === "property" ? "base" : ["implicit", "enchant", "rune", "skill"].includes(tag) ? "always" : "own";
                    }
                    readonly property var before: win.shownFilters[index - 1]
                    Layout.fillWidth: true
                    spacing: 4 * win.u
                    Rule { Layout.fillWidth: true; opacity: 0.5; visible: line.index > 0 && line.before !== undefined && line.part(line.before) !== line.part(line.modelData) }
                    FilterRow {
                        filter: win.filters[line.modelData]
                        Layout.fillWidth: true
                        onEdited: win.changed = win.isEdited = true
                        // Only next to a price the same filters gave, and not where a part of it is not worth a search
                        canAsk: (win.results?.fair?.exalted ?? 0) >= 5 && !win.results.similar && !win.changed && !win.searching && !win.config.off.includes("value")
                        asking: win.asking === line.modelData
                        worth: win.values[line.modelData] ?? null
                        onAsked: {
                            if (win.asking >= 0)
                                return;
                            win.asking = line.modelData;
                            win.problem = "";
                            win.request({ kind: "value_of", index: line.modelData, filters: win.edits(), options: win.options });
                        }
                    }
                }
            }
            Caption {
                readonly property var info: win.insight?.craft ?? null
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                visible: !!info && info.open_prefixes + info.open_suffixes > 0
                text: info ? Texts.t("open_affixes", [info.open_prefixes, info.open_suffixes]) : ""
                color: Theme.dim
                size: 14
            }
            Caption {
                Layout.fillWidth: true
                visible: (win.item?.unknown.length ?? 0) > 0
                text: Texts.t("unknown", win.item?.unknown.join(", ") ?? "")
                color: Theme.warn
                size: 13
                wrapMode: Text.Wrap
            }
            Caption {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                visible: text !== ""
                text: (corruption.visible ? [] : ["corrupted"]).concat("mirrored", "unidentified").filter(f => win.item?.[f]).map(f => Texts.t(f)).join("  ·  ")
                color: Theme.bad
                size: 14.5
            }
            Rule { Layout.fillWidth: true; opacity: 0.5; visible: modes.visible }
            // How to search
            Row {
                id: modes
                Layout.alignment: Qt.AlignHCenter
                visible: win.hasLimits && win.filters.length > 0
                spacing: 18 * win.u
                Repeater {
                    model: [["suggested", "mode_suggested", "mode_suggested_explained"], ["exact", "mode_exact", "mode_exact_explained"]].concat(win.item?.can_any_base ? [["base", "base_only", "base_only_explained"]] : [])
                    Choose {
                        id: mode
                        required property var modelData
                        size: 14.5
                        text: Texts.t(modelData[1])
                        current: win.mode === modelData[0]
                        onChosen: win.choose(modelData[0])
                        HoverHandler { id: overMode }
                        Hint { visible: overMode.hovered; text: Texts.t(mode.modelData[2]) }
                    }
                }
            }
            Flow {
                Layout.fillWidth: true
                spacing: 8 * win.u
                visible: win.item !== null && !win.item.is_goods
                readonly property int hiddenCount: win.filters.length - win.shownFilters.length
                Tick {
                    visible: win.item?.can_any_base ?? false
                    text: Texts.t("any_base")
                    checked: win.options.any_base ?? false
                    onToggled: win.setOption("any_base", checked)
                }
                ActionButton {
                    quiet: true
                    text: win.showAll ? Texts.t("less") : Texts.t("more", parent.hiddenCount)
                    visible: win.showAll || parent.hiddenCount > 0
                    onClicked: win.showAll = !win.showAll
                }
            }
            RowLayout {
                visible: win.hasLimits && win.hasLimit
                spacing: 0
                Caption { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: Texts.t("max_price"); color: Theme.dim }
                Outside {
                    NumberInput {
                        least: 0
                        unit: "ex"
                        readonly property var current: win.options.max_price ?? null
                        onCurrentChanged: value = current
                        Component.onCompleted: value = current
                        onEdited: value => win.setOption("max_price", value)
                    }
                }
            }
        }
    }
}
