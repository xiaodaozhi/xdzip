#include "UiFonts.h"
#include <QMap>
#include <QStringList>
#include <QTimer>

QString UiFonts::editorFamily() const {
    static const QString family =
        QFontDatabase::applicationFontFamilies(QFontDatabase::addApplicationFont(QStringLiteral(
                                                   ":/xdzip/fonts/xdzip-editor-mono.ttf")))
            .value(0);
    return family;
}

QFont UiFonts::editorTextFont(qreal pixelSize) const {
    QFont font;
    font.setFamilies(editorFamily().isEmpty() ? QStringList{systemFamily()}
                                              : QStringList{editorFamily(), systemFamily()});
    font.setPixelSize(qRound(pixelSize));
    return font;
}

bool UiFonts::prepareRecentFonts(const QStringList &paths, qreal scale) {
#ifdef Q_OS_WIN
    if (QGuiApplication::platformName() != "windows")
        return true;

    // A short sample per writing system warms the Windows fallback lookup without
    // laying out every history entry before the user can open the menu.
    QMap<QChar::Script, QString> samples;
    for (const auto &path : paths) {
        const auto name = QStringView(path).sliced(path.lastIndexOf('/') + 1);
        for (char32_t ch : name.toUcs4()) {
            if (ch <= 0x7f)
                continue;
            const auto script = QChar::script(ch);
            if (m_preparedRecentScripts.contains(script))
                continue;
            auto &sample = samples[script];
            if (sample.size() < 16)
                sample.append(QString::fromUcs4(&ch, 1));
        }
    }
    if (samples.isEmpty())
        return true;
    if (m_recentFontWorker)
        return false;

    const auto family = systemFamily();
    m_recentFontWorker.reset(QThread::create([family, samples, scale] {
        QFont font(family);
        for (const auto size : {qRound(13 * scale), qRound(12 * scale)}) {
            font.setPixelSize(size);
            const QFontMetricsF metrics(font);
            for (const auto &text : samples)
                (void)metrics.horizontalAdvance(text);
        }
    }));
    connect(m_recentFontWorker.get(), &QThread::finished, this, [this, scripts = samples.keys()] {
        for (auto script : scripts)
            m_preparedRecentScripts.insert(script);
        m_recentFontWorker.reset();
        emit recentFontsPrepared();
    });
    // The click may also be opening a popup. Finish its immediate layout before
    // taking the font database lock on the worker.
    QTimer::singleShot(0, this, [this] { m_recentFontWorker->start(); });
    return false;
#else
    Q_UNUSED(paths);
    Q_UNUSED(scale);
    return true;
#endif
}
