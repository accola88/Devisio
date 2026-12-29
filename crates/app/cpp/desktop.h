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
  /// Whether the price window gets the keyboard. An X11 overlay on a Wayland desktop does not: the keys go to the game.
  Q_PROPERTY(bool canType READ canType CONSTANT)
public:
  Desktop();
  ~Desktop() override;

  bool canType() const;

  /// The connector of the monitor in use, such as `DP-2`. Empty where the desktop does not tell.
  Q_INVOKABLE QString activeMonitor() const;

  /// Shows the overlay on the monitor, in the way that fits the desktop. With an empty or unknown name it goes to the
  /// active one. `side` is `left`, `center` or `right`, and the window lies `inset` away from it.
  Q_INVOKABLE void show(QWindow *window, const QString &monitor, const QString &side, int inset, int top);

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
  /// The user chose this entry of the tray menu. A click on the icon counts as `settings`, a middle click as `power`.
  void trayChosen(const QString &name);

private:
  void fill(QMenu *parent, const QVariantList &entries);

  QVariantMap game;
  QMenu menu;
  QSystemTrayIcon tray;
  QMetaObject::Connection schemeWatch;
};

/// Runs the interface until the user quits, and returns the exit code.
int runInterface();
