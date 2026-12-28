#include "UiFonts.h"
#include <QMap>
#include <QStringList>
#include <QTextBlock>
#include <QTextDocument>
#include <QTimer>

QString UiFonts::editorFamily() const {
    return QGuiApplication::instance()->property("xdzipEditorFontFamily").toString();
}

QFont UiFonts::editorTextFont(qreal pixelSize) const {
    QFont font;
    const auto mono = editorFamily();
    if (mono.isEmpty())
        font.setFamily(systemFamily());
    else if (QGuiApplication::platformName() != "windows")
        font.setFamilies({mono, systemFamily()});
    else
        font.setFamily(mono);
    font.setPixelSize(qRound(pixelSize));
    return font;
}

namespace {
// Qt 6.8 eagerly appends platform fallbacks to a multi-family QFont. On Windows
// use single-family layout ranges instead. They never enter the text or undo log.
void applyEditorFonts(QTextDocument *document, int from, int added, const QString &system,
                      QString &han) {
    constexpr int editorFont = QTextFormat::UserProperty + 2;
    for (auto block = document->findBlock(from);
         block.isValid() && block.position() <= from + added; block = block.next()) {
        const auto text = block.text();
        auto *layout = block.layout();
        auto formats = layout->formats();
        formats.removeIf([](const auto &r) { return r.format.hasProperty(editorFont); });
        const auto familyFor = [&](QChar c) -> const QString & {
            const auto code = c.unicode();
            if (c.script() != QChar::Script_Han && c.script() != QChar::Script_Bopomofo &&
                !(code >= 0x3000 && code <= 0x303f) && !(code >= 0xff01 && code <= 0xff60))
                return system;
            if (han.isEmpty()) {
                const auto raw = QRawFont::fromFont(QFont(system));
                han = raw.supportsCharacter(u'中') ? system : QStringLiteral("Microsoft YaHei UI");
            }
            return han;
        };
        int start = 0;
        while (start < text.size()) {
            if (text.at(start).unicode() < 128) {
                ++start;
                continue;
            }
            const auto &family = familyFor(text.at(start));
            int end = start + 1;
            while (end < text.size() && text.at(end).unicode() >= 128 &&
                   familyFor(text.at(end)) == family)
                ++end;
            QTextCharFormat format;
            format.setProperty(editorFont, true);
            format.setFontFamilies({family});
            formats.append({start, end - start, format});
            start = end;
        }
        if (formats != layout->formats())
            layout->setFormats(formats);
    }
}
} // namespace

void UiFonts::installEditorFonts(QTextDocument *document, const QString &system) {
    if (QGuiApplication::platformName() != "windows")
        return;
    QString han;
    applyEditorFonts(document, 0, document->characterCount(), system, han);
    // contentsChange runs before layout, on the document's current owning thread.
    QObject::connect(document, &QTextDocument::contentsChange, document,
                     [document, system, han](int from, int, int added) mutable {
                         applyEditorFonts(document, from, added, system, han);
                     });
}

void UiFonts::prepareReviewText(QQuickTextDocument *target) const {
    if (target && target->textDocument())
        installEditorFonts(target->textDocument(), systemFamily());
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
