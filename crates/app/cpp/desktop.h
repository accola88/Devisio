#pragma once
#include <QMenu>
#include <QObject>
#include <QSystemTrayIcon>
#include <QVariantMap>
#include <QWindow>

/// What QML cannot do itself with windows and monitors.
class Desktop : public QObject {
  Q_OBJECT
  Q_CLASSINFO("D-Bus Interface", "org.devisio.Desktop")
  /// Where the window of the game is: `monitor`, and `x`, `y`, `width` and `height` on it. Empty when the desktop does
  /// not tell.
  Q_PROPERTY(QVariantMap game MEMBER game NOTIFY gameChanged)
  /// Whether the user sees the game, or a window of Devisio, on the monitor of the game. Always true where the desktop does
  /// not tell. Otherwise what lies over the game would lie over other programs too.
  Q_PROPERTY(bool inView MEMBER inView NOTIFY inViewChanged)
  /// Whether the price window gets the keyboard. An X11 overlay on a Wayland desktop does not: the keys go to the game.
  Q_PROPERTY(bool canType READ canType CONSTANT)
  /// Whether the windows over the game are only as large as what they show. On Windows a transparent one that covers the
  /// monitor slows the game down.
  Q_PROPERTY(bool fitsWindows READ fitsWindows CONSTANT)
public:
  Desktop();
  ~Desktop() override;

  bool canType() const;
  bool fitsWindows() const;

  /// The name of the monitor that has this name and place. Two of the same model can have the same name on Windows, and then
  /// each gets a number.
  Q_INVOKABLE QString nameOf(const QString &name, int x, int y) const;

  /// Where the mouse is on the desktop, for a window that moves with it. Not on Wayland, which does not tell.
  Q_INVOKABLE QPoint cursor() const;

  /// The address of a file, for pictures and for the file manager.
  Q_INVOKABLE QString fileUrl(const QString &path) const;

  /// The connector of the monitor in use, such as `DP-2`. Empty where the desktop does not tell.
  Q_INVOKABLE QString activeMonitor() const;

  /// Shows the overlay on the monitor, in the way that fits the desktop. With an empty or unknown name it goes to the
  /// active one. `side` is `left`, `center` or `right`, and the window lies `inset` away from it.
  Q_INVOKABLE void show(QWindow *window, const QString &monitor, const QString &side, int inset, int top);

  /// Moves an open window to this place on the monitor and gives it this size, in one step.
  Q_INVOKABLE void place(QWindow *window, const QString &monitor, const QRect &area) const;

  /// Opens a normal window above the game without taking the keyboard from it, since a game in fullscreen would go away
  /// then. False when the game is not in front or the desktop does not need this, and the window has to be opened as usual.
  Q_INVOKABLE bool presentOverGame(QWindow *window) const;

  /// Only this part of the window takes the mouse. Everywhere else it goes to what lies below. An empty one means all.
  Q_INVOKABLE void setInputArea(QWindow *window, const QRect &area) const;

  /// The same for several parts, each a rectangle. The mouse goes through the whole window when there are none.
  /// `visible` are all parts that show something, since X11 cuts the picture off with the input.
  Q_INVOKABLE void setInputAreas(QWindow *window, const QVariantList &areas, const QVariantList &visible) const;

  /// Shows the tray icon, or changes it. `icon` is `color`, `light` or `dark`, or `auto` for what fits the desktop. Each entry of the menu has a `text` and a `name`, and can have `checked` or a
  /// submenu in `entries`. An empty one is a line. The icon is grey while Devisio is off.
  Q_INVOKABLE void setTray(const QString &icon, const QString &tooltip, const QVariantList &entries, bool on);

  /// Shows a message of the desktop beside the tray icon.
  Q_INVOKABLE void notify(const QString &title, const QString &text);

  /// Gives the X11 overlay the keyboard, since no window manager does. The layer shell has its own way.
  Q_INVOKABLE void takeKeyboard(QWindow *window) const;

  /// Gives the keyboard back to the game.
  Q_INVOKABLE void returnKeyboard(QWindow *window) const;

  /// Gives the memory of the window back whenever it closes. It then takes a moment longer to open again.
  Q_INVOKABLE void freeWhenClosed(QWindow *window);

public slots:
  /// Called by the script in KWin, with the values of `game` as JSON.
  Q_SCRIPTABLE void gameMoved(const QString &json);

signals:
  void gameChanged();
  void inViewChanged();
  /// The game runs in exclusive fullscreen, so what was just opened cannot be seen.
  void covered();
  /// The user chose this entry of the tray menu. A click on the icon counts as `settings`, a middle click as `power`.
  void trayChosen(const QString &name);

private:
  void fill(QMenu *parent, const QVariantList &entries);
  void watchGame();

  QVariantMap game;
  bool inView = true;
  QMenu menu;
  QSystemTrayIcon tray;
  QMetaObject::Connection schemeWatch;
};

/// Runs the interface until the user quits, and returns the exit code.
int runInterface();
