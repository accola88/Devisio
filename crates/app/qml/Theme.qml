pragma Singleton
import QtQuick

QtObject {
    /// `classic`, `epic` or `muted`.
    property string style: "classic"
    readonly property bool isEpic: style === "epic"
    readonly property bool isMuted: style === "muted"

    // Brown and gold, stone and bronze like the equipment in the game, or quiet greys
    function pick(classic: color, epic: color, muted: color): color { return isEpic ? epic : isMuted ? muted : classic; }

    readonly property color ground: pick("#0c0906", "#12110f", "#111110")
    /// The background of a window at its top.
    readonly property color top: pick("#1d150c", "#2d2a25", "#171615")
    readonly property color raised: pick("#1b140c", "#24221e", "#1d1c1a")
    readonly property color sunken: pick("#070504", "#0a0908", "#0a0a09")
    /// Behind a row that is chosen, below the cursor, and every other one.
    readonly property color chosen: pick("#33230f", "#3d3629", "#2b2926")
    readonly property color pointed: pick("#241a0e", "#2c2822", "#211f1d")
    readonly property color stripe: pick("#100b07", "#1a1816", "#161514")
    /// Behind texts right over the game.
    readonly property color shade: Qt.alpha(ground, 0.85)
    readonly property color edge: pick("#4b3a21", "#51462f", "#35322c")
    readonly property color gold: pick("#a88849", "#a98d58", "#8c7d60")
    readonly property color bright: pick("#ecd08d", "#ecd9a2", "#d8cbab")
    readonly property color text: pick("#d3c5a4", "#d2cbbb", "#c2bdb2")
    readonly property color dim: pick("#93835f", "#98907e", "#8b857a")
    readonly property color stat: "#9aa0ff"
    readonly property color rune: "#74bccb"
    readonly property color good: "#8fbf6a"
    readonly property color warn: "#e0a040"
    readonly property color bad: "#e06a50"

    /// The size of the text compared with the rest.
    property real textSize: 1

    readonly property string title: cinzel.name
    readonly property string body: regular.name

    readonly property FontLoader cinzel: FontLoader { source: "qrc:/qt/qml/Devisio/fonts/Cinzel.ttf" }
    readonly property FontLoader regular: FontLoader { source: "qrc:/qt/qml/Devisio/fonts/AlegreyaSans-Regular.ttf" }
    readonly property FontLoader bold: FontLoader { source: "qrc:/qt/qml/Devisio/fonts/AlegreyaSans-Bold.ttf" }

    function trend(change: real): color {
        return change >= 1 ? good : change <= -1 ? bad : dim;
    }

    /// The settings with the ratings of waystone modifiers in each profile.
    readonly property var profiles: ["map_ratings", "map_ratings_2", "map_ratings_3"]

    function rating(name: string): color {
        return { good: good, fine: dim, careful: warn, avoid: bad }[name] ?? text;
    }

    function damage(kind: string): color {
        return { physical: "#b9a98a", fire: bad, cold: rune, lightning: stat, chaos: "#c07ab8" }[kind] ?? text;
    }

    function rarity(name: string): color {
        return { Normal: "#d6d0c4", Magic: "#9aa0ff", Rare: "#f5ec7a", Unique: "#d0763a" }[name] ?? "#7cc7bf";
    }
}
