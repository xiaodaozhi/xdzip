#pragma once
#include "../UiFont.h"
#include <QDir>
#include <QGlyphRun>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTextLayout>

namespace test_fonts {
inline void prepare() {
#ifdef Q_OS_WIN
    if (QGuiApplication::platformName() != "offscreen")
        return;
    // The offscreen plugin has no DirectWrite system font database.
    const QDir fonts(qEnvironmentVariable("WINDIR") + "/Fonts");
    for (const auto *name : {"segoeui.ttf", "segoeuib.ttf", "msyh.ttc", "msyhbd.ttc"}) {
        const auto families = QFontDatabase::applicationFontFamilies(
            QFontDatabase::addApplicationFont(fonts.filePath(name)));
        if (families.isEmpty())
            continue;
        if (QString::fromLatin1(name) == "segoeui.ttf") {
            auto font = QGuiApplication::font();
            font.setFamily(families.first());
            QGuiApplication::setFont(font);
        } else if (QString::fromLatin1(name) == "msyh.ttc") {
            QFontDatabase::addApplicationFallbackFontFamily(QChar::Script_Han, families.first());
        }
    }
#endif
}

inline bool hasGlyphs(const QString &text, const QFont &font) {
    QTextLayout layout(text, font);
    layout.beginLayout();
    auto line = layout.createLine();
    if (line.isValid())
        line.setLineWidth(10000000);
    layout.endLayout();
    const auto runs = layout.glyphRuns();
    for (const auto &run : runs)
        if (run.glyphIndexes().contains(0))
            return false;
    return !runs.isEmpty();
}

inline bool check(const QString &text, const QFont &font) {
    if (text.isEmpty() || hasGlyphs(text, font))
        return true;
    for (const auto c : text.toUcs4()) {
        const char32_t code = c;
        if (!hasGlyphs(QString::fromUcs4(&code, 1), font)) {
            qWarning() << "Missing screenshot glyph" << QString("U+%1").arg(c, 4, 16, QChar('0'))
                       << font.family();
            return false;
        }
    }
    qWarning() << "Incomplete screenshot glyph run" << font.family();
    return false;
}

inline bool install() {
    if (!installUiFont())
        return false;
    const auto font = systemUserDataFont(QGuiApplication::font());
    return check(QStringLiteral("文件内容校验失败，未提交的文件已丢弃。已处理 2 个文件"), font);
}

inline bool inspect(QQuickItem *item) {
    if (!item->isVisible() || item->opacity() == 0 || item->property("inReusePool").toBool())
        return true;
    if (item->inherits("QQuickText") || item->inherits("QQuickTextInput") ||
        item->inherits("QQuickTextEdit")) {
        const auto text = item->inherits("QQuickTextInput")
                              ? item->property("displayText").toString()
                              : item->property("text").toString();
        QString sample;
        for (const auto c : text.toUcs4()) {
            const auto script = QChar::script(c);
            if (script == QChar::Script_Han || script == QChar::Script_Hangul ||
                script == QChar::Script_Hiragana || script == QChar::Script_Katakana ||
                (c >= 0x3000 && c <= 0x303f) || (c >= 0xff01 && c <= 0xff60))
                sample.append(QChar::fromUcs4(c));
        }
        if (!check(sample, item->property("font").value<QFont>()))
            return false;
    }
    for (auto *child : item->childItems())
        if (!inspect(child))
            return false;
    return true;
}

inline QImage capture(QQuickWindow *window) {
    auto image = window->grabWindow();
    return inspect(window->contentItem()) ? image : QImage{};
}
} // namespace test_fonts
