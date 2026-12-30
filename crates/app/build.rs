use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

const QML: &[&str] = &[
    "Main", "PriceWindow", "ItemCard", "PriceBox", "Offers", "Comparison", "SettingsWindow", "Frame", "Caption", "Rule", "Coin", "Money", "Outside", "Profiles", "ActionButton", "Tick", "NumberInput", "HotkeyInput",
    "Choice", "Dial", "SettingRow", "FilterRow", "ListingRow", "PriceTag",
    "Fold", "Trace", "TextLine", "CraftFold", "Rows", "Figure", "CompanionWindow", "MarketTab", "WatchTab", "SessionTab", "TimeBar", "WealthTab", "WealthChart", "ShareBar",
    "GearTab", "MapsTab", "AtlasView", "NotesTab", "StashLayer", "StashTab", "SalesTab", "YieldView", "PicturesTab", "PictureLayer",
    "AnointRow", "FoundRow", "RecentRow", "ThingRow", "ThingList", "ReworkFold", "SearchTab", "TextsTab", "TextsWindow", "Stopwatch", "HudLayer", "HudTab", "SpotMarks",
    "GuideTab", "StrategyView", "PluginsTab", "PluginRows", "NavEntry", "StartPage", "Hint", "WindowFrame", "Mover", "WidgetLayer", "Widget", "WidgetsTab", "NoteEditor", "MapWindow",
    "Choose", "Moves", "BossView",
];

/// The picture and the version that Windows shows for the program.
fn add_icon() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it"));
    let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets it");
    let numbers = format!("{},0", version.replace('.', ","));
    let values = [("FileDescription", "Devisio"), ("ProductName", "Devisio"), ("FileVersion", &version), ("ProductVersion", &version), ("OriginalFilename", "devisio.exe")];
    let values: String = values.iter().map(|(name, value)| format!("VALUE \"{name}\", \"{value}\"\n")).collect();
    let text = format!(
        "1 ICON \"icons/devisio.ico\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\n\
        BLOCK \"040904b0\"\nBEGIN\n{values}END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
    );
    let (source, object) = (out.join("devisio.rc"), out.join("devisio-icon.o"));
    std::fs::write(&source, text).expect("the folder of the build can be written");
    let status = std::process::Command::new("x86_64-w64-mingw32-windres").arg(&source).arg(&object).status();
    assert!(status.is_ok_and(|s| s.success()), "windres cannot make the icon");
    println!("cargo:rustc-link-arg-bins={}", object.display());
    // The linker of MinGW only looks for what it already knows to be missing, so Qt has to come last too
    for library in ["Widgets", "Quick", "Qml", "Gui", "Core"] {
        println!("cargo:rustc-link-arg-bins=-lQt6{library}");
    }
    println!("cargo:rerun-if-changed=icons/devisio.ico");
}

fn main() {
    let is_linux = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux");
    if is_linux {
        println!("cargo:rustc-link-lib=LayerShellQtInterface");
    }
    let single = ["Theme", "Texts"].map(|name| QmlFile::from(format!("qml/{name}.qml")).singleton(true));
    let files = QML.iter().map(|name| QmlFile::from(format!("qml/{name}.qml"))).chain(single);
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Devisio").qml_files(files));
    let builder = if is_linux { builder.qt_module("DBus") } else { builder.cpp_file("cpp/layer.h") };
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        add_icon();
    }
    builder
        .qt_module("Quick")
        .qt_module("Widgets")
        .qrc_resources(["images/stone.png", "images/gold.png", "images/halo.png", "images/corner.png", "fonts/Cinzel.ttf", "fonts/AlegreyaSans-Regular.ttf", "fonts/AlegreyaSans-Bold.ttf", "fonts/DevisioSigns.ttf", "icons/devisio.png", "icons/tray-color.png", "icons/tray-light.png", "icons/tray-dark.png"])
        .include_dir("cpp")
        .file("src/bridge.rs")
        .cpp_file("cpp/desktop.h")
        .cpp_file("cpp/desktop.cpp")
        .build();
}
