#pragma once

#include <QFuture>
#include <QImage>

namespace LandscapeCache {
bool isPreset(const QString &source);
QFuture<QImage> request(const QString &source, int width);
} // namespace LandscapeCache
