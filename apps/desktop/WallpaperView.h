#pragma once

#include <QColor>
#include <QImage>
#include <QPointer>
#include <QQuickPaintedItem>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class WallpaperView : public QQuickPaintedItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QImage source READ source WRITE setSource NOTIFY projectionChanged)
    Q_PROPERTY(bool fit MEMBER m_fit NOTIFY projectionChanged)
    Q_PROPERTY(QColor baseColor MEMBER m_baseColor NOTIFY projectionChanged)
    Q_PROPERTY(qreal blurSigma MEMBER m_blurSigma NOTIFY projectionChanged)
    Q_PROPERTY(WallpaperView *backdrop READ backdrop WRITE setBackdrop NOTIFY backdropChanged)
    Q_PROPERTY(QPointF backdropOffset MEMBER m_offset NOTIFY glassChanged)
    Q_PROPERTY(bool blurred MEMBER m_useBlur NOTIFY glassChanged)
    Q_PROPERTY(QColor tint MEMBER m_tint NOTIFY glassChanged)
    Q_PROPERTY(qreal radius MEMBER m_radius NOTIFY glassChanged)
    Q_PROPERTY(Corners corners MEMBER m_corners NOTIFY glassChanged)
    Q_PROPERTY(int revision READ revision NOTIFY projectionChanged)

  public:
    enum Corners { AllCorners, TopCorners, BottomCorners };
    Q_ENUM(Corners)
    explicit WallpaperView(QQuickItem *parent = nullptr);
    QImage source() const {
        return m_source;
    }
    void setSource(const QImage &source);
    WallpaperView *backdrop() const {
        return m_backdrop;
    }
    void setBackdrop(WallpaperView *view);
    int revision() const {
        return m_revision;
    }
    void paint(QPainter *painter) override;
    Q_INVOKABLE QVariantMap inkFor(const QRectF &region, const QColor &lightText,
                                   const QColor &darkText, const QColor &lightInk,
                                   const QColor &darkInk, qreal preferredContrast) const;

  signals:
    void projectionChanged();
    void backdropChanged();
    void glassChanged();

  protected:
    void geometryChange(const QRectF &next, const QRectF &previous) override;

  private:
    QRectF imageRect() const;
    void refresh();
    QColor sample(QPointF position, const QRectF &projection) const;

    QPointer<WallpaperView> m_backdrop;
    QImage m_source;
    QImage m_blurred;
    QColor m_baseColor;
    QColor m_tint;
    QPointF m_offset;
    qreal m_radius = 0;
    qreal m_blurSigma = 0;
    Corners m_corners = AllCorners;
    int m_revision = 0;
    bool m_fit = false;
    bool m_useBlur = true;
};
