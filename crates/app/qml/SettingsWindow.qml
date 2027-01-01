import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native

Window {
    id: win

    required property var config
    required property var scaleFor
    required property var leagues
    required property bool connected
    required property string status
    required property var system
    /// What Devisio knows about a newer version, or null.
    required property var update
    required property var aiKeys
    property string problem
    signal changed(string name, var value)
    signal preview()
    /// The keys of the widgets and their names.
    property var widgetKeys: []
    required property var profiles
    signal request(var request)
    /// The prices over the game shall go away now.
    signal cleared()
    /// The settings of similar programs on this computer.
    property var sources: []
    /// What the last import did, or null.
    property var imported: null

    property bool typing: false
    onVisibleChanged: if (visible) imported = null
    Component.onCompleted: Desktop.freeWhenClosed(this)

    function changeStash(field: string, value: var) {
        changed("stash", Object.assign({}, config.stash, { [field]: value }));
    }

    readonly property real u: scaleFor(Desktop.nameOf(Screen.name, Screen.virtualX, Screen.virtualY), Screen.height)
    readonly property var monitors: Qt.application.screens.map(s => ({ name: Desktop.nameOf(s.name, s.virtualX, s.virtualY), model: s.model, height: s.height }))
    readonly property string aiProvider: config.ai.provider
    // A key typed for one provider must not end up at another
    onAiProviderChanged: key.clear()
    readonly property bool hasKey: aiKeys.includes(aiProvider)

    readonly property var pages: ["start", "general", "display", "search", "keys", "modules", "stash", "ai", "profiles"].filter(page => page !== "stash" || !config.off.includes("stash"))
    property string page: "general"
    readonly property string shown: pages.includes(page) ? page : "general"
    onShownChanged: list.contentY = 0

    /// The page and the text of each setting, for the search.
    readonly property var index: ({
        general: ["s_language", "s_autostart", "s_tray_icon", "s_log", "s_updates", "u_auto", "s_found"],
        display: ["s_theme", "s_place", "s_monitor", "s_side", "s_leave", "s_opacity", "s_text", "s_moved", "s_scales"],
        search: ["s_league", "s_sellers", "s_tolerance", "s_valuable"],
        keys: ["s_price_key", "s_toggle_key", "companion", "s_stash_key", "k_stopwatch", "k_reset", "k_picture", "k_texts", "k_widgets", "k_map", "k_guide"],
        modules: ["market", "search", "stash", "sales", "watch", "session", "wealth", "gear", "maps", "pictures", "texts", "hud", "widgets", "guide", "notes", "plugins"].map(m => "m_" + m),
        stash: ["s_stash_prices", "s_marks", "s_spot", "s_tag_size", "s_tag_from", "s_tag_high", "s_least", "s_grid"],
        ai: ["ai_connect", "s_mcp", "ai_button", "s_provider", "s_model", "s_key"],
        profiles: ["s_profiles", "s_import"]
    })
    readonly property var hits: {
        const wanted = finder.text.trim().toLowerCase();
        const all = [];
        for (const page of wanted === "" ? [] : pages)
            all.push(...(index[page] ?? []).map(name => ({ page: page, text: Texts.t(name) })));
        return all.filter(hit => plain(hit.text + " " + Texts.t("p_" + hit.page)).includes(plain(wanted)));
    }

    /// So that "gro" finds "Größe".
    function plain(text: string): string {
        return text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/ß/g, "ss");
    }

    /// Which action of the game has this hotkey, or an empty text.
    function takenBy(key: string): string {
        const found = key ? (system?.used_keys ?? []).filter(([used]) => used === key) : [];
        return [...new Set(found.map(([, action]) => Texts.gameAction(action)))].join(", ");
    }

    /// What the user can do with a key in Devisio, as pairs of the key and the name.
    readonly property var ownKeys: {
        const isOn = (...modules) => modules.some(m => !config.off.includes(m));
        const keys = [[config.price_check_key, "s_price_key"], [config.toggle_key, "s_toggle_key"], [config.companion_key, "companion"]]
            .concat(isOn("stash", "ritual", "expedition", "wealth") ? [[config.stash.key, "s_stash_key"]] : [], moreKeys.map(([module, field, name]) => [keyOf(module, field), name]));
        return keys.map(([key, name]) => [key, Texts.t(name)]).concat(isOn("texts") ? config.texts.map(text => [text.key, text.name || text.text]) : [], widgetKeys);
    }
    /// What has a key only if the user wants one: the module, the setting and the name.
    readonly property var moreKeys: [["hud", "stopwatch_key", "k_stopwatch"], ["hud", "reset_key", "k_reset"], ["pictures", "key", "k_picture"], ["texts", "texts_key", "k_texts"], ["widgets", "widgets_key", "k_widgets"], ["maps", "maps_key", "k_map"], ["guide", "key", "k_guide"]]
        // The stopwatch is a widget
        .filter(([module]) => !config.off.includes(module === "hud" ? "widgets" : module))
    /// Some modules have settings of their own.
    function keyOf(module: string, field: string): string {
        return field in config ? config[field] : config[module][field];
    }
    /// Everything with this key, when that is more than one.
    function sharing(key: string): string {
        const names = key ? ownKeys.filter(([used]) => used === key).map(([, name]) => name) : [];
        return names.length > 1 ? names.join(", ") : "";
    }

    /// What to tell about a hotkey that something else has too.
    function warningOf(key: string): string {
        const others = sharing(key), action = takenBy(key);
        return [others && Texts.t("key_twice", [key, others]), action && Texts.t("key_in_game", [key, action])].filter(line => line).map(line => "⚠ " + line).join("\n");
    }

    width: Math.round(740 * u)
    height: Math.round(Math.min(600 * u, Screen.height * 0.9))
    minimumWidth: Math.round(600 * u)
    minimumHeight: Math.round(360 * u)
    color: Theme.ground
    title: "Devisio – " + Texts.t("settings")
    flags: Qt.Window | Qt.FramelessWindowHint

    component Page: ColumnLayout {
        property string name
        Layout.fillWidth: true
        visible: win.shown === name
        spacing: 9 * win.u
    }
    /// Tells when something else has the hotkey too. The game gets no key that Devisio takes.
    component KeyWarning: Caption {
        required property string hotkey
        Layout.fillWidth: true
        visible: text !== ""
        text: win.warningOf(hotkey)
        size: 14
        color: Theme.warn
        wrapMode: Text.Wrap
    }
    component Section: ColumnLayout {
        property string text
        Layout.fillWidth: true
        Layout.topMargin: 6 * win.u
        spacing: 3 * win.u
        Caption { text: parent.text; font.family: Theme.title; size: 16; color: Theme.bright }
        Rule { Layout.fillWidth: true }
    }

    readonly property bool overGame: chrome.overGame
    function present() { chrome.present(); }
    WindowFrame { id: chrome; anchors.fill: parent; title: win.title }

    RowLayout {
        anchors { fill: parent; margins: 20 * win.u; topMargin: chrome.barHeight + 14 * win.u }
        spacing: 16 * win.u

        ColumnLayout {
            Layout.fillHeight: true
            Layout.preferredWidth: 150 * win.u
            Layout.maximumWidth: 150 * win.u
            spacing: 2 * win.u
            TextLine { id: finder; Layout.fillWidth: true; Layout.bottomMargin: 6 * win.u; placeholderText: Texts.t("s_find"); Accessible.name: Texts.t("s_find"); Keys.onEscapePressed: clear() }
            Repeater {
                model: win.pages
                NavEntry {
                    required property string modelData
                    text: Texts.t("p_" + modelData)
                    current: win.shown === modelData && finder.text.trim() === ""
                    onChosen: { finder.clear(); win.page = modelData; }
                }
            }
            Item { Layout.fillHeight: true }
            Caption { Layout.fillWidth: true; text: "◆ " + Texts.t(win.status); size: 13; color: win.connected ? Theme.good : Theme.dim; wrapMode: Text.Wrap }
        }
        Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: Theme.edge }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8 * win.u
            Caption {
                Layout.fillWidth: true
                visible: text !== ""
                text: win.problem
                color: Theme.warn
                wrapMode: Text.Wrap
            }
            Rows {
                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: finder.text.trim() !== ""
                hint: Texts.t("s_find_none")
                model: win.hits
                delegate: NavEntry {
                    required property var modelData
                    width: ListView.view.width - 8 * win.u
                    text: modelData.text + "   ·   " + Texts.t("p_" + modelData.page)
                    face: Theme.body
                    current: false
                    onChosen: { win.page = modelData.page; finder.clear(); }
                }
            }
            Flickable {
                id: list
                visible: finder.text.trim() === ""
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: content.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}

                ColumnLayout {
                    id: content
                    width: list.width - 14 * win.u
                    Page {
                        name: "start"
                        StartPage { Layout.fillWidth: true; config: win.config; onOpened: page => win.page = page }
                    }
                    Page {
                        name: "general"
                        SettingRow {
                            text: Texts.t("s_language")
                            Choice {
                                model: Texts.languages.map(([value, text]) => ({ value: value, text: text }))
                                value: win.config.language
                                onEdited: value => win.changed("language", value)
                            }
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: !["de", "en"].includes(win.config.language)
                            text: Texts.t("s_language_note")
                            color: Theme.dim
                            size: 13
                            wrapMode: Text.Wrap
                        }
                        Tick {
                            text: Texts.t("s_autostart")
                            checked: win.config.autostart
                            onToggled: win.changed("autostart", checked)
                        }
                        SettingRow {
                            text: Texts.t("s_tray_icon")
                            Choice {
                                model: ["auto", "color", "light", "dark"].map(value => ({ value: value, text: Texts.t(value === "auto" ? "automatic" : "tray_" + value) }))
                                value: win.config.tray_icon
                                onEdited: value => win.changed("tray_icon", value)
                            }
                        }
                        Tick {
                            text: Texts.t("s_log")
                            checked: win.config.read_log
                            onToggled: win.changed("read_log", checked)
                        }
                        Section { text: Texts.t("s_updates"); visible: win.update !== null }
                        SettingRow {
                            visible: win.update !== null
                            text: Texts.t("u_version", win.update?.version ?? "")
                            ActionButton {
                                quiet: true
                                visible: !!win.update?.wanted
                                text: Texts.t("u_page")
                                onClicked: Qt.openUrlExternally(win.update.page)
                            }
                            ActionButton {
                                enabled: !["checking", "installing"].includes(win.update?.state)
                                text: Texts.t(win.update?.wanted && win.update.can_install ? "u_install" : "u_check")
                                onClicked: win.request({ kind: win.update.wanted && win.update.can_install ? "install_update" : "look_for_update" })
                            }
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: {
                                const known = win.update;
                                switch (known?.state) {
                                case "found": return Texts.t("u_found", known.wanted) + (known.can_install ? "" : " " + Texts.t("u_manual"));
                                case "failed": return Texts.t("u_failed", known.detail);
                                case "checking": case "installing": case "newest": return Texts.t("u_" + known.state);
                                }
                                return "";
                            }
                            color: win.update?.state === "failed" ? Theme.warn : win.update?.state === "found" ? Theme.good : Theme.dim
                            size: 14
                            wrapMode: Text.Wrap
                        }
                        Tick {
                            text: Texts.t("u_auto")
                            checked: win.config.updates
                            onToggled: win.changed("updates", checked)
                        }
                        Caption { Layout.fillWidth: true; text: Texts.t("u_note"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
                        Section { text: Texts.t("s_found"); visible: win.system !== null }
                        GridLayout {
                            visible: win.system !== null
                            columns: 2
                            columnSpacing: 16 * win.u
                            rowSpacing: 3 * win.u
                            Repeater {
                                model: {
                                    const s = win.system;
                                    if (!s)
                                        return [];
                                    const start = [s.overlay === "windows" ? "" : s.gamescope === null ? Texts.t("no_gamescope") : "gamescope " + s.gamescope + " " + Texts.t(s.gamescope_mode), s.proton].filter(x => x).join(", ");
                                    const display = [s.display ? Texts.t(s.display) : "", s.resolution].filter(x => x).join(", ");
                                    return [[Texts.t("f_game"), s.folder ?? Texts.t("f_no_game")], [Texts.t("f_start"), s.folder ? start : ""],
                                        [Texts.t("s_display"), display], [Texts.t("f_desktop"), s.desktop], [Texts.t("f_overlay"), Texts.t("o_" + s.overlay)]]
                                        .filter(row => row[1]).reduce((all, row) => all.concat(row), []);
                                }
                                Caption {
                                    required property string modelData
                                    required property int index
                                    Layout.fillWidth: index % 2 === 1
                                    text: modelData
                                    size: 14
                                    color: index % 2 ? Theme.text : Theme.dim
                                    wrapMode: index % 2 ? Text.WrapAnywhere : Text.NoWrap
                                }
                            }
                        }
                        Caption { Layout.fillWidth: true; visible: win.system?.overlay === "windows" && win.system.display === "fullscreen"; text: "⚠ " + Texts.t("n_fullscreen"); size: 14; color: Theme.warn; wrapMode: Text.Wrap }
                        Caption { Layout.fillWidth: true; Layout.topMargin: 6 * win.u; text: Texts.t("disclaimer"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
                    }
                    Page {
                        name: "display"
                        SettingRow {
                            text: Texts.t("s_place")
                            Choice {
                                model: [{ value: "game", text: Texts.t("in_game") }, { value: "monitor", text: Texts.t("on_monitor") }]
                                value: win.config.placement
                                onEdited: value => win.changed("placement", value)
                            }
                        }
                        SettingRow {
                            visible: win.config.placement === "monitor"
                            text: Texts.t("s_monitor")
                            Choice {
                                model: [{ value: "", text: Texts.t("other_monitor") }].concat(win.monitors.map(s => ({ value: s.name, text: s.name + (s.model ? "  " + s.model : "") })))
                                value: win.config.monitor
                                onEdited: value => win.changed("monitor", value)
                            }
                        }
                        SettingRow {
                            visible: win.config.placement === "monitor"
                            text: Texts.t("s_side")
                            Choice {
                                model: ["left", "center", "right"].map(side => ({ value: side, text: Texts.t(side) }))
                                value: win.config.side
                                onEdited: value => win.changed("side", value)
                            }
                        }
                        Tick {
                            visible: win.config.placement === "game"
                            text: Texts.t("s_leave")
                            checked: win.config.close_on_leave
                            onToggled: win.changed("close_on_leave", checked)
                        }
                        SettingRow {
                            text: Texts.t("s_theme")
                            Choice {
                                model: ["classic", "epic", "muted"].map(theme => ({ value: theme, text: Texts.t("theme_" + theme) }))
                                value: win.config.theme
                                onEdited: value => win.changed("theme", value)
                            }
                        }
                        SettingRow {
                            text: Texts.t("s_opacity")
                            Caption { text: Math.round(opacitySlider.value * 100) + " %"; color: Theme.dim }
                            Dial {
                                id: opacitySlider
                                from: 0.5; to: 1; stepSize: 0.02
                                value: win.config.opacity
                                onMoved: win.changed("opacity", value)
                            }
                        }
                        SettingRow {
                            text: Texts.t("s_text")
                            Caption { text: Math.round(textSlider.value * 100) + " %"; color: Theme.dim }
                            Dial {
                                id: textSlider
                                from: 0.8; to: 1.4; stepSize: 0.05
                                value: win.config.text_size
                                // Applied on release: this text changes with it
                                onPressedChanged: if (!pressed) win.changed("text_size", value)
                            }
                        }
                        SettingRow {
                            text: Texts.t("s_moved")
                            ActionButton { quiet: true; text: Texts.t("reset"); enabled: Object.keys(win.config.moved).length > 0; onClicked: win.changed("moved", {}) }
                        }
                        Fold {
                        Layout.fillWidth: true
                        text: Texts.t("s_scales")
                        summary: Object.keys(win.config.scales).length ? "" : Texts.t("automatic")
                        Repeater {
                            model: win.monitors
                            SettingRow {
                                id: monitorRow
                                required property var modelData
                                readonly property var own: win.config.scales[modelData.name]
                                text: modelData.name + (modelData.model ? "  " + modelData.model : "")
                                ActionButton {
                                    quiet: true
                                    visible: monitorRow.own !== undefined
                                    text: Texts.t("automatic")
                                    onClicked: {
                                        const scales = Object.assign({}, win.config.scales);
                                        delete scales[monitorRow.modelData.name];
                                        win.changed("scales", scales);
                                    }
                                }
                                Caption {
                                    text: Math.round(sizeSlider.value * 100) + " %"
                                    color: monitorRow.own === undefined ? Theme.dim : Theme.bright
                                }
                                Dial {
                                    id: sizeSlider
                                    from: 0.6; to: 2.5; stepSize: 0.05
                                    value: win.scaleFor(monitorRow.modelData.name, monitorRow.modelData.height)
                                    // Applied on release: this window itself changes size with it
                                    onPressedChanged: if (!pressed) win.changed("scales", Object.assign({}, win.config.scales, { [monitorRow.modelData.name]: value }))
                                }
                            }
                        }
                        }
                    }
                    Page {
                        name: "search"
                        SettingRow {
                            text: Texts.t("s_league")
                            Choice {
                                model: [{ value: "", text: Texts.t("current_league") }].concat(win.leagues.map(l => ({ value: l, text: l })))
                                value: win.config.league
                                onEdited: value => win.changed("league", value)
                            }
                        }
                        SettingRow {
                            text: Texts.t("s_sellers")
                            Choice {
                                model: ["instant", "online", "any"].map(value => ({ value: value, text: Texts.t(value) }))
                                value: win.config.sellers
                                onEdited: value => win.changed("sellers", value)
                            }
                        }
                        SettingRow {
                            text: Texts.t("s_tolerance")
                            Caption { text: Math.round(toleranceSlider.value) + " %"; color: Theme.dim }
                            Dial {
                                id: toleranceSlider
                                from: 0; to: 50; stepSize: 5
                                value: win.config.tolerance
                                onMoved: win.changed("tolerance", value)
                            }
                        }
                        Tick {
                            text: Texts.t("s_valuable")
                            checked: win.config.select_valuable
                            onToggled: win.changed("select_valuable", checked)
                        }

                        ActionButton { Layout.topMargin: 6 * win.u; text: Texts.t("try_it"); onClicked: win.preview() }
                    }
                    Page {
                        name: "keys"
                        SettingRow {
                            text: Texts.t("s_price_key")
                            HotkeyInput { value: win.config.price_check_key; onEdited: value => win.changed("price_check_key", value) }
                        }
                        KeyWarning { hotkey: win.config.price_check_key }
                        SettingRow {
                            text: Texts.t("s_toggle_key")
                            HotkeyInput { value: win.config.toggle_key; onEdited: value => win.changed("toggle_key", value) }
                        }
                        KeyWarning { hotkey: win.config.toggle_key }
                        SettingRow {
                            text: Texts.t("companion")
                            ActionButton { quiet: true; visible: win.config.companion_key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: win.changed("companion_key", "") }
                            HotkeyInput { value: win.config.companion_key; onEdited: value => win.changed("companion_key", value) }
                        }
                        KeyWarning { hotkey: win.config.companion_key }
                        SettingRow {
                            visible: ["stash", "ritual", "expedition", "wealth"].some(m => !win.config.off.includes(m))
                            text: Texts.t("s_stash_key")
                            HotkeyInput { value: win.config.stash.key; onEdited: value => win.changeStash("key", value) }
                        }
                        KeyWarning { hotkey: ["stash", "ritual", "expedition", "wealth"].some(m => !win.config.off.includes(m)) ? win.config.stash.key : "" }

                        Section { text: Texts.t("s_more_keys"); visible: more.count > 0 }
                        Repeater {
                            id: more
                            model: win.moreKeys
                            ColumnLayout {
                                id: keyRow
                                required property var modelData
                                readonly property string module: modelData[0]
                                readonly property string field: modelData[1]
                                readonly property string value: win.keyOf(module, field)
                                Layout.fillWidth: true
                                spacing: 9 * win.u
                                function change(value: string) {
                                    if (field in win.config)
                                        win.changed(field, value);
                                    else
                                        win.changed(module, Object.assign({}, win.config[module], { [field]: value }));
                                }
                                SettingRow {
                                    text: Texts.t(keyRow.modelData[2])
                                    ActionButton { quiet: true; visible: keyRow.value !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: keyRow.change("") }
                                    HotkeyInput { value: keyRow.value; onEdited: value => keyRow.change(value) }
                                }
                                KeyWarning { hotkey: keyRow.value }
                            }
                        }
                    }
                    Page {
                        name: "modules"
                        Repeater {
                            model: [["g_trade", ["market", "search", "watch", "stash", "sales"]], ["g_item", ["value", "craft", "rework", "related", "links"]],
                                ["g_over", ["ritual", "expedition", "hud", "widgets", "pictures", "texts"]], ["g_play", ["session", "maps", "wealth", "gear", "guide", "notes", "plugins"]]]
                            ColumnLayout {
                                id: group
                                required property var modelData
                                spacing: 6 * win.u
                                Section { text: Texts.t(group.modelData[0]) }
                                GridLayout {
                                    columns: 2
                                    columnSpacing: 16 * win.u
                                    rowSpacing: 6 * win.u
                                    uniformCellWidths: true
                                    Repeater {
                                        model: group.modelData[1]
                                        Tick {
                                            required property string modelData
                                            Layout.fillWidth: true
                                            text: Texts.t("m_" + modelData)
                                            checked: !win.config.off.includes(modelData)
                                            onToggled: win.changed("off", win.config.off.filter(m => m !== modelData).concat(checked ? [] : [modelData]))
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Page {
                        name: "stash"
                        ColumnLayout {
                            spacing: 6 * win.u
                            Caption { Layout.fillWidth: true; visible: win.config.stash.account === ""; text: Texts.t("s_stash_where"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                            Tick { text: Texts.t("s_wheel"); checked: win.config.stash.wheel; onToggled: win.changeStash("wheel", checked) }
                            Tick { text: Texts.t("s_stash_prices"); checked: win.config.stash.prices; onToggled: win.changeStash("prices", checked) }
                            SettingRow {
                                text: Texts.t("s_marks")
                                ActionButton {
                                    text: Texts.t(win.config.stash.marks ? "marks_hide" : "marks_show")
                                    onClicked: { win.changeStash("marks", !win.config.stash.marks); win.cleared(); }
                                    hint: Texts.t("marks_hide_explained")
                                }
                                ActionButton {
                                    id: forget
                                    /// The next click deletes them.
                                    property bool isSure: false
                                    text: Texts.t(isSure ? "marks_sure" : "marks_forget")
                                    onClicked: {
                                        if (isSure) {
                                            win.request({ kind: "forget_tags" });
                                            win.cleared();
                                        }
                                        isSure = !isSure;
                                    }
                                    Timer { running: forget.isSure; interval: 4000; onTriggered: forget.isSure = false }
                                    hint: Texts.t("marks_forget_explained")
                                }
                            }
                            Caption { Layout.fillWidth: true; text: Texts.t("marks_explained", [win.config.price_check_key, win.config.stash.key]); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                            SettingRow {
                                text: Texts.t("s_spot")
                                Choice {
                                    model: ["bottom", "corner"].map(value => ({ value: value, text: Texts.t("spot_" + value) }))
                                    value: win.config.stash.spot
                                    onEdited: value => win.changeStash("spot", value)
                                }
                            }
                            SettingRow {
                                text: Texts.t("s_tag_size")
                                Caption { text: Math.round(tagSlider.value * 100) + " %"; color: Theme.dim }
                                Dial { id: tagSlider; from: 0.7; to: 1.6; stepSize: 0.1; value: win.config.stash.size; onMoved: win.changeStash("size", Math.round(value * 10) / 10) }
                            }
                            SettingRow {
                                text: Texts.t("s_tag_from")
                                NumberInput { unit: "ex"; value: win.config.stash.from; least: 0; onEdited: number => win.changeStash("from", number ?? 0) }
                            }
                            SettingRow {
                                text: Texts.t("s_tag_high")
                                NumberInput { unit: "div"; value: win.config.stash.stand_out; least: 0; onEdited: number => win.changeStash("stand_out", number) }
                            }
                            SettingRow {
                                text: Texts.t("s_least")
                                NumberInput { unit: "ex"; value: win.config.stash.least; least: 0; onEdited: number => { if (number !== null) win.changeStash("least", number); } }
                            }
                            Fold {
                                Layout.fillWidth: true
                                text: Texts.t("s_grid")
                                Caption { Layout.fillWidth: true; text: Texts.t("grid_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                                SettingRow {
                                    text: Texts.t("s_tab")
                                    TextLine { Layout.preferredWidth: 200 * win.u; text: win.config.stash.tab; onEditingFinished: if (text !== win.config.stash.tab) win.changeStash("tab", text) }
                                }
                                Repeater {
                                    model: ["quad", "folder", "controller"]
                                    Tick {
                                        required property string modelData
                                        text: Texts.t("grid_" + modelData)
                                        checked: win.config.stash.layout[modelData]
                                        onToggled: win.changeStash("layout", Object.assign({}, win.config.stash.layout, { [modelData]: checked }))
                                    }
                                }
                                Repeater {
                                    model: ["left", "top", "cell"]
                                    SettingRow {
                                        id: shift
                                        required property string modelData
                                        text: Texts.t("shift_" + modelData)
                                        NumberInput { unit: "%"; value: win.config.stash.correction[shift.modelData]; onEdited: number => { if (number !== null) win.changeStash("correction", Object.assign({}, win.config.stash.correction, { [shift.modelData]: number })); } }
                                    }
                                }
                            }
                        }
                    }
                    Page {
                        name: "ai"
                        Caption { Layout.fillWidth: true; text: Texts.t("mcp_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                        Section { text: Texts.t("ai_gain") }
                        Caption { Layout.fillWidth: true; text: Texts.t("ai_gains"); size: 15; wrapMode: Text.Wrap }
                        Caption { Layout.fillWidth: true; text: Texts.t("ai_limits"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                        Section { text: Texts.t("ai_connect") }
                        Tick {
                            text: Texts.t("s_mcp")
                            checked: win.config.mcp
                            onToggled: win.changed("mcp", checked)
                        }
                        Caption { Layout.fillWidth: true; visible: win.config.mcp; text: Texts.t("mcp_how"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                        Repeater {
                            model: {
                                const program = win.system?.program ?? "devisio";
                                return [["mcp_command", "\"" + program + "\" mcp"],
                                    ["mcp_json", JSON.stringify({ mcpServers: { devisio: { command: program, args: ["mcp"] } } })],
                                    ["mcp_claude", "claude mcp add devisio -- \"" + program + "\" mcp"]];
                            }
                            RowLayout {
                                id: way
                                required property var modelData
                                visible: win.config.mcp
                                spacing: 6 * win.u
                                Caption { Layout.preferredWidth: 120 * win.u; text: Texts.t(way.modelData[0]) }
                                TextLine {
                                    id: line
                                    Layout.fillWidth: true
                                    readOnly: true
                                    Accessible.name: Texts.t(way.modelData[0])
                                    text: way.modelData[1]
                                    onTextChanged: cursorPosition = 0
                                }
                                ActionButton { text: Texts.t("copy"); onClicked: { line.selectAll(); line.copy(); } }
                            }
                        }
                        Section { text: Texts.t("ai_button") }
                        Caption { Layout.fillWidth: true; text: Texts.t("ai_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                        SettingRow {
                            text: Texts.t("s_provider")
                            Choice {
                                model: ["off", "claude_code", "claude", "chatgpt", "local"].map(value => ({ value: value, text: Texts.t("ai_" + value) }))
                                value: win.config.ai.provider
                                onEdited: value => win.changed("ai", { provider: value, model: "", url: "" })
                            }
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: win.aiProvider !== "off"
                            text: visible ? Texts.t("ai_about_" + win.aiProvider) : ""
                            size: 14
                            color: Theme.dim
                            wrapMode: Text.Wrap
                        }
                        component AiText: SettingRow {
                            id: aiRow
                            property string name
                            property alias placeholder: input.placeholderText
                            TextLine {
                                id: input
                                Layout.preferredWidth: 260 * win.u
                                text: win.config.ai[aiRow.name]
                                onEditingFinished: if (text.trim() !== win.config.ai[aiRow.name]) win.changed("ai", Object.assign({}, win.config.ai, { [aiRow.name]: text.trim() }))
                            }
                        }
                        AiText { visible: win.aiProvider === "local"; name: "url"; text: Texts.t("s_url"); placeholder: "http://127.0.0.1:11434/v1" }
                        AiText {
                            visible: win.aiProvider !== "off"
                            name: "model"
                            text: Texts.t("s_model")
                            placeholder: ({ claude_code: "claude-opus-5-6", claude: "claude-opus-5-6", chatgpt: "gpt-6.2-sol" })[win.aiProvider] ?? Texts.t("first_model")
                        }
                        SettingRow {
                            visible: ["claude", "chatgpt", "local"].includes(win.aiProvider)
                            text: Texts.t("s_key")
                            Caption { visible: win.hasKey; text: "✓ " + Texts.t("key_stored"); size: 14; color: Theme.good }
                            ActionButton { visible: win.hasKey; quiet: true; text: Texts.t("remove"); onClicked: win.request({ kind: "ai_key", provider: win.aiProvider, key: "" }) }
                            TextLine { id: key; visible: !win.hasKey; Layout.preferredWidth: 170 * win.u; echoMode: TextInput.Password }
                            ActionButton { visible: !win.hasKey; text: Texts.t("save"); enabled: key.text.trim() !== ""; onClicked: { win.request({ kind: "ai_key", provider: win.aiProvider, key: key.text.trim() }); key.clear(); } }
                        }
                    }
                    Page {
                        name: "profiles"
                        Section { text: Texts.t("s_profiles") }
                        RowLayout {
                            spacing: 6 * win.u
                            TextLine { id: profile; Layout.fillWidth: true; placeholderText: Texts.t("profile_name") }
                            ActionButton { text: Texts.t("save"); enabled: profile.text.trim() !== ""; onClicked: { win.request({ kind: "save_profile", name: profile.text.trim() }); profile.clear(); } }
                        }
                        Repeater {
                            model: win.profiles
                            SettingRow {
                                required property string modelData
                                text: modelData
                                ActionButton { quiet: true; text: Texts.t("load"); onClicked: win.request({ kind: "load_profile", name: modelData }) }
                                ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: win.request({ kind: "delete_profile", name: modelData }) }
                            }
                        }
                        Section { text: Texts.t("s_import") }
                        Caption { Layout.fillWidth: true; text: Texts.t("import_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
                        Repeater {
                            model: win.sources
                            SettingRow {
                                required property var modelData
                                text: modelData.name
                                ActionButton { text: Texts.t("import"); onClicked: win.request({ kind: "import_settings", path: modelData.path }) }
                            }
                        }
                        RowLayout {
                            spacing: 6 * win.u
                            TextLine { id: importPath; Layout.fillWidth: true; placeholderText: Texts.t("import_path") }
                            ActionButton { text: Texts.t("import"); enabled: importPath.text.trim() !== ""; onClicked: win.request({ kind: "import_settings", path: importPath.text.trim() }) }
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: win.imported !== null
                            wrapMode: Text.Wrap
                            color: win.imported?.problem ? Theme.warn : Theme.good
                            text: {
                                const done = win.imported;
                                if (!done)
                                    return "";
                                if (done.problem)
                                    return Texts.t(done.problem);
                                const parts = done.report.map(([name, count]) => Texts.t("i_" + name, count)).filter((text, i, all) => all.indexOf(text) === i);
                                return parts.length ? Texts.t("import_done", parts.join(", ")) : Texts.t("import_same");
                            }
                        }
                    }
                }
            }
        }
    }
}
