#pragma once
#include <QByteArray>
#include <QtEndian>

namespace ImagePreview {
constexpr qsizetype EncodedLimit = 16 * 1024 * 1024;
constexpr qsizetype PendingLimit = 32 * 1024 * 1024;
constexpr qint64 SourcePixels = 32 * 1024 * 1024;
constexpr int SourceDimension = 16384;
constexpr int ThumbnailSide = 512;
constexpr int ViewerThumbnailSide = 160;
constexpr qsizetype OutputLimit = ThumbnailSide * ThumbnailSide * 4;
constexpr int FontKind = 13;
constexpr int MediaKind = 14;
constexpr int FontHeader = 1024;
// Up to 48 full-width glyphs at 48 logical pixels, sampled at 2x, plus overhang.
constexpr int FontWidth = 6144;
constexpr int FontHeight = 144;
constexpr int FontSampleBytes = 192;
constexpr int DeadlineMs = 5000;
constexpr int FullDeadlineMs = 15000;
constexpr qsizetype FullOutputLimit = SourcePixels * 4;
#ifdef Q_OS_MACOS
constexpr qint64 RuntimeFileLimit = 16 * 1024 * 1024;
#else
constexpr qint64 RuntimeFileLimit = 0;
#endif
inline void append32(QByteArray &out, quint32 value) {
    char bytes[4];
    qToLittleEndian(value, bytes);
    out.append(bytes, 4);
}
inline quint32 read32(const QByteArray &input, qsizetype at) {
    // Both endpoints validate the complete fixed header before reading fields.
    return qFromLittleEndian<quint32>(input.constData() + at);
}
inline QByteArray format(int kind) {
    static const char *const names[] = {"",     "",     "png", "jpeg", "gif", "bmp", "ico",
                                        "webp", "tiff", "tga", "icns", "svg", "heic"};
    if (kind < 2 || kind > 12)
        return {};
#ifndef Q_OS_MACOS
    if (kind == 12)
        return {};
#endif
    return names[kind];
}
} // namespace ImagePreview
