#include "desktop.h"
#include <QAbstractNativeEventFilter>
#include <QApplication>
#include <QCursor>
#include <QFontDatabase>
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
#include <shellapi.h>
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
static bool cutsPicture() { return QGuiApplication::platformName() == "xcb"; }

#ifdef Q_OS_WIN
static HWND handleOf(QWindow *window) { return reinterpret_cast<HWND>(window->winId()); }

/// Gives Windows the whole picture of a window again, and not only what changed.
static void giveAll(QWindow *window) {
  if (!window->isExposed())
    return;
  QExposeEvent all(QRect(QPoint(), window->size()));
  QCoreApplication::sendEvent(window, &all);
}

/// Qt first gives a window that grew its old picture, which Windows refuses, and then only what changed in it. The rest would
/// stay empty until something happens there.
static void giveAllWhenResized(QWindow *window) {
  if (window->findChild<QTimer *>("devisio-resized", Qt::FindDirectChildrenOnly))
    return;
  auto *timer = new QTimer(window);
  timer->setObjectName("devisio-resized");
  timer->setSingleShot(true);
  timer->setInterval(0);
  QObject::connect(timer, &QTimer::timeout, window, [window] { giveAll(window); });
  QObject::connect(window, &QWindow::widthChanged, timer, [timer] { timer->start(); });
  QObject::connect(window, &QWindow::heightChanged, timer, [timer] { timer->start(); });
}

/// Puts a window above all others, also above one like it, such as the settings that were opened later.
static void putOnTop(QWindow *window) {
  const HWND handle = handleOf(window);
  for (const HWND place : {HWND_NOTOPMOST, HWND_TOPMOST})
    SetWindowPos(handle, place, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

/// Changes a flag of a window that is open. Qt sets the whole style anew for that, and a transparent window then forgets its
/// picture and stays empty until something in it changes. So it is only done when needed, and the picture is given again.
static void setFlag(QWindow *window, Qt::WindowType flag, bool on) {
  if (window->flags().testFlag(flag) == on)
    return;
  window->setFlag(flag, on);
  giveAll(window);
}

/// The window of the game, or null.
extern "C" void *devisio_game_window();
static HWND gameWindow() { return static_cast<HWND>(devisio_game_window()); }

static bool isOwn(HWND window) {
  DWORD process = 0;
  GetWindowThreadProcessId(window, &process);
  return process == GetCurrentProcessId();
}

/// The user is in the game, or in a window of Devisio that lies above it.
static bool isInGame() {
  const HWND front = GetForegroundWindow();
  for (QWindow *window : QGuiApplication::topLevelWindows())
    if (window->isVisible() && handleOf(window) == front)
      return window->flags().testFlag(Qt::WindowStaysOnTopHint);
  return front && front == gameWindow();
}

/// The game has the monitor for itself, and no other window can lie above it.
static bool isExclusive() {
  QUERY_USER_NOTIFICATION_STATE state;
  return SUCCEEDED(SHQueryUserNotificationState(&state)) && state == QUNS_RUNNING_D3D_FULL_SCREEN;
}
#endif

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
#ifdef Q_OS_WIN
  auto *watch = new QTimer(this);
  connect(watch, &QTimer::timeout, this, &Desktop::watchGame);
  watch->start(300);
#endif
  tray.setContextMenu(&menu);
  connect(&tray, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
    if (reason != QSystemTrayIcon::Context)
      emit trayChosen(reason == QSystemTrayIcon::MiddleClick ? "power" : "settings");
  });
}

/// Monitors that share a name get a number, from the left to the right.
static QString nameOfScreen(const QScreen *screen) {
  int before = 0, all = 0;
  const QPoint at = screen->geometry().topLeft();
  for (const QScreen *other : QGuiApplication::screens()) {
    if (other->name() != screen->name())
      continue;
    ++all;
    const QPoint place = other->geometry().topLeft();
    before += place.x() < at.x() || (place.x() == at.x() && place.y() < at.y());
  }
  return all < 2 ? screen->name() : QString("%1 #%2").arg(screen->name()).arg(before + 1);
}

QString Desktop::nameOf(const QString &name, [[maybe_unused]] int x, [[maybe_unused]] int y) const {
#ifdef Q_OS_WIN
  for (const QScreen *screen : QGuiApplication::screens())
    if (screen->name() == name && screen->geometry().topLeft() == QPoint(x, y))
      return nameOfScreen(screen);
#endif
  return name;
}

/// Looks where the game is and whether the user sees it. On Linux, KWin tells.
void Desktop::watchGame() {
#ifdef Q_OS_WIN
  const HWND window = gameWindow(), front = GetForegroundWindow();
  const bool isSmall = window && IsIconic(window);
  QVariantMap now = window ? game : QVariantMap();
  RECT inner;
  POINT corner = {0, 0};
  if (window && !isSmall && GetClientRect(window, &inner) && inner.right > 0 && inner.bottom > 0 && ClientToScreen(window, &corner)) {
    const QRect area(corner.x, corner.y, inner.right, inner.bottom);
    if (const QScreen *screen = QGuiApplication::screenAt(area.center())) {
      const QPoint at = area.topLeft() - screen->geometry().topLeft();
      now = {{"monitor", nameOfScreen(screen)}, {"x", at.x()}, {"y", at.y()}, {"width", area.width()}, {"height", area.height()}};
    }
  }
  if (now != game) {
    game = now;
    emit gameChanged();
  }
  // While another window comes to the front there can be none
  if (!front)
    return;
  const auto monitorOf = [](HWND of) { return MonitorFromWindow(of, MONITOR_DEFAULTTONEAREST); };
  const bool isSeen = !window || front == window || isOwn(front) || (!isSmall && monitorOf(front) != monitorOf(window));
  if (isSeen != inView) {
    inView = isSeen;
    emit inViewChanged();
  }
#endif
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
    if (nameOfScreen(screen) == name)
      return screen;
  return nullptr;
}

bool Desktop::canType() const {
  return qgetenv("DEVISIO_OVERLAY") != "x11" || qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY");
}

bool Desktop::fitsWindows() const { return QGuiApplication::platformName() == "windows"; }

QPoint Desktop::cursor() const { return QCursor::pos(); }

QString Desktop::fileUrl(const QString &path) const { return QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded); }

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
  return nameOfScreen(screen ? screen : QGuiApplication::primaryScreen());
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
#ifdef Q_OS_WIN
  giveAllWhenResized(window);
  putOnTop(window);
  if (isExclusive())
    emit covered();
#endif
}

void Desktop::place(QWindow *window, const QString &monitor, const QRect &area) const {
  const QScreen *screen = screenNamed(monitor);
  if (window && screen && window->isVisible())
    window->setGeometry(area.translated(screen->geometry().topLeft()));
}

bool Desktop::presentOverGame([[maybe_unused]] QWindow *window) const {
#ifdef Q_OS_WIN
  const auto overGame = Qt::Tool | Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint | Qt::WindowDoesNotAcceptFocus;
  const bool isOver = isInGame();
  const auto wanted = isOver ? overGame : Qt::Window | Qt::FramelessWindowHint;
  if (window->flags() != wanted) {
    window->hide();
    window->setFlags(wanted);
    // Windows gives a maximized window the keyboard, whatever its flags say
    if (isOver)
      window->setWindowStates(Qt::WindowNoState);
  }
  if (isOver) {
    window->show();
    putOnTop(window);
  }
  return isOver;
#else
  return false;
#endif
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
#ifdef Q_OS_WIN
  // The mouse goes through transparent parts by itself
  setFlag(window, Qt::WindowTransparentForInput, areas.isEmpty());
  return;
#endif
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
  if (const HWND front = GetForegroundWindow(); front != handleOf(window))
    before = front;
  setFlag(window, Qt::WindowDoesNotAcceptFocus, false);
#endif
  if (!isLayer())
    window->requestActivate();
}

void Desktop::returnKeyboard(QWindow *window) const {
#ifdef Q_OS_WIN
  // Not when the user went to another window meanwhile
  if (before && GetForegroundWindow() == handleOf(window) && !(IsWindow(before) && SetForegroundWindow(before)))
    SetForegroundWindow(gameWindow());
  setFlag(window, Qt::WindowDoesNotAcceptFocus, true);
  before = nullptr;
  // The game comes to the front only after this
  QTimer::singleShot(100, window, [window] {
    if (window->isVisible() && window->flags().testFlag(Qt::WindowStaysOnTopHint))
      putOnTop(window);
  });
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

#ifdef Q_OS_WIN
extern "C" void devisio_log(int level, const char *text);

/// Keeps the size of a window that goes to a monitor with another scaling. Devisio has its own size for each monitor.
class KeepsSize : public QAbstractNativeEventFilter {
  bool nativeEventFilter(const QByteArray &, void *message, qintptr *result) override {
    const auto *event = static_cast<MSG *>(message);
    RECT now;
    if (event->message != WM_GETDPISCALEDSIZE || !GetWindowRect(event->hwnd, &now))
      return false;
    *reinterpret_cast<SIZE *>(event->lParam) = {now.right - now.left, now.bottom - now.top};
    *result = TRUE;
    return true;
  }
};
#endif

int runInterface() {
#ifdef Q_OS_WIN
  // The game needs the graphics card, and transparent windows that draw with it slow the game down and can lose their
  // picture. Devisio has its own size for each monitor, so the one of Windows on top would only blur the lines
  for (const auto &[name, value] : {std::pair("QT_QUICK_BACKEND", "software"), std::pair("QT_ENABLE_HIGHDPI_SCALING", "0")})
    if (!qEnvironmentVariableIsSet(name))
      qputenv(name, value);
  qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &, const QString &text) {
    devisio_log(type == QtDebugMsg ? 0 : type == QtInfoMsg ? 1 : 2, text.toUtf8().constData());
  });
#endif
  static int argc = 1;
  static char name[] = "devisio";
  static char *argv[] = {name, nullptr};
  // Not a QGuiApplication: the tray icon can need widgets
  QApplication app(argc, argv);
  QApplication::setApplicationName("Devisio");
  QApplication::setDesktopFileName(qEnvironmentVariable("FLATPAK_ID", "devisio"));
  QApplication::setWindowIcon(QIcon(":/qt/qml/Devisio/icons/devisio.png"));
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
  // Each system has these signs in another font and size, and Windows some as coloured pictures
  if (QFontDatabase::addApplicationFont(":/qt/qml/Devisio/fonts/DevisioSigns.ttf") >= 0)
    QFontDatabase::addApplicationFallbackFontFamily(QChar::Script_Common, "Devisio Signs");
#endif
#ifdef Q_OS_WIN
  KeepsSize keepsSize;
  app.installNativeEventFilter(&keepsSize);
#endif
  // The tray icon stays when the last window closes
  QApplication::setQuitOnLastWindowClosed(false);
  qmlRegisterSingletonType<Desktop>("Devisio.Native", 1, 0, "Desktop",
                                    [](QQmlEngine *, QJSEngine *) -> QObject * { return new Desktop; });
#ifndef Q_OS_LINUX
  qmlRegisterUncreatableType<LayerWindow>("org.kde.layershell", 1, 0, "Window", "It is only attached to windows");
  qmlRegisterAnonymousType<LayerMargins>("org.kde.layershell", 1);
#endif
#ifdef Q_OS_WIN
  for (const QScreen *screen : QGuiApplication::screens())
    qInfo().noquote() << "monitor" << screen->name() << screen->geometry() << "at" << screen->refreshRate() << "Hz, scaled by" << screen->logicalDotsPerInch() / 96 * screen->devicePixelRatio();
  qInfo().noquote() << "drawn by" << qEnvironmentVariable("QT_QUICK_BACKEND", "the graphics card");
#endif
  QQmlApplicationEngine engine;
  engine.load(QUrl("qrc:/qt/qml/Devisio/qml/Main.qml"));
  return engine.rootObjects().isEmpty() ? 1 : QApplication::exec();
}
