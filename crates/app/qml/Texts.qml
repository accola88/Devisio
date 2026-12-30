pragma Singleton
import QtQuick

/// The texts of the interface in every language, and how numbers and times are written.
QtObject {
    property string language: "en"
    /// The worth of a Chaos Orb in Exalted Orbs, or 0.
    property real chaos: 0
    /// The worth of other currencies in Exalted Orbs, as far as the exchange tells it.
    property var rates: ({})
    /// The files with the pictures of the currencies, by the name that the trade site has for them.
    property var icons: ({})
    /// The texts of `language` by their key, and the English ones for what a translation lacks. From `texts/*.json`.
    property var own: ({})
    property var english: ({})
    /// The languages by their code, each with its own name.
    readonly property var languages: [
        ["en", "English"], ["de", "Deutsch"], ["fr", "Français"], ["es", "Español"], ["pt", "Português (Brasil)"],
        ["ru", "Русский"], ["ja", "日本語"], ["ko", "한국어"], ["cmn-Hant", "繁體中文"]
    ]
    /// How numbers and dates are written.
    readonly property var region: Qt.locale({ pt: "pt_BR", "cmn-Hant": "zh_TW" }[language] ?? language)

    function t(key: string, value: var): string {
        const text = own[key] ?? english[key] ?? key;
        const values = value === undefined ? [] : Array.isArray(value) ? value : [value];
        return values.reduce((text, value, i) => text.split("%" + (i + 1)).join(value), text);
    }

    function number(value: real): string {
        const digits = Math.abs(value) < 10 ? 2 : Math.abs(value) < 100 ? 1 : 0;
        const text = String(Number(value.toFixed(digits)));
        return text.replace(".", region.decimalPoint);
    }

    /// A value of the character, such as a resistance in percent.
    function total(kind: string, value: real): string {
        const isPercent = ["fire", "cold", "lightning", "chaos", "speed"].includes(kind);
        return isPercent ? Math.round(value) + " %" : amount(Math.round(value));
    }

    /// The amount and the currency that players trade such a worth in. From two Chaos Orbs on, so that the price of a
    /// single one is told in Exalted Orbs.
    function coins(value: var): var {
        if (value.divine)
            return [value.divine, "div"];
        return chaos > 1 && Math.abs(value.exalted) >= 2 * chaos ? [value.exalted / chaos, "c"] : [value.exalted, "ex"];
    }

    function price(value: var): string {
        return value ? number(coins(value)[0]) + " " + coins(value)[1] : "–";
    }

    /// The same worth in the other currencies, as `{ kind, amount }`, with the most precious one first.
    function otherwise(value: var): var {
        if (!value || value.exalted <= 0)
            return [];
        const own = coins(value)[1];
        const all = Object.assign({}, rates, { ex: 1, c: chaos }, value.divine ? { div: value.exalted / value.divine } : {});
        return Object.entries(all).filter(([kind, rate]) => kind !== own && rate > 0 && value.exalted / rate >= 0.01)
            .sort((a, b) => b[1] - a[1]).map(([kind, rate]) => ({ kind: kind, amount: value.exalted / rate }));
    }

    /// As short as possible, for a mark on a single cell.
    function brief(value: var): string {
        if (!value)
            return "";
        const [amount, coin] = coins(value);
        const digits = amount < 10 ? 1 : 0;
        const text = String(Number(amount.toFixed(digits)));
        return text.replace(".", region.decimalPoint) + coin[0];
    }

    /// The price of a thing in a list, or what is still missing.
    function quote(found: var): string {
        if (!found)
            return "";
        return found.price ? (found.reliability === "low" ? "≈ " : "") + price(found.price) : t("st_" + found.state);
    }

    /// The price of several pieces. The worth of a Divine Orb is taken from the prices, when they have it.
    function times(value: var, count: real, quotes: var): var {
        const rate = value.divine ? value.exalted / value.divine : quotes["ITEM::Divine Orb"]?.price?.exalted;
        return inDivines(value.exalted * count, rate);
    }

    /// The experience in an area in percent. Above level 70 the formula is not measured.
    function estimate(percent: real, area: int): string {
        return (area > 70 && percent < 99.5 ? "≈" : "") + Math.round(percent);
    }

    function clock(seconds: real): string {
        const two = n => String(Math.floor(n) % 60).padStart(2, "0");
        return (seconds >= 3600 ? Math.floor(seconds / 3600) + ":" : "") + two(seconds / 60) + ":" + two(seconds);
    }

    /// What most items like it were sold for, in the coin of the price, so that all three can be compared.
    function range(results: var): string {
        const [whole, coin] = coins(results.fair), [low, high] = results.sold_for.map(p => number(p.exalted / results.fair.exalted * whole));
        return t("sold_for", [low, high + " " + coin]);
    }

    /// How much less the item would cost without a modifier.
    function difference(worth: var): string {
        if (!worth?.price)
            return worth ? "?" : "";
        const [whole, coin] = coins(worth.with), less = worth.price.exalted / worth.with.exalted * whole;
        return less <= 0 ? "+0" : (worth.is_sure ? "+" : "≈ +") + number(less) + " " + coin;
    }

    /// What the item would cost without a modifier, and how much that matters.
    function without(worth: var): string {
        if (!worth)
            return "";
        if (!worth.price)
            return t("value_unknown");
        // In the coin of the whole price, so that both can be compared, unless that leaves next to nothing
        const [whole, coin] = coins(worth.with), left = worth.without.exalted / worth.with.exalted * whole;
        const rest = left < 0.1 ? price(worth.without) : number(left) + " " + coin;
        const kind = worth.price.exalted <= 0 ? "value_none" : worth.price.exalted >= worth.with.exalted / 2 ? "value_much" : "value_less";
        return (worth.is_sure ? "" : "≈ ") + t(kind, [rest, price(worth.with)]);
    }

    /// The address of a file, whose name can hold any sign.
    function fileUrl(path: string): string {
        return "file://" + path.split("/").map(encodeURIComponent).join("/");
    }

    /// What an action in the settings file of the game does.
    function gameAction(name: string): string {
        if (english["ga_" + name])
            return t("ga_" + name);
        const numbered = name.match(/^use_(bound|temporary)_skill(\d+)$|^use_flask_in_slot(\d+)$/);
        if (numbered)
            return numbered[3] ? t("ga_flask", numbered[3]) : t("ga_skill", numbered[2]);
        return name.replace(/_/g, " ");
    }

    /// Whether the user asks clearly too little (1) or too much (-1) for an item of the stash. Uncertain prices say nothing.
    function offer(item: var): int {
        if (!item.asked || !item.price || item.reliability === "low")
            return 0;
        return item.asked.exalted < item.quick.exalted * 0.7 ? 1 : item.asked.exalted > item.high.exalted * 1.5 ? -1 : 0;
    }

    /// Large numbers with a separator, small ones like prices.
    function amount(value: real): string {
        return value < 1000 ? number(value) : Math.round(value).toString().replace(/\B(?=(\d{3})+$)/g, region.groupSeparator);
    }

    function inDivines(exalted: real, rate: var): var {
        return { exalted: exalted, divine: rate && Math.abs(exalted) >= rate ? exalted / rate : null };
    }

    function change(percent: real): string {
        return (percent > 0 ? "+" : "") + number(percent) + " %";
    }

    /// The end of an hour of trades that began at this time, with the day unless it is recent.
    function traded(start: real): string {
        const end = start + 3600;
        return Date.now() / 1000 - end > 12 * 3600 ? moment(end) : new Date(end * 1000).toLocaleTimeString(region, "HH:mm");
    }

    function moment(time: real): string {
        return new Date(time * 1000).toLocaleString(region, t("date_format"));
    }

    function duration(seconds: real): string {
        const minutes = Math.floor(seconds / 60);
        return Math.floor(minutes / 60) + ":" + String(minutes % 60).padStart(2, "0");
    }

    /// The name that the trade site has for a currency.
    function kind(name: string): string {
        return { ex: "exalted", div: "divine", c: "chaos" }[name] ?? name;
    }

    function icon(name: string): string {
        const file = icons[kind(name)];
        return file ? fileUrl(file) : "";
    }

    function currency(name: string): string {
        return { exalted: "ex", divine: "div" }[name] ?? name;
    }

    function age(seconds: real): string {
        const units = ["u_minutes", "u_hours", "u_days"].map(key => t(key));
        if (seconds < 3600)
            return Math.max(1, Math.round(seconds / 60)) + " " + units[0];
        if (seconds < 172800)
            return Math.round(seconds / 3600) + " " + units[1];
        return Math.round(seconds / 86400) + " " + units[2];
    }
}
