#pragma once

#include <QDebug>
#include <QLoggingCategory>
#include <QThread>
#include <chrono>

namespace xdzip {
inline const QLoggingCategory &editorLatencyLog() {
    static const QLoggingCategory category("xdzip.editor.latency", QtWarningMsg);
    return category;
}

inline qint64 editorTimeUs() {
    return std::chrono::duration_cast<std::chrono::microseconds>(
               std::chrono::steady_clock::now().time_since_epoch())
        .count();
}

// Use the same monotonic clock in QML, the GUI, the runtime receiver and the renderer.
// Log stage labels and elapsed times only.
inline void traceEditorStage(QStringView stage, qint64 durationUs = -1) {
    qCDebug(editorLatencyLog).noquote()
        << editorTimeUs() << (QThread::isMainThread() ? "gui" : "worker") << stage << durationUs;
}
} // namespace xdzip
