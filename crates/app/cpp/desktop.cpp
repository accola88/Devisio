#include "desktop.h"
#include <QApplication>
#include <QCursor>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryFile>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QPainter>
#include <QQuickWindow>
#include <QScreen>
#include <QStyleHints>
#include <QTimer>
#include <QtQml>
#ifdef Q_OS_LINUX
#include <LayerShellQt/Window>
#include <QDBusConnection>
#include <QDBusMessage>
#else
#include "layer.h"
#endif
#ifdef Q_OS_WIN
#include <windows.h>
#endif
#ifdef __GLIBC__
#include <malloc.h>
#endif

#ifdef Q_OS_LINUX
/// Runs inside KWin and tells where the game is, whenever that changes.
static const char *const watcher = R"(
const isGame = w => /^(gamescope|steam_app_2694490)$/i.test(String(w.resourceClass)) && w.normalWindow;
const send = data => callDBus("SERVICE", "/Devisio", "org.devisio.Desktop", "gameMoved", JSON.stringify(data));
function tell(w) {
  const r = w.clientGeometry, o = w.output.geometry;
  send({ monitor: w.output.name, x: r.x - o.x, y: r.y - o.y, width: r.width, height: r.height });
}
function watch(w) {
  if (!isGame(w)) return;
  w.clientGeometryChanged.connect(() => tell(w));
  w.outputChanged.connect(() => tell(w));
  tell(w);
}
workspace.windowList().forEach(watch);
workspace.windowAdded.connect(watch);
workspace.windowRemoved.connect(w => { if (isGame(w)) send({}); });
)";

static QDBusMessage scripting(const char *method, const QVariantList &arguments = {}) {
  auto call = QDBusMessage::createMethodCall("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", method);
  call.setArguments(arguments);
  return QDBusConnection::sessionBus().call(call, QDBus::Block, 1000);
}

static bool isKde() { return qgetenv("XDG_CURRENT_DESKTOP").contains("KDE"); }
#endif

static bool isLayer() { return qgetenv("DEVISIO_OVERLAY") == "layer"; }

/// Whether the mask of a window cuts off its picture too, and not only its input.
static bool cutsPicture() { return QGuiApplication::platformName() == "xcb" || QGuiApplication::platformName() == "windows"; }

Desktop::~Desktop() {
#ifdef Q_OS_LINUX
  if (isKde())
    scripting("unloadScript", {"devisio"});
#endif
}

void Desktop::gameMoved(const QString &json) {
  game = QJsonDocument::fromJson(json.toUtf8()).object().toVariantMap();
  emit gameChanged();
}

Desktop::Desktop() {
#ifdef Q_OS_LINUX
  auto bus = QDBusConnection::sessionBus();
  QTemporaryFile script;
  // In a Flatpak, KWin sees only this folder under the same path
  if (const auto id = qEnvironmentVariable("FLATPAK_ID"); !id.isEmpty())
    script.setFileTemplate(qEnvironmentVariable("XDG_RUNTIME_DIR") + "/app/" + id + "/devisio-XXXXXX");
  if (isKde() && bus.registerObject("/Devisio", this, QDBusConnection::ExportScriptableSlots) && script.open()) {
    script.write(QByteArray(watcher).replace("SERVICE", bus.baseService().toUtf8()));
    script.close();
    scripting("unloadScript", {"devisio"});
    scripting("loadScript", {script.fileName(), "devisio"});
    // Answers once KWin has read the file, which goes away here
    scripting("start");
  }
#endif
  tray.setContextMenu(&menu);
  connect(&tray, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
    if (reason != QSystemTrayIcon::Context)
      emit trayChosen(reason == QSystemTrayIcon::MiddleClick ? "power" : "settings");
  });
}

/// The head in the wanted colour, faint while Devisio is switched off.
static QIcon trayIcon(QString name, bool on) {
  if (name != "color" && name != "light" && name != "dark")
    name = QGuiApplication::styleHints()->colorScheme() == Qt::ColorScheme::Light ? "dark" : "light";
  const QPixmap head(":/qt/qml/Devisio/icons/tray-" + name + ".png");
  QPixmap faint(head.size());
  faint.fill(Qt::transparent);
  QPainter painter(&faint);
  painter.setOpacity(on ? 1 : 0.4);
  painter.drawPixmap(0, 0, head);
  painter.end();
  // The tray picks one of these. Made here, since a small one it makes itself is rough
  QIcon icon;
  for (const int size : {16, 22, 24, 32, 44, 48, 64, 128})
    icon.addPixmap(faint.scaled(size, size, Qt::KeepAspectRatio, Qt::SmoothTransformation));
  return icon;
}

void Desktop::setTray(const QString &icon, const QString &tooltip, const QVariantList &entries, bool on) {
  const auto draw = [this, icon, on] { tray.setIcon(trayIcon(icon, on)); };
  draw();
  disconnect(schemeWatch);
  schemeWatch = connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this, draw);
  tray.setToolTip(tooltip);
  const auto old = menu.findChildren<QMenu *>(Qt::FindDirectChildrenOnly);
  menu.clear();
  qDeleteAll(old);
  fill(&menu, entries);
  tray.show();
}

void Desktop::notify(const QString &title, const QString &text) {
  tray.showMessage(title, text, QIcon(":/qt/qml/Devisio/icons/devisio.png"), 20000);
}

void Desktop::fill(QMenu *parent, const QVariantList &entries) {
  for (const QVariant &entry : entries) {
    const QVariantMap map = entry.toMap();
    const QString text = map["text"].toString().replace("&", "&&");
    if (map.isEmpty()) {
      parent->addSeparator();
    } else if (map.contains("entries")) {
      fill(parent->addMenu(text), map["entries"].toList());
    } else {
      QAction *action = parent->addAction(text);
      action->setCheckable(map.contains("checked"));
      action->setChecked(map["checked"].toBool());
      const QString name = map["name"].toString();
      // Queued, because the answer can rebuild the menu and so delete this very action
      connect(action, &QAction::triggered, this, [this, name] { emit trayChosen(name); }, Qt::QueuedConnection);
    }
  }
}

static QScreen *screenNamed(const QString &name) {
  for (QScreen *screen : QGuiApplication::screens())
    if (screen->name() == name)
      return screen;
  return nullptr;
}

bool Desktop::canType() const {
  return qgetenv("DEVISIO_OVERLAY") != "x11" || qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY");
}

QString Desktop::activeMonitor() const {
#ifdef Q_OS_LINUX
  // Only KWin tells. Elsewhere the layer shell picks the active monitor, and X11 knows where the cursor is
  if (isKde()) {
    const auto ask = QDBusMessage::createMethodCall("org.kde.KWin", "/KWin", "org.kde.KWin", "activeOutputName");
    const auto answer = QDBusConnection::sessionBus().call(ask, QDBus::Block, 200);
    const QString name = answer.arguments().value(0).toString();
    if (answer.type() == QDBusMessage::ReplyMessage && screenNamed(name))
      return name;
  }
  if (isLayer())
    return {};
#endif
  const QScreen *screen = QGuiApplication::screenAt(QCursor::pos());
  return (screen ? screen : QGuiApplication::primaryScreen())->name();
}

void Desktop::show(QWindow *window, const QString &monitor, const QString &side, int inset, int top) {
  if (!window)
    return;
  QScreen *screen = screenNamed(monitor);
#ifdef Q_OS_LINUX
  if (isLayer()) {
    // A layer surface keeps the monitor it was opened on, so a move needs a new one
    if (window->isVisible() && screen && window->screen() == screen)
      return;
    auto *layer = LayerShellQt::Window::get(window);
    window->hide();
    layer->setActivateOnShow(false);
    layer->setWantsToBeOnActiveScreen(!screen);
    if (screen) {
      window->setScreen(screen);
      layer->setScreen(screen);
    }
    window->show();
    return;
  }
#endif
  if (!screen)
    screen = QGuiApplication::primaryScreen();
  const bool isX11 = QGuiApplication::platformName() == "xcb";
  if (!window->isVisible())
    window->setFlags((window->flags() & Qt::WindowTransparentForInput) | Qt::Tool | Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint |
                     (isX11 ? Qt::X11BypassWindowManagerHint : Qt::WindowFlags()) |
                     // Else the game would lose the keyboard, and Devisio its hotkeys, whenever a window opens
                     (QGuiApplication::platformName() == "windows" ? Qt::WindowDoesNotAcceptFocus : Qt::WindowFlags()));
  const QRect room = screen->geometry();
  const int left = side == "left"    ? inset
                   : side == "right" ? room.width() - window->width() - inset
                                     : (room.width() - window->width()) / 2;
  window->setScreen(screen);
  window->setPosition(room.topLeft() + QPoint(left, top));
  window->show();
}

void Desktop::setInputArea(QWindow *window, const QRect &area) const {
  if (!window)
    return;
  window->setMask(area.isEmpty() ? QRegion() : QRegion(area));
  // Wayland takes the new area with the next picture
  window->requestUpdate();
}

void Desktop::setInputAreas(QWindow *window, const QVariantList &areas, const QVariantList &visible) const {
  if (!window)
    return;
  window->setFlag(Qt::WindowTransparentForInput, cutsPicture() && areas.isEmpty());
  QRegion region;
  for (const QVariant &area : cutsPicture() ? visible : areas)
    region += area.toRectF().toAlignedRect();
  // An empty region would mean the whole window
  window->setMask(region.isEmpty() ? QRegion(-2, -2, 1, 1) : region);
  window->requestUpdate();
}

#ifdef Q_OS_WIN
/// The window that had the keyboard before Devisio took it.
static HWND before = nullptr;
#endif

void Desktop::takeKeyboard(QWindow *window) const {
#ifdef Q_OS_WIN
  if (const HWND front = GetForegroundWindow(); front != reinterpret_cast<HWND>(window->winId()))
    before = front;
  window->setFlag(Qt::WindowDoesNotAcceptFocus, false);
#endif
  if (!isLayer())
    window->requestActivate();
}

void Desktop::returnKeyboard(QWindow *window) const {
#ifdef Q_OS_WIN
  window->setFlag(Qt::WindowDoesNotAcceptFocus, true);
  // Not when the user went to another window meanwhile
  if (before && GetForegroundWindow() == reinterpret_cast<HWND>(window->winId()))
    SetForegroundWindow(before);
  before = nullptr;
#endif
  // KWin leaves the keyboard with a layer surface until that goes away
  if (isLayer() && window->isVisible()) {
    window->hide();
    window->show();
  }
}

void Desktop::freeWhenClosed(QWindow *window) {
  auto *quick = qobject_cast<QQuickWindow *>(window);
  if (!quick)
    return;
  quick->setPersistentGraphics(false);
  quick->setPersistentSceneGraph(false);
  connect(quick, &QWindow::visibleChanged, this, []([[maybe_unused]] bool visible) {
#ifdef __GLIBC__
    // The memory that the window used is free then, but only this hands it back to the system
    if (!visible)
      QTimer::singleShot(500, [] { malloc_trim(0); });
#endif
  });
}

int runInterface() {
  static int argc = 1;
  static char name[] = "devisio";
  static char *argv[] = {name, nullptr};
  // Not a QGuiApplication: the tray icon can need widgets
  QApplication app(argc, argv);
  QApplication::setApplicationName("Devisio");
  QApplication::setDesktopFileName(qEnvironmentVariable("FLATPAK_ID", "devisio"));
  QApplication::setWindowIcon(QIcon(":/qt/qml/Devisio/icons/devisio.png"));
  // The tray icon stays when the last window closes
  QApplication::setQuitOnLastWindowClosed(false);
  qmlRegisterSingletonType<Desktop>("Devisio.Native", 1, 0, "Desktop",
                                    [](QQmlEngine *, QJSEngine *) -> QObject * { return new Desktop; });
#ifndef Q_OS_LINUX
  qmlRegisterUncreatableType<LayerWindow>("org.kde.layershell", 1, 0, "Window", "It is only attached to windows");
  qmlRegisterAnonymousType<LayerMargins>("org.kde.layershell", 1);
#endif
  QQmlApplicationEngine engine;
  engine.load(QUrl("qrc:/qt/qml/Devisio/qml/Main.qml"));
  return engine.rootObjects().isEmpty() ? 1 : QApplication::exec();
}
