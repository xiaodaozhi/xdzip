#pragma once

#include <QObject>
#include <QtQml/qqmlregistration.h>

class WindowPixelRatio : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("WindowPixelRatio is attached to a window")
    QML_ATTACHED(WindowPixelRatio)
    Q_PROPERTY(qreal value READ value NOTIFY valueChanged)

  public:
    static WindowPixelRatio *qmlAttachedProperties(QObject *object);
    qreal value() const {
        return m_value;
    }

  signals:
    void valueChanged();

  protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

  private:
    explicit WindowPixelRatio(QObject *object);
    void update();

    qreal m_value = 1;
};
