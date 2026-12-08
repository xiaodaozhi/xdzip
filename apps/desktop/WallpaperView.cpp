#include "WallpaperView.h"

#include <QPainter>
#include <QPainterPath>
#include <algorithm>
#include <cmath>
#include <numeric>
#include <vector>

namespace {
qreal luminance(const QColor &color) {
    auto linear = [](qreal channel) {
        return channel <= 0.04045 ? channel / 12.92 : std::pow((channel + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * linear(color.redF()) + 0.7152 * linear(color.greenF()) +
           0.0722 * linear(color.blueF());
}

qreal contrast(qreal a, qreal b) {
    return (std::max(a, b) + 0.05) / (std::min(a, b) + 0.05);
}

QImage blurAxis(const QImage &image, const std::vector<qreal> &weights, bool horizontal) {
    QImage result(image.size(), QImage::Format_RGB32);
    if (result.isNull())
        return {};
    const int radius = int(weights.size() / 2);
    for (int y = 0; y < image.height(); ++y) {
        auto *destination = reinterpret_cast<QRgb *>(result.scanLine(y));
        for (int x = 0; x < image.width(); ++x) {
            qreal red = 0, green = 0, blue = 0;
            for (int offset = -radius; offset <= radius; ++offset) {
                const int sx = horizontal ? std::clamp(x + offset, 0, image.width() - 1) : x;
                const int sy = horizontal ? y : std::clamp(y + offset, 0, image.height() - 1);
                const auto pixel = reinterpret_cast<const QRgb *>(image.constScanLine(sy))[sx];
                const qreal weight = weights[size_t(offset + radius)];
                red += qRed(pixel) * weight;
                green += qGreen(pixel) * weight;
                blue += qBlue(pixel) * weight;
            }
            destination[x] = qRgb(qRound(red), qRound(green), qRound(blue));
        }
    }
    return result;
}
} // namespace

WallpaperView::WallpaperView(QQuickItem *parent) : QQuickPaintedItem(parent) {
    setAntialiasing(true);
    connect(this, &WallpaperView::projectionChanged, this, &WallpaperView::refresh);
    connect(this, &WallpaperView::glassChanged, this, [this] { update(); });
}

void WallpaperView::setSource(const QImage &source) {
    if (m_source.cacheKey() == source.cacheKey())
        return;
    m_source = source;
    emit projectionChanged();
}

void WallpaperView::setBackdrop(WallpaperView *view) {
    if (m_backdrop == view || view == this)
        return;
    if (m_backdrop)
        disconnect(m_backdrop, nullptr, this, nullptr);
    m_backdrop = view;
    if (m_backdrop)
        connect(m_backdrop, &WallpaperView::projectionChanged, this, [this] { update(); });
    emit backdropChanged();
    update();
}

void WallpaperView::geometryChange(const QRectF &next, const QRectF &previous) {
    QQuickPaintedItem::geometryChange(next, previous);
    if (next.size() != previous.size())
        emit projectionChanged();
}

QRectF WallpaperView::imageRect() const {
    if (m_source.isNull() || width() <= 0 || height() <= 0)
        return {};
    const auto mode = m_fit ? Qt::KeepAspectRatio : Qt::KeepAspectRatioByExpanding;
    const QSizeF size = QSizeF(m_source.size()).scaled(QSizeF(width(), height()), mode);
    return QRectF((width() - size.width()) / 2, (height() - size.height()) / 2, size.width(),
                  size.height());
}

void WallpaperView::refresh() {
    ++m_revision;
    m_blurred = {};
    if (m_blurSigma > 0 && !imageRect().isEmpty()) {
        // Every glass panel in the window shares this bounded, low-resolution blur.
        const qreal divisor = std::max(qreal(4), std::max(width(), height()) / 512);
        const QSize size(qMax(1, qRound(width() / divisor)), qMax(1, qRound(height() / divisor)));
        QImage projected(size, QImage::Format_RGB32);
        if (!projected.isNull()) {
            projected.fill(m_baseColor.isValid() ? m_baseColor : QColor(Qt::black));
            QPainter painter(&projected);
            painter.setRenderHint(QPainter::SmoothPixmapTransform);
            painter.scale(size.width() / width(), size.height() / height());
            painter.drawImage(imageRect(), m_source);
            painter.end();
            const qreal sigma = std::clamp(m_blurSigma / divisor, qreal(0.5), qreal(4));
            const int radius = qCeil(2.7 * sigma);
            std::vector<qreal> weights(size_t(2 * radius + 1));
            for (int offset = -radius; offset <= radius; ++offset)
                weights[size_t(offset + radius)] =
                    std::exp(-0.5 * offset * offset / (sigma * sigma));
            const qreal total = std::accumulate(weights.begin(), weights.end(), qreal(0));
            for (auto &weight : weights)
                weight /= total;
            m_blurred = blurAxis(blurAxis(projected, weights, true), weights, false);
        }
    }
    update();
}

void WallpaperView::paint(QPainter *painter) {
    painter->setRenderHint(QPainter::SmoothPixmapTransform);
    if (!m_backdrop) {
        if (!m_source.isNull())
            painter->drawImage(imageRect(), m_source);
        return;
    }
    if (!m_useBlur) {
        if (!m_backdrop->m_source.isNull())
            painter->drawImage(m_backdrop->imageRect().translated(-m_offset), m_backdrop->m_source);
        return;
    }
    const QRectF panel(0, 0, width(), height());
    if (m_radius > 0) {
        QPainterPath clip;
        clip.setFillRule(Qt::WindingFill);
        clip.addRoundedRect(panel, m_radius, m_radius);
        if (m_corners == TopCorners)
            clip.addRect(panel.adjusted(0, height() / 2, 0, 0));
        else if (m_corners == BottomCorners)
            clip.addRect(panel.adjusted(0, 0, 0, -height() / 2));
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setClipPath(clip);
    }
    if (!m_backdrop->m_blurred.isNull()) {
        const qreal sx = m_backdrop->m_blurred.width() / m_backdrop->width();
        const qreal sy = m_backdrop->m_blurred.height() / m_backdrop->height();
        painter->drawImage(
            panel, m_backdrop->m_blurred,
            QRectF(m_offset.x() * sx, m_offset.y() * sy, width() * sx, height() * sy));
    }
    painter->fillRect(panel, m_tint);
}

QColor WallpaperView::sample(QPointF position, const QRectF &projection) const {
    if (!projection.contains(position) || m_source.isNull())
        return m_baseColor;
    const auto x = int((position.x() - projection.x()) * m_source.width() / projection.width());
    const auto y = int((position.y() - projection.y()) * m_source.height() / projection.height());
    const QColor pixel =
        m_source.pixelColor(std::min(x, m_source.width() - 1), std::min(y, m_source.height() - 1));
    const qreal alpha = pixel.alphaF();
    return QColor::fromRgbF(pixel.redF() * alpha + m_baseColor.redF() * (1 - alpha),
                            pixel.greenF() * alpha + m_baseColor.greenF() * (1 - alpha),
                            pixel.blueF() * alpha + m_baseColor.blueF() * (1 - alpha));
}

QVariantMap WallpaperView::inkFor(const QRectF &region, const QColor &lightText,
                                  const QColor &darkText, const QColor &lightInk,
                                  const QColor &darkInk, qreal preferredContrast) const {
    const auto projection = imageRect();
    auto area = region.intersected(boundingRect());
    if (area.isEmpty())
        area = region;
    std::vector<qreal> levels;
    for (int y = 0; y < 7; ++y)
        for (int x = 0; x < 19; ++x)
            levels.push_back(
                luminance(sample(area.topLeft() + QPointF((x + 0.5) * area.width() / 19,
                                                          (y + 0.5) * area.height() / 7),
                                 projection)));
    const auto mean = std::accumulate(levels.begin(), levels.end(), qreal(0)) / levels.size();
    std::sort(levels.begin(), levels.end());
    const bool dark = contrast(luminance(darkText), mean) > contrast(luminance(lightText), mean);
    auto localContrast = [&](const QColor &color) {
        // The range catches varied backgrounds without letting a single noisy pixel select the
        // mode.
        const auto lightness = luminance(color);
        return std::min(contrast(lightness, levels[levels.size() / 10]),
                        contrast(lightness, levels[levels.size() * 9 / 10]));
    };
    QColor ink = dark ? darkInk : lightInk;
    if (localContrast(ink) < preferredContrast)
        ink = dark ? darkText : lightText;
    const bool outline =
        contrast(luminance(ink), mean) < preferredContrast || localContrast(ink) < 3;
    return {{QStringLiteral("dark"), dark},
            {QStringLiteral("color"), ink},
            {QStringLiteral("outline"), outline},
            {QStringLiteral("edge"), dark ? lightText : darkText}};
}
