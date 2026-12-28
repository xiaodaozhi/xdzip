#pragma once

#include <QFutureWatcher>
#include <QPromise>
#include <QThreadPool>
#include <type_traits>
#include <utility>

namespace xdzip {
// Work owns its inputs. Only the completion, delivered on the owner's thread, may touch UI
// state. Destroying the owner disconnects it without waiting on a filesystem operation.
template <typename Work, typename Done> void runForUi(QObject *owner, Work work, Done done) {
    using Value = std::invoke_result_t<Work &>;
    auto *watcher = new QFutureWatcher<Value>(owner);
    QObject::connect(watcher, &QFutureWatcher<Value>::finished, owner,
                     [watcher, done = std::move(done)]() mutable {
                         watcher->deleteLater();
                         done(watcher->future().takeResult());
                     });
    QPromise<Value> promise;
    promise.start();
    watcher->setFuture(promise.future());
    QThreadPool::globalInstance()->start(
        [work = std::move(work), promise = std::move(promise)]() mutable {
            promise.addResult(work());
            promise.finish();
        });
}
} // namespace xdzip
