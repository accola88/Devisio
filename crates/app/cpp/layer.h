#pragma once
#include <QObject>
#include <QtQml/qqml.h>

/// Stands in for the margins of LayerShellQt.
class LayerMargins : public QObject {
  Q_OBJECT
  Q_PROPERTY(int left MEMBER left NOTIFY changed)
  Q_PROPERTY(int right MEMBER right NOTIFY changed)
  Q_PROPERTY(int top MEMBER top NOTIFY changed)
  Q_PROPERTY(int bottom MEMBER bottom NOTIFY changed)
public:
  using QObject::QObject;

signals:
  void changed();

private:
  int left = 0, right = 0, top = 0, bottom = 0;
};

/// Stands in for `org.kde.layershell` where there is no layer shell, so that the same QML files work. It only keeps the
/// values: `Desktop.show` gives the window its place.
class LayerWindow : public QObject {
  Q_OBJECT
  Q_PROPERTY(QString scope MEMBER scope NOTIFY changed)
  Q_PROPERTY(int layer MEMBER layer NOTIFY changed)
  Q_PROPERTY(int keyboardInteractivity MEMBER keyboardInteractivity NOTIFY changed)
  Q_PROPERTY(int exclusionZone MEMBER exclusionZone NOTIFY changed)
  Q_PROPERTY(int anchors MEMBER anchors NOTIFY changed)
  Q_PROPERTY(LayerMargins *margins READ margins CONSTANT)
public:
  enum Layer { LayerBackground, LayerBottom, LayerTop, LayerOverlay };
  Q_ENUM(Layer)
  enum KeyboardInteractivity { KeyboardInteractivityNone, KeyboardInteractivityExclusive, KeyboardInteractivityOnDemand };
  Q_ENUM(KeyboardInteractivity)
  enum Anchor { AnchorNone = 0, AnchorTop = 1, AnchorBottom = 2, AnchorLeft = 4, AnchorRight = 8 };
  Q_ENUM(Anchor)

  explicit LayerWindow(QObject *parent = nullptr) : QObject(parent), room(new LayerMargins(this)) {}

  LayerMargins *margins() const { return room; }

  static LayerWindow *qmlAttachedProperties(QObject *window) { return new LayerWindow(window); }

signals:
  void changed();

private:
  QString scope;
  int layer = 0, keyboardInteractivity = 0, exclusionZone = 0, anchors = 0;
  LayerMargins *room;
};

QML_DECLARE_TYPEINFO(LayerWindow, QML_HAS_ATTACHED_PROPERTIES)
