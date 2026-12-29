use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

const QML: &[&str] = &[
    "Main", "PriceWindow", "ItemCard", "PriceBox", "Offers", "Comparison", "SettingsWindow", "Frame", "Caption", "Rule", "Coin", "Money", "Outside", "Profiles", "ActionButton", "Tick", "NumberInput", "HotkeyInput",
    "Choice", "Dial", "SettingRow", "FilterRow", "ListingRow", "PriceTag",
    "Fold", "Trace", "TextLine", "CraftFold", "Rows", "Figure", "CompanionWindow", "MarketTab", "WatchTab", "SessionTab", "TimeBar", "WealthTab", "WealthChart", "ShareBar",
    "GearTab", "MapsTab", "AtlasView", "NotesTab", "StashLayer", "StashTab", "SalesTab", "YieldView", "PicturesTab", "PictureLayer",
    "AnointRow", "FoundRow", "RecentRow", "ThingRow", "ThingList", "ReworkFold", "SearchTab", "TextsTab", "TextsWindow", "Stopwatch", "HudLayer", "HudTab", "SpotMarks",
    "GuideTab", "StrategyView", "PluginsTab", "PluginRows", "NavEntry", "StartPage", "Hint", "WindowFrame", "WidgetLayer", "Widget", "WidgetsTab", "NoteEditor", "MapWindow",
    "Choose", "Moves", "BossView",
];

fn main() {
    let is_linux = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux");
    if is_linux {
        println!("cargo:rustc-link-lib=LayerShellQtInterface");
    }
    let single = ["Theme", "Texts"].map(|name| QmlFile::from(format!("qml/{name}.qml")).singleton(true));
    let files = QML.iter().map(|name| QmlFile::from(format!("qml/{name}.qml"))).chain(single);
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Devisio").qml_files(files));
    let builder = if is_linux { builder.qt_module("DBus") } else { builder };
    builder
        .qt_module("Quick")
        .qt_module("Widgets")
        .qrc_resources(["images/stone.png", "images/gold.png", "images/halo.png", "images/corner.png", "fonts/Cinzel.ttf", "fonts/AlegreyaSans-Regular.ttf", "fonts/AlegreyaSans-Bold.ttf", "icons/devisio.png", "icons/tray-color.png", "icons/tray-light.png", "icons/tray-dark.png"])
        .include_dir("cpp")
        .file("src/bridge.rs")
        .cpp_file("cpp/desktop.h")
        .cpp_file("cpp/desktop.cpp")
        .build();
}
