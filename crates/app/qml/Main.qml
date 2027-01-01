import QtQuick
import Devisio
import Devisio.Native

Item {
    id: root

    property var config: null
    property var leagues: []
    property bool connected: false
    property var system: null
    /// Whether there is a newer version of Devisio.
    property var update: null
    /// The AI providers with a stored key.
    property var aiKeys: []
    /// Off, Devisio leaves the hotkeys to the game. It is always on after a start.
    property bool on: true
    /// The user's picture over the game, and the one before that the hotkey shows again.
    property string picture
    property string lastPicture
    property var pictures: null
    /// The known prices of single things, by their id.
    property var quotes: ({})
    /// The search text that was copied last.
    property string copied
    /// The user looks at a window of Devisio in front of the game.
    readonly property bool covered: [settings.item, companion.item].some(w => w?.visible && (w.active || w.overGame) && [undefined, Desktop.nameOf(w.screen.name, w.screen.virtualX, w.screen.virtualY)].includes(Desktop.game.monitor))
    readonly property string status: !on ? "off" : connected ? "game_on" : "game_off"
    readonly property var monitors: Qt.application.screens.map(s => {
        const name = Desktop.nameOf(s.name, s.virtualX, s.virtualY);
        return { name: name, text: name + (s.model ? "  " + s.model : "") };
    })

    /// The size of the interface on a monitor: the user's choice, or one that fits its height.
    function scaleFor(monitor: string, height: real): real {
        return config?.scales[monitor] ?? backend.fittingScale(height);
    }

    /// The part of a monitor with the picture of the game, without the black bars that gamescope can add.
    function gameArea(monitor: string, aspect: real): rect {
        const game = Desktop.game, screen = Qt.application.screens.find(s => Desktop.nameOf(s.name, s.virtualX, s.virtualY) === monitor) ?? Qt.application.screens[0];
        let area = game.monitor === monitor ? Qt.rect(game.x, game.y, game.width, game.height) : Qt.rect(0, 0, screen.width, screen.height);
        // The picture can also fill the window even when that distorts it
        if (aspect > 0 && !system?.stretched) {
            const width = Math.min(area.width, area.height * aspect), height = width / aspect;
            area = Qt.rect(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height);
        }
        return area;
    }

    /// Leaves the price of the item from the game where it lies.
    function tagItem() {
        const window = price.item, at = window.cursor;
        const traded = window.insight?.traded, found = window.isPaid ? traded.stack ?? traded.price : window.results?.stack ?? window.results?.fair;
        if (!found || window.isReworked || !at?.in_stash || !config.stash.marks || config.off.includes("stash"))
            return;
        const isRough = (window.isPaid ? traded.reliability : window.results?.reliability) === "low";
        const known = { kind: "remember", x: at.x, y: at.y, price: found, is_rough: isRough, league: window.isPaid ? null : window.results.league };
        if (JSON.stringify(known) !== remembered) {
            remembered = JSON.stringify(known);
            send(known);
        }
    }

    /// The price that was remembered last, so that none is sent twice.
    property string remembered

    /// The side of a cell in a normal tab, as a part of the height of the game.
    readonly property real cell: 52.5 / 1080

    function send(request: var) {
        backend.send(JSON.stringify(request));
    }

    function change(name: string, value: var) {
        config = Object.assign({}, config, { [name]: value });
        settings.item.problem = "";
        send({ kind: "save", config: config });
        if (price.item.visible && ["placement", "monitor", "side"].includes(name))
            price.item.open(null);
    }

    /// The widgets that the user can have. Each shows a module, and only the stopwatch is one by itself.
    readonly property var widgets: widgetNames ? widgetNames.split(",") : []
    // As a text, since a new list with the same names would make all widgets anew, also the one the user writes in
    readonly property string widgetNames: {
        if (!config || config.off.includes("widgets"))
            return "";
        const sheets = (companion.item?.journal?.notes ?? [{ id: 1 }]).map(n => n.id === 1 ? "notes" : "notes" + n.id);
        return (config.off.includes("notes") ? [] : sheets).concat(["stopwatch", "session", "overview", "wealth", "search", "pictures", "texts"].filter(name => !config.off.includes(name === "overview" ? "session" : name))).join(",");
    }
    /// The settings of the widgets. A new sheet of notes begins like the first one, a bit lower.
    readonly property var placed: {
        const own = config?.widgets ?? {}, first = own.notes;
        return widgets.reduce((all, name, i) => Object.assign(all, { [name]: own[name] ?? Object.assign({}, first, { shown: false, hidden: false, key: "", locked: false, x: 1, y: Math.min(1, 0.3 + 0.12 * i) }) }), Object.assign({}, own));
    }

    function changeWidget(name: string, changes: var) {
        change("widgets", Object.assign({}, config.widgets, { [name]: Object.assign({}, placed[name], changes) }));
        // Without the game, or behind a window, it would only show up later
        if (changes.shown && (!connected || covered))
            overlay.item.arranging = true;
    }

    function titleOf(name: string): string { return overlay.item?.titleOf(name) ?? ""; }

    function togglePicture() {
        const files = pictures?.files ?? [];
        if (picture)
            picture = "";
        else if (files.length > 0)
            showPicture(files.includes(lastPicture) ? lastPicture : files[0]);
        else
            openCompanion("pictures");
    }

    function showPicture(name: string) {
        picture = name;
        if (name)
            lastPicture = name;
    }

    /// Puts a text into the clipboards of the game and of the desktop.
    function copyText(text: string) {
        send({ kind: "copy", text: text });
        clipboard.text = text;
        clipboard.selectAll();
        clipboard.copy();
        copied = text;
    }

    /// Tells about goods that reached the price the user waits for. Each alarm rings once.
    function ringAlarms(market: var) {
        // Old prices tell nothing, for example while the first ones load after a pause
        if (config.off.includes("market") || !market.time || Date.now() / 1000 - market.time > 3 * 3600)
            return;
        const rung = config.alarms.filter(alarm => {
            const goods = market.goods.find(g => g.id === alarm.name);
            // One from another league waits until the user goes back there
            // One mistaken deal must not use up the alarm
            return goods && !goods.is_rough && (!alarm.league || alarm.league === market.league) && (alarm.above ? goods.price.exalted >= alarm.exalted : goods.price.exalted <= alarm.exalted);
        });
        if (rung.length === 0)
            return;
        change("alarms", config.alarms.filter(alarm => !rung.includes(alarm)));
        const lines = rung.map(alarm => market.goods.find(g => g.id === alarm.name)).map(g => g.name + ": " + Texts.price(g.price));
        Desktop.notify(Texts.t("alarm_title"), lines.join("\n"));
        companion.item.notice = Texts.t("alarm_title") + ": " + lines.join(", ");
    }

    /// Here, since `layer` means something else inside of a Loader.
    function clearMarks() {
        remembered = "";
        layer.item.clear();
    }

    /// Told once for each start of the game.
    property bool isWarned: false
    function warnOfFullscreen() {
        if (!isWarned)
            Desktop.notify("Devisio", Texts.t("n_fullscreen"));
        isWarned = true;
    }

    function openSettings() {
        settings.item.present();
    }

    function openCompanion(tab: string) {
        if (tab)
            companion.item.tab = tab;
        companion.item.present();
    }

    function handle(event: var) {
        const window = price.item;
        switch (event.kind) {
        case "config":
            config = event.config;
            price.active = settings.active = companion.active = layer.active = over.active = hud.active = texts.active = overlay.active = maps.active = true;
            // What they show comes with the overview
            if (Object.values(config.widgets).some(w => w.shown) && !companion.item.journal)
                send({ kind: "companion" });
            if (event.first_start) {
                settings.item.page = "start";
                openSettings();
            }
            break;
        case "leagues":
            leagues = event.leagues;
            break;
        case "system":
            system = event;
            break;
        case "update":
            update = event;
            break;
        case "game":
            connected = event.connected;
            if (connected && system?.overlay === "windows" && system.display === "fullscreen")
                warnOfFullscreen();
            if (!connected) {
                isWarned = false;
                layer.item.clear();
                maps.item.hide();
                picture = "";
                if (window.overGame)
                    window.hide();
            }
            break;
        case "league_changed":
            remembered = "";
            window.leaveLeague();
            break;
        case "item":
            remembered = "";
            maps.item.hide();
            window.showItem(event);
            tagItem();
            break;
        case "map":
            // The settings can change the ratings as well
            if (maps.item.visible || event.is_new) {
                if (window.overGame)
                    window.hide();
                maps.item.present(event);
            }
            break;
        case "insight":
            if (window.item) {
                window.insight = event.insight;
                tagItem();
            }
            break;
        case "bad_item":
            window.showProblem(Texts.t(event.problem, event.detail), event.cursor);
            break;
        case "searching":
        case "advising":
            window.searching = true;
            window.advising = event.kind === "advising";
            window.advice = null;
            window.problem = "";
            break;
        case "advice":
            window.advice = event;
            window.filters = event.filters;
            window.changed = false;
            break;
        case "narrowed":
            window.takeNarrowed(event.filters);
            break;
        case "ai_keys":
            aiKeys = event.providers;
            break;
        case "reworked":
            window.showReworked(event);
            break;
        case "spots":
            if (event.mode && window.overGame)
                window.hide();
            layer.item.markSpots(event);
            break;
        case "quotes":
            quotes = event.quotes;
            break;
        case "quotes_wait":
            if (layer.item.spots)
                layer.item.say(Texts.t(event.problem, event.detail));
            else
                companion.item.notice = Texts.t(event.problem, event.detail);
            break;
        case "found":
            companion.item.found = { text: event.text, things: event.things.concat(event.anoints) };
            break;
        case "import_sources":
            settings.item.sources = event.sources;
            break;
        case "imported":
            settings.item.imported = event;
            break;
        case "results":
            window.searching = false;
            window.isOutdated = false;
            window.results = event;
            tagItem();
            break;
        case "search_failed":
            window.showFailure(Texts.t(event.problem, event.detail));
            break;
        case "hotkey_problem":
            settings.item.problem = Texts.t(event.problem, event.hotkey);
            settings.item.page = "keys";
            openSettings();
            break;
        case "save_failed":
            settings.item.problem = Texts.t("save_failed", event.detail);
            openSettings();
            break;
        case "icons":
            Texts.icons = event.files;
            break;
        case "journal":
            companion.item.journal = event;
            break;
        case "market":
            companion.item.market = event;
            Texts.chaos = event.chaos ?? 0;
            const rateOf = name => event.goods.find(goods => goods.id === name)?.price.exalted ?? 0;
            Texts.rates = { div: event.divine ?? 0, annul: rateOf("Orb of Annulment"), vaal: rateOf("Vaal Orb") };
            ringAlarms(event);
            break;
        case "stash":
            companion.item.stash = event;
            layer.item.stash = event;
            break;
        case "value":
            if (window.asking === event.index) {
                window.values = Object.assign({}, window.values, { [event.index]: event });
                window.asking = -1;
            }
            break;
        case "recent":
            companion.item.recent = event.items;
            break;
        case "pictures":
            pictures = event;
            if (!event.files.includes(picture))
                picture = "";
            break;
        case "marks":
            // The hint belongs to the price that the window shows
            if ((event.grid || event.note && event.note !== "marks_press") && window.overGame)
                window.hide();
            layer.item.mark(event);
            break;
        case "suggestions":
            companion.item.suggestions = event.texts;
            break;
        case "not_typed":
            layer.item.tell(Texts.t("not_typed"));
            break;
        case "tab_counted": {
            const unknown = event.unread.filter(name => name === null).length;
            const names = event.unread.filter(name => name !== null), most = 5;
            const unread = names.slice(0, most).concat(names.length > most ? ["+" + (names.length - most)] : [], unknown ? [unknown + " × ?"] : []);
            layer.item.tell([Texts.t("tab_counted", event.taken)].concat(unread.length ? [Texts.t("tab_unread", unread.join(", "))] : []).join("\n"));
            break;
        }
        case "waystones":
            layer.item.showDangers(event.marks);
            break;
        case "tags":
            layer.item.show(event);
            break;
        case "touched":
            layer.item.touched(event.at, event.stays);
            if (config.close_on_leave) {
                maps.item.hide();
                if (window.visible && window.overGame)
                    window.hide();
            }
            break;
        case "price_history":
            companion.item.history = event;
            break;
        case "gear":
            companion.item.gear = event;
            break;
        case "guide":
            companion.item.guide = event;
            break;
        case "plugins":
            companion.item.plugins = event;
            break;
        case "plugin_rows":
            window.addRows(event);
            break;
        case "notice":
            companion.item.notice = Texts.t("n_" + event.notice, event.detail);
            break;
        case "command":
            if (event.command === "quit")
                Qt.quit();
            else if (event.command === "companion")
                openCompanion("");
            else if (event.command === "overview") {
                const open = companion.item;
                // On Windows it can also be open behind the game, or minimized
                if (open?.visible && (!Desktop.fitsWindows || open.overGame || open.active))
                    open.hide();
                else
                    openCompanion("");
            } else if (event.command === "picture")
                togglePicture();
            else if (event.command === "stopwatch") {
                watch.toggle();
                // Otherwise nothing would show that it runs
                if (!placed.stopwatch.shown || placed.stopwatch.hidden)
                    changeWidget("stopwatch", { shown: true, hidden: false });
            }
            else if (event.command === "reset_stopwatch")
                watch.reset();
            else if (event.command === "texts")
                texts.item.toggle();
            else if (event.command === "widgets") {
                if (!overlay.item.arranging && !companion.item.journal)
                    send({ kind: "companion" });
                if (widgets.length > 0 && on)
                    overlay.item.toggle();
            } else if (event.command.startsWith("widget:")) {
                const name = event.command.slice(7);
                if (widgets.includes(name) && placed[name].shown && on)
                    changeWidget(name, { hidden: !placed[name].hidden });
            } else if (event.command === "settings")
                openSettings();
            else if (event.command === "update") {
                settings.item.page = "general";
                openSettings();
            }
            else if (window.visible)
                window.hide();
            else
                window.open(null);
            break;
        }
    }

    /// The settings arrive anew with every change, and the texts only follow the language.
    readonly property string language: config?.language ?? "en"
    Binding { target: Texts; property: "language"; value: root.language }
    Binding { target: Texts; property: "own"; value: JSON.parse(backend.texts(root.language)) }
    Binding { target: Texts; property: "english"; value: JSON.parse(backend.texts("en")) }

    Binding { target: Theme; property: "style"; value: root.config?.theme ?? "classic" }
    Binding { target: Theme; property: "textSize"; value: root.config?.text_size ?? 1 }

    Backend {
        id: backend
        onHappened: json => root.handle(JSON.parse(json))
        Component.onCompleted: start()
    }

    Stopwatch { id: watch }

    // The only thing in QML that can copy a text
    TextEdit { id: clipboard; visible: false; textFormat: TextEdit.PlainText }

    // Created once the settings are known
    Loader {
        id: price
        active: false
        sourceComponent: PriceWindow {
            config: root.config
            scaleFor: root.scaleFor
            gameArea: root.gameArea
            onRequest: request => root.send(request)
            onOpenSettings: root.openSettings()
            onOpenCompanion: root.openCompanion("")
            quotes: root.quotes
            onChangedSetting: (name, value) => root.change(name, value)
        }
    }
    Loader {
        id: layer
        active: false
        sourceComponent: StashLayer {
            covered: root.covered || !Desktop.inView
            config: root.config
            scaleFor: root.scaleFor
            gameArea: root.gameArea
            cellShare: root.cell
            cover: price.item?.visible && price.item.overGame ? price.item.frameArea : Qt.rect(0, 0, 0, 0)
            quotes: root.quotes
        }
    }
    Loader {
        id: over
        active: false
        sourceComponent: PictureLayer {
            settings: root.config.pictures
            gameArea: root.gameArea
            source: Desktop.inView && root.picture && !root.config.off.includes("pictures") ? Texts.fileUrl(root.pictures.folder + "/" + root.picture) : ""
        }
    }
    Loader {
        id: hud
        active: false
        sourceComponent: HudLayer {
            settings: root.config.hud
            scaleFor: root.scaleFor
            gameArea: root.gameArea
            place: companion.item?.journal?.session.place ?? null
            readonly property var guide: !root.config.off.includes("guide") && root.config.guide.over_game ? companion.item?.guide ?? null : null
            steps: guide?.is_here && !guide.arena ? guide.now.map(number => guide.steps[number]) : []
            moves: guide?.arena?.moves ?? []
            on: root.on && root.connected && Desktop.inView
            withValues: !root.config.off.includes("hud")
        }
    }
    Loader {
        id: texts
        active: false
        sourceComponent: TextsWindow {
            config: root.config
            scaleFor: root.scaleFor
            gameArea: root.gameArea
            onChosen: index => root.send({ kind: "type", index: index })
            onEdited: root.openCompanion("texts")
        }
    }
    Loader {
        id: maps
        active: false
        sourceComponent: MapWindow {
            config: root.config
            scaleFor: root.scaleFor
            gameArea: root.gameArea
            onChanged: (name, value) => root.change(name, value)
            onPriced: root.send({ kind: "price_map" })
        }
    }
    component Widgets: WidgetLayer {
        config: root.config
        scaleFor: root.scaleFor
        gameArea: root.gameArea
        offered: root.widgets
        placed: root.placed
        quotes: root.quotes
        found: companion.item?.found ?? null
        pictures: root.pictures
        stopwatch: watch
        journal: companion.item?.journal ?? null
        journalAt: companion.item?.journalAt ?? 0
        market: companion.item?.market ?? null
        on: root.on
        connected: root.connected
        covered: root.covered || !Desktop.inView
        onEdited: (name, changes) => root.changeWidget(name, changes)
        onChanged: (name, value) => root.change(name, value)
        onRequest: request => root.send(request)
        onChosen: index => root.send({ kind: "type", index: index })
    }
    Loader {
        id: overlay
        active: false
        sourceComponent: Widgets {}
    }
    // On Windows each widget has a window of its own, since one around all of them would cover most of the game. Only while the
    // user moves them they lie in one.
    Repeater {
        model: Desktop.fitsWindows && overlay.active ? root.widgets : []
        Loader {
            id: alone
            required property string modelData
            active: root.placed[modelData].shown
            sourceComponent: Widgets {
                offered: [alone.modelData]
                isAlone: true
                covered: root.covered || !Desktop.inView || (overlay.item?.arranging ?? false)
            }
        }
    }
    Loader {
        id: companion
        active: false
        sourceComponent: CompanionWindow {
            config: root.config
            scaleFor: root.scaleFor
            pictures: root.pictures
            picture: root.picture
            onShowPicture: name => root.showPicture(name)
            quotes: root.quotes
            copied: root.copied
            onCopy: text => root.copyText(text)
            onRequest: request => root.send(request)
            onChanged: (name, value) => root.change(name, value)
            onOpenSettings: root.openSettings()
            widgets: root.widgets
            placed: root.placed
            titleOf: root.titleOf
            keyWarning: key => settings.item?.warningOf(key) ?? ""
            onChangeWidget: (name, changes) => root.changeWidget(name, changes)
            onArrangeWidgets: root.handle({ kind: "command", command: "widgets" })
        }
    }
    Loader {
        id: settings
        active: false
        sourceComponent: SettingsWindow {
            config: root.config
            widgetKeys: root.widgets.filter(name => root.placed[name].shown && root.placed[name].key).map(name => [root.placed[name].key, root.titleOf(name)])
            scaleFor: root.scaleFor
            leagues: root.leagues
            connected: root.connected
            status: root.status
            system: root.system
            update: root.update
            aiKeys: root.aiKeys
            onChanged: (name, value) => root.change(name, value)
            onPreview: root.send({ kind: "preview" })
            onCleared: root.clearMarks()
            profiles: companion.item?.journal?.profiles ?? []
            onRequest: request => root.send(request)
            // What the overview has already stays as the user left it
            onVisibleChanged: if (visible) { if (!companion.item.journal) root.send({ kind: "companion" }); root.send({ kind: "find_settings" }); }
        }
    }

    readonly property var tray: {
        if (!config)
            return null;
        const pick = (field, options) => options.map(([value, text]) => ({
            name: JSON.stringify([field, value]), text: text, checked: config[field] === value
        }));
        const onMonitor = config.placement === "monitor";
        const places = [{ name: '["placement","game"]', text: Texts.t("in_game"), checked: !onMonitor }].concat([{ name: "", text: Texts.t("other_monitor") }].concat(monitors).map(m => ({
            name: JSON.stringify(["monitor", m.name]), text: m.name ? Texts.t("on", m.text) : m.text, checked: onMonitor && config.monitor === m.name
        })));
        const sizes = monitors.map(m => ({
            text: m.text,
            entries: [{ name: JSON.stringify(["size", m.name, null]), text: Texts.t("automatic"), checked: config.scales[m.name] === undefined }]
                .concat([0.8, 1, 1.25, 1.5, 1.75, 2].map(size => ({
                    name: JSON.stringify(["size", m.name, size]), text: Math.round(size * 100) + " %", checked: config.scales[m.name] === size
                })))
        }));
        return {
            icon: config.tray_icon,
            tooltip: "Devisio – " + Texts.t(status),
            entries: [
                ...(update?.wanted ? [{ name: "update", text: Texts.t("u_tray", update.wanted) + " …" }, {}] : []),
                { name: "power", text: Texts.t("active"), checked: on },
                {},
                { name: "companion", text: Texts.t("companion") + " …" },
                ...(widgets.length > 0 ? [{ name: "widgets", text: Texts.t("m_widgets") + " …" }] : []),
                { text: Texts.t("settings"), entries: [
                    { name: "settings", text: Texts.t("all_settings") + " …" },
                    {},
                    { text: Texts.t("s_language"), entries: pick("language", Texts.languages) },
                    { text: Texts.t("s_theme"), entries: pick("theme", ["classic", "epic", "muted"].map(v => [v, Texts.t("theme_" + v)])) },
                    { text: Texts.t("s_place"), entries: places },
                    { text: Texts.t("size"), entries: sizes },
                    { text: Texts.t("s_league"), entries: pick("league", [["", Texts.t("current_league")]].concat(leagues.map(l => [l, l]))) },
                    { text: Texts.t("s_sellers"), entries: pick("sellers", ["instant", "online", "any"].map(v => [v, Texts.t(v)])) }
                ] },
                {},
                { name: "quit", text: Texts.t("quit") }
            ]
        };
    }
    onTrayChanged: if (tray) Desktop.setTray(tray.icon, tray.tooltip, tray.entries, on)

    function choose(name: string) {
        if (name === "power") {
            on = !on;
            send({ kind: "power", on: on });
            if (!on) {
                price.item.hide();
                maps.item.hide();
                layer.item.clear();
                picture = "";
            }
        } else if (name === "preview") {
            send({ kind: "preview" });
        } else if (name === "quit") {
            // The engine stores the open map first and answers with the command
            send({ kind: "quit" });
        } else if (!name.startsWith("[")) {
            handle({ kind: "command", command: name });
        } else {
            const [field, value, size] = JSON.parse(name);
            if (field === "size") {
                const scales = Object.assign({}, config.scales);
                delete scales[value];
                change("scales", size === null ? scales : Object.assign(scales, { [value]: size }));
            } else {
                change(field, value);
                if (field === "monitor")
                    change("placement", "monitor");
            }
        }
    }

    Connections {
        target: Desktop
        function onTrayChosen(name: string) { root.choose(name); }
        function onCovered() { root.warnOfFullscreen(); }
        // The other windows come back with the game, but the price belongs to what the user just did there
        function onInViewChanged() {
            if (Desktop.inView)
                return;
            [price.item, maps.item, texts.item].filter(w => w?.visible && (w !== price.item || w.overGame)).forEach(w => w.hide());
        }
    }
}
