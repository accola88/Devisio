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
    required property var stopwatch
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

    readonly property real u: scaleFor(Screen.name, Screen.height)
    property bool typing: false
    readonly property var tabs: ["market", "search", "stash", "sales", "watch", "session", "wealth", "gear", "maps", "pictures", "texts", "hud", "widgets", "guide", "notes", "plugins"].filter(tab => !config.off.includes(tab))
    property string tab: "market"
    readonly property string shown: tabs.includes(tab) ? tab : tabs[0] ?? ""

    onVisibleChanged: if (visible) request({ kind: "companion" })
    Component.onCompleted: Desktop.freeWhenClosed(this)
    onShownChanged: notice = ""

    width: Math.round(760 * u)
    height: Math.round(Math.min(720 * u, Screen.height * 0.9))
    minimumWidth: Math.round(560 * u)
    minimumHeight: Math.round(360 * u)
    color: Theme.ground
    title: "Devisio"
    flags: Qt.Window | Qt.FramelessWindowHint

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
            Repeater {
                model: win.tabs
                NavEntry {
                    required property string modelData
                    text: Texts.t("m_" + modelData)
                    current: win.shown === modelData
                    onChosen: win.tab = modelData
                }
            }
            Item { Layout.fillHeight: true }
            ActionButton { quiet: true; text: "⚙ " + Texts.t("settings"); onClicked: win.openSettings() }
        }
        Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: Theme.edge }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8 * win.u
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
