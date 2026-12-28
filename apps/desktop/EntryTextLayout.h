#pragma once

#include "UiFonts.h"
#include <QAbstractTextDocumentLayout>
#include <QFontMetricsF>
#include <QPainter>
#include <QSet>
#include <QTextBlock>
#include <QThread>
#include <cmath>

// Plain text only. QTextDocument's block tree also indexes visual line counts.
// Unvisited paragraphs start with one row. Measuring a wrapped paragraph updates
// that index without laying out the paragraphs before or after it.
class EntryTextLayout final : public QAbstractTextDocumentLayout {
  public:
    EntryTextLayout(QTextDocument *doc, const QString &system)
        : QAbstractTextDocumentLayout(doc), m_system(system) {}

    qreal viewport(qreal top, qreal bottom) {
        const auto before = documentSize();
        const auto first = blockAt(top);
        const int start = first.blockNumber();
        int end = start;
        for (auto block = first; block.isValid() && y(block) <= bottom; block = block.next()) {
            shape(block);
            end = block.blockNumber();
        }
        // Keep a little overlap for scrolling back, but release glyph data from distant rows.
        const int buffer = end - start + 1;
        for (auto it = m_cached.begin(); it != m_cached.end();) {
            if (*it < start - buffer || *it > end + buffer) {
                auto block = document()->findBlockByNumber(*it);
                if (block.isValid()) {
                    block.layout()->setCacheEnabled(false);
                    block.layout()->clearLayout();
                }
                it = m_cached.erase(it);
            } else {
                ++it;
            }
        }
        if (before != documentSize())
            emit documentSizeChanged(documentSize());
        return m_longest;
    }

    int pageCount() const override {
        return 1;
    }
    QSizeF documentSize() const override {
        return {qMax(document()->textWidth(), m_longest),
                document()->lineCount() * m_height + 2 * margin()};
    }
    QRectF frameBoundingRect(QTextFrame *) const override {
        return {{0, 0}, documentSize()};
    }
    QRectF blockBoundingRect(const QTextBlock &block) const override {
        if (!block.isValid())
            return {};
        // Qt Quick also queries geometry during scene graph synchronization. The
        // render thread may read the row index, but must never mutate the document.
        if (QThread::currentThread() == thread())
            shape(block);
        return {margin(), y(block), documentSize().width() - 2 * margin(),
                block.lineCount() * m_height};
    }
    int hitTest(const QPointF &point, Qt::HitTestAccuracy accuracy) const override {
        const auto block = blockAt(point.y());
        if (!block.isValid())
            return -1;
        shape(block);
        if (!block.layout()->lineCount())
            return block.position();
        const auto local = point - block.layout()->position();
        const int index =
            qBound(0, int(std::floor(local.y() / m_height)), block.layout()->lineCount() - 1);
        const auto line = block.layout()->lineAt(index);
        if (accuracy == Qt::ExactHit && !line.naturalTextRect().contains(local))
            return -1;
        return block.position() +
               line.xToCursor(local.x(), accuracy == Qt::ExactHit
                                             ? QTextLine::CursorOnCharacter
                                             : QTextLine::CursorBetweenCharacters);
    }
    void draw(QPainter *painter, const PaintContext &context) override {
        const auto clip = context.clip.isValid() ? context.clip : QRectF(QPointF(), documentSize());
        for (auto block = blockAt(clip.top()); block.isValid() && y(block) <= clip.bottom();
             block = block.next()) {
            shape(block);
            QList<QTextLayout::FormatRange> ranges;
            for (const auto &selection : context.selections) {
                int start = qMax(block.position(), selection.cursor.selectionStart());
                int end = qMin(block.position() + block.length(), selection.cursor.selectionEnd());
                if (end > start)
                    ranges.append({start - block.position(), end - start, selection.format});
            }
            block.layout()->draw(painter, block.layout()->position(), ranges, clip);
            if (context.cursorPosition >= 0 && block.contains(context.cursorPosition))
                block.layout()->drawCursor(painter, block.layout()->position(),
                                           context.cursorPosition - block.position());
        }
    }

  protected:
    void documentChanged(int from, int removed, int added) override {
        auto *doc = document();
        if (!doc->isLayoutEnabled())
            return;
        // Qt Quick walks the root frame on the render thread during sync.
        // Create it here on the document's owner, including after setPlainText().
        doc->rootFrame();
        const auto option = doc->defaultTextOption();
        const auto width = doc->textWidth();
        const bool reset = m_font != doc->defaultFont() || width != m_width ||
                           option.wrapMode() != m_wrap ||
                           (from == 0 && added >= doc->characterCount());
        if (reset || m_blocks != doc->blockCount()) {
            m_cached.clear();
            m_blocks = doc->blockCount();
        } else {
            const auto first = doc->findBlock(from).blockNumber();
            const auto last =
                doc->findBlock(qMin(from + added, doc->characterCount() - 1)).blockNumber();
            m_cached.removeIf([=](int n) { return n >= first && n <= last; });
        }
        if (reset) {
            m_font = doc->defaultFont();
            m_height = qMax(1., std::ceil(QFontMetricsF(m_font).height()));
            m_width = width;
            m_wrap = option.wrapMode();
            m_longest = 0;
            if (doc->lineCount() != doc->blockCount())
                for (auto b = doc->begin(); b.isValid(); b = b.next())
                    b.setLineCount(1);
        }
        Q_UNUSED(removed);
        if (doc->blockCount() > 0)
            shape(doc->findBlock(qMin(from, doc->characterCount() - 1)));
        emit documentSizeChanged(documentSize());
        emit update();
    }

  private:
    qreal margin() const {
        return document()->documentMargin();
    }
    qreal y(const QTextBlock &block) const {
        return margin() + block.firstLineNumber() * m_height;
    }
    QTextBlock blockAt(qreal top) const {
        const auto row = int(std::floor((top - margin()) / m_height));
        return document()->findBlockByLineNumber(qBound(0, row, document()->lineCount() - 1));
    }
    void shape(QTextBlock block) const {
        if (!block.isValid())
            return;
        auto *layout = block.layout();
        layout->setPosition({margin(), y(block)});
        if (m_cached.contains(block.blockNumber()) && layout->lineCount() > 0)
            return;
        if (!m_system.isEmpty())
            UiFonts::applyEditorFonts(document(), block.position(), 0, m_system, m_han);
        const auto option = document()->defaultTextOption();
        const bool wrap = option.wrapMode() != QTextOption::NoWrap && m_width > 0;
        layout->setTextOption(option);
        layout->setCacheEnabled(true);
        layout->beginLayout();
        while (true) {
            auto line = layout->createLine();
            if (!line.isValid())
                break;
            line.setLineWidth(wrap ? qMax(1., m_width - 2 * margin()) : 1e8);
            line.setPosition({0, (layout->lineCount() - 1) * m_height});
            if (!wrap)
                m_longest = qMax(m_longest, std::ceil(line.naturalTextWidth()));
        }
        layout->endLayout();
        block.setLineCount(qMax(1, layout->lineCount()));
        m_cached.insert(block.blockNumber());
    }
    const QString m_system;
    mutable QString m_han;
    QFont m_font;
    qreal m_width = -1, m_height = 1;
    QTextOption::WrapMode m_wrap = QTextOption::NoWrap;
    int m_blocks = 0;
    mutable qreal m_longest = 0;
    mutable QSet<int> m_cached;
};
