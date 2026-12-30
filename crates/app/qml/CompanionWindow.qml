import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native

/// Market, session, wealth and the other modules that need more room than the price check.
Window {
    id: win

    required property var config
    required property var scaleFor
    property var journal: null
    /// When it came, since its times go on from there.
    property real journalAt: 0
    onJournalChanged: journalAt = Date.now()
    property var market: null
    property var stash: null
    /// The folder for the user's pictures and their names.
    property var pictures: null
    /// The picture that is shown over the game now.
    property string picture
    signal showPicture(string name)
    /// The price history the user asked for, as `{ name, points }`.
    property var history: null
    /// What the worn items give together.
    property var gear: null
    property var guide: null
    /// The folder of the plugins and what is in it.
    property var plugins: null
    property string notice
    property var quotes: ({})
    /// What the last search by name found, as `{ text, things }`.
    property var found: null
    /// The items whose price was checked last.
    property var recent: []
    /// The text that was copied last.
    property string copied
    /// Texts for the game that the user may want.
    property var suggestions: []
    signal copy(string text)
    signal request(var request)
    signal changed(string name, var value)
    signal openSettings()
    /// The names of the widgets that the user can have.
    property var widgets: []
    /// Their settings, by the name.
    property var placed: ({})
    property var titleOf: name => name
    /// What to tell about a hotkey that something else has too.
    property var keyWarning: key => ""
    signal changeWidget(string name, var changes)
    signal arrangeWidgets()

    readonly property real u: scaleFor(Desktop.nameOf(Screen.name, Screen.virtualX, Screen.virtualY), Screen.height)
    property bool typing: false
    readonly property var groups: [
        ["ng_trade", ["market", "search", "watch"]],
        ["ng_own", ["stash", "sales", "wealth", "gear"]],
        ["ng_play", ["session", "maps", "guide", "hud"]],
        ["over_the_game", ["widgets", "notes", "pictures", "texts", "plugins"]]
    ].map(([name, tabs]) => ({ name: name, tabs: tabs.filter(tab => !config.off.includes(tab)) })).filter(group => group.tabs.length > 0)
    readonly property var tabs: groups.reduce((all, group) => all.concat(group.tabs), [])
    /// The explanation of the page is open.
    property bool helps: false
    /// What a page can do, as pairs of a key and a text. The key is empty while the user has not set it, or null for none.
    readonly property var help: {
        const c = config, stash = c.stash.key, no = text => [null, text];
        const pages = {
            market: [no(Texts.t("h_market"))],
            search: [no(Texts.t("search_explained")), no(Texts.t("paste_item") + ": " + Texts.t("paste_hint"))],
            watch: [no(Texts.t("h_watch")), no(Texts.t("watch_explained"))],
            stash: [[c.price_check_key, Texts.t("h_price")], [stash, Texts.t("h_prices")], no(c.stash.wheel ? Texts.t("s_wheel") : ""), no(Texts.t("stash_explained", stash))],
            sales: [no(Texts.t("sales_explained")), no(c.stash.account ? "" : Texts.t("sales_no_account"))],
            wealth: [[stash, Texts.t("wealth_tab", stash)], [c.price_check_key, Texts.t("wealth_count_hint", c.price_check_key)]],
            gear: [no(Texts.t("gear_explained"))],
            session: [no(Texts.t("log_explained")), no(Texts.t("loot_hint")), no(Texts.t("stash_gain") + ": " + Texts.t("stash_gain_hint"))],
            maps: [[c.maps_key, Texts.t("maps_explained")], no(Texts.t("maps_yield") + ": " + Texts.t("yield_explained")), no(Texts.t("maps_strategies") + ": " + Texts.t("strategies_explained"))],
            guide: [[c.guide.key, Texts.t("k_guide")], no(Texts.t("h_guide")), no(Texts.t("h_arena")), no(win.guide?.about ?? "")],
            hud: [no(Texts.t("level_explained"))],
            widgets: [[c.widgets_key, Texts.t("k_widgets")], no(Texts.t("widgets_explained")), no(Texts.t("widgets_how")), no(Texts.t("locked") + ": " + Texts.t("lock_hint"))],
            notes: [no(Texts.t("notes_hint")), no(Texts.t("pin") + ": " + Texts.t("pin_hint"))],
            pictures: [[c.pictures.key, Texts.t("k_picture")], no(Texts.t("pictures_explained"))],
            texts: [[c.texts_key, Texts.t("k_texts")], no(Texts.t("texts_explained"))],
            plugins: [no(Texts.t("plugins_explained"))]
        };
        return (pages[shown] ?? []).filter(([key, text]) => text !== "");
    }
    property string tab: "market"
    readonly property string shown: tabs.includes(tab) ? tab : tabs[0] ?? ""

    onVisibleChanged: if (visible) request({ kind: "companion" })
    Component.onCompleted: Desktop.freeWhenClosed(this)
    onShownChanged: { notice = ""; helps = false; }

    width: Math.round(760 * u)
    height: Math.round(Math.min(720 * u, Screen.height * 0.9))
    minimumWidth: Math.round(560 * u)
    minimumHeight: Math.round(360 * u)
    color: Theme.ground
    title: "Devisio"
    flags: Qt.Window | Qt.FramelessWindowHint

    readonly property bool overGame: chrome.overGame
    function present() { chrome.present(); }
    // The game does not get the hotkey while this window has the keyboard
    Shortcut { enabled: win.config.companion_key !== ""; sequence: win.config.companion_key.replace("PageUp", "PgUp").replace("PageDown", "PgDown"); onActivated: win.hide() }
    WindowFrame { id: chrome; anchors.fill: parent; title: win.title }

    RowLayout {
        anchors { fill: parent; margins: 20 * win.u; topMargin: chrome.barHeight + 14 * win.u }
        spacing: 16 * win.u

        ColumnLayout {
            Layout.fillHeight: true
            Layout.preferredWidth: 176 * win.u
            Layout.minimumWidth: 176 * win.u
            Layout.maximumWidth: 176 * win.u
            spacing: 2 * win.u
            Flickable {
                id: nav
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: entries.implicitHeight
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                ScrollBar.vertical: ScrollBar { policy: nav.contentHeight > nav.height + 1 ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff; contentItem: Rectangle { implicitWidth: 3 * win.u; color: Theme.gold } }
                ColumnLayout {
                    id: entries
                    width: nav.width
                    spacing: 0
                    Repeater {
                        model: win.groups
                        ColumnLayout {
                            id: group
                            required property var modelData
                            required property int index
                            spacing: 1 * win.u
                            Caption { Layout.topMargin: (group.index ? 10 : 0) * win.u; Layout.leftMargin: 12 * win.u; text: Texts.t(group.modelData.name); size: 13; color: Theme.gold }
                            Repeater {
                                model: group.modelData.tabs
                                NavEntry {
                                    required property string modelData
                                    implicitHeight: 27 * win.u
                                    text: Texts.t("m_" + modelData)
                                    current: win.shown === modelData
                                    onChosen: win.tab = modelData
                                }
                            }
                        }
                    }
                }
            }
            ActionButton { quiet: true; text: "⚙ " + Texts.t("settings"); onClicked: win.openSettings() }
        }
        Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: Theme.edge }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8 * win.u
            RowLayout {
                visible: win.shown !== ""
                spacing: 8 * win.u
                Caption { Layout.fillWidth: true; text: win.shown ? Texts.t("m_" + win.shown) : ""; font.family: Theme.title; size: 19; color: Theme.bright }
                Rectangle {
                    id: ask
                    visible: win.help.length > 0
                    implicitWidth: 24 * win.u
                    implicitHeight: implicitWidth
                    radius: width / 2
                    color: win.helps ? Theme.chosen : "transparent"
                    border { width: 1; color: win.helps || overAsk.hovered || activeFocus ? Theme.bright : Theme.gold }
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Button
                    Accessible.name: Texts.t("help")
                    Keys.onSpacePressed: win.helps = !win.helps
                    HoverHandler { id: overAsk; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: win.helps = !win.helps }
                    Hint { visible: overAsk.hovered && !win.helps; text: Texts.t("help") }
                    Caption { anchors.centerIn: parent; text: "?"; size: 15; color: win.helps || overAsk.hovered ? Theme.bright : Theme.gold }
                }
            }
            Rectangle {
                visible: win.helps
                Layout.fillWidth: true
                implicitHeight: helpLines.implicitHeight + 20 * win.u
                color: Theme.sunken
                border { width: 1; color: Theme.edge }
                ColumnLayout {
                    id: helpLines
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 12 * win.u }
                    spacing: 7 * win.u
                    Repeater {
                        model: win.helps ? win.help : []
                        RowLayout {
                            required property var modelData
                            spacing: 10 * win.u
                            Rectangle {
                                Layout.alignment: Qt.AlignTop
                                visible: parent.modelData[0] !== null
                                implicitWidth: keyName.implicitWidth + 12 * win.u
                                implicitHeight: keyName.implicitHeight + 2 * win.u
                                color: Theme.raised
                                border { width: 1; color: Theme.gold }
                                Caption { id: keyName; anchors.centerIn: parent; text: parent.parent.modelData[0] || "–"; size: 13; color: Theme.bright }
                            }
                            Caption { Layout.fillWidth: true; text: parent.modelData[1]; size: 14; wrapMode: Text.Wrap }
                        }
                    }
                }
            }
            Caption {
                Layout.fillWidth: true
                visible: text !== ""
                text: win.notice
                color: Theme.warn
                wrapMode: Text.Wrap
            }
            Caption { visible: win.shown === ""; text: Texts.t("all_off"); Layout.fillWidth: true; wrapMode: Text.Wrap }
            Loader {
                Layout.fillWidth: true
                Layout.fillHeight: true
                active: win.visible && win.shown !== "" && win.journal !== null && win.market !== null
                sourceComponent: ({ sales: sales, search: search, texts: texts, hud: hud, market: market, stash: stash, watch: watch, session: session, wealth: wealth, gear: gear, maps: maps, pictures: pictures, notes: notes, widgets: widgetList, guide: guide, plugins: plugins })[win.shown] ?? null
            }
        }
    }
    Component { id: market; MarketTab { host: win } }
    Component { id: search; SearchTab { host: win } }
    Component { id: texts; TextsTab { host: win } }
    Component { id: hud; HudTab { host: win } }
    Component { id: sales; SalesTab { host: win } }
    Component { id: stash; StashTab { host: win } }
    Component { id: watch; WatchTab { host: win } }
    Component { id: session; SessionTab { host: win } }
    Component { id: wealth; WealthTab { host: win } }
    Component { id: gear; GearTab { host: win } }
    Component { id: maps; MapsTab { host: win } }
    Component { id: pictures; PicturesTab { host: win } }
    Component { id: guide; GuideTab { host: win } }
    Component { id: plugins; PluginsTab { host: win } }
    Component { id: notes; NotesTab { host: win } }
    Component { id: widgetList; WidgetsTab { host: win } }
}
