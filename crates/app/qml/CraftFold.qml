import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// What crafting can still do with the item.
Fold {
    id: craft
    required property var info
    required property var steps
    /// The price of the item as it is, in Exalted Orbs, or null.
    required property var worth
    property var goal: null

    text: Texts.t("craft")
    summary: info ? Texts.t("open_affixes", [info.open_prefixes, info.open_suffixes]) : ""

    Repeater {
        model: craft.info?.affixes ?? []
        RowLayout {
            required property var modelData
            spacing: 8 * craft.u
            Caption { text: Texts.t(parent.modelData.prefix ? "prefix" : "suffix") + (parent.modelData.tier ? " T" + parent.modelData.tier : ""); color: Theme.gold; size: 13; Layout.preferredWidth: 66 * craft.u }
            Caption { Layout.fillWidth: true; text: parent.modelData.text; color: Theme.stat; size: 14 }
            Caption {
                visible: parent.modelData.roll !== null
                text: Texts.t("roll", parent.modelData.roll)
                size: 13
                color: parent.modelData.roll >= 75 ? Theme.good : Theme.dim
            }
        }
    }
    RowLayout {
        Layout.topMargin: 4 * craft.u
        Caption { Layout.fillWidth: true; text: Texts.t("goal"); size: 14; color: Theme.dim }
        NumberInput { unit: "ex"; least: 0; implicitWidth: 100 * craft.u; value: craft.goal; onEdited: value => craft.goal = value }
    }
    Repeater {
        model: craft.steps
        RowLayout {
            id: step
            required property var modelData
            /// The chance from which a try pays off, in percent.
            readonly property real chance: modelData.cost !== null && craft.goal !== null && craft.worth !== null && craft.goal > craft.worth ? modelData.cost / (craft.goal - craft.worth) * 100 : NaN
            Caption { Layout.fillWidth: true; text: step.modelData.name; size: 14 }
            Caption {
                visible: !isNaN(step.chance)
                text: step.chance > 100 ? Texts.t("never_pays") : Texts.t("pays_from", Texts.number(step.chance))
                size: 14
                color: step.chance > 100 ? Theme.bad : Theme.good
            }
            Caption {
                Layout.preferredWidth: 80 * craft.u
                horizontalAlignment: Text.AlignRight
                text: step.modelData.cost === null ? "–" : Texts.number(step.modelData.cost) + " ex"
                size: 14
                color: Theme.dim
            }
        }
    }
    Repeater {
        model: [true, false].map(prefix => ({ prefix: prefix, mods: (craft.info?.possible ?? []).filter(p => p.prefix === prefix) })).filter(g => g.mods.length > 0)
        Fold {
            id: group
            required property var modelData
            text: Texts.t(modelData.prefix ? "possible_prefixes" : "possible_suffixes")
            summary: String(modelData.mods.length)
            Repeater {
                model: group.open ? group.modelData.mods : []
                RowLayout {
                    required property var modelData
                    Caption { Layout.fillWidth: true; text: parent.modelData.text; size: 13; color: Theme.stat }
                    Caption {
                        text: "T" + parent.modelData.tier + (parent.modelData.best_from ? "  ·  " + Texts.t("best_from", parent.modelData.best_from) : "")
                        size: 13
                        color: parent.modelData.best_from ? Theme.dim : Theme.good
                    }
                }
            }
        }
    }
}
