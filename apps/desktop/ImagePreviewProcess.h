#pragma once
#include "ImagePreviewProtocol.h"
#include <QImage>
#include <QString>
#include <QVariantMap>
#include <functional>

namespace ImagePreview {
enum class Mode { Card, Full, ViewerThumbnail };

struct FontSample {
    QString text;
    int pixels = 32;
    bool dark = false;
    QVariantMap details;
};
// The product passes only its fixed adjacent executable. Tests supply an owned
// fault worker to verify cancellation, framing and deadlines without parser races.
QImage render(const QString &worker, const QByteArray &bytes, int kind,
              const std::function<bool()> &current, int deadlineMs = DeadlineMs,
              Mode mode = Mode::Card, FontSample *font = nullptr);
} // namespace ImagePreview
