#include "BrowserRequestTests.h"

#include "BrowserController.h"
#include "RuntimeConnection.h"
#include <QClipboard>
#include <QFile>
#include <QGuiApplication>
#include <QSaveFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <algorithm>
#include <thread>

void BrowserRequestTests::pagedModelKeepsLogicalRowsAndSelectionWithinItsCacheBudget() {
    ArchiveTableModel model;
    auto page = [](int first, int count) {
        QList<BrowserRow> rows;
        for (int i = 0; i < count; ++i) {
            BrowserRow row;
            row.id = QString::number(first + i + 1);
            row.cells = {QStringLiteral("item-%1.txt").arg(first + i), "0", "0", "TXT", ""};
            rows.append(row);
        }
        return rows;
    };
    model.replacePaged(1000000, page(0, 128), "12.3.1");
    QCOMPARE(model.rowCount(), 1000000);
    QSignalSpy missing(&model, &ArchiveTableModel::pageNeeded);
    QVERIFY(!model.data(model.index(999999, 0), Qt::DisplayRole).isValid());
    QVERIFY(!missing.isEmpty());
    QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
    model.installPage(999936, page(999936, 64));
    QCOMPARE(changed.size(), 1);
    QCOMPARE(changed.first()[0].value<QModelIndex>().row(), 999936);
    QCOMPARE(changed.first()[1].value<QModelIndex>().row(), 999999);
    QCOMPARE(model.data(model.index(999999, 0), Qt::DisplayRole).toString(), "item-999999.txt");
    model.selectOnly(999999);
    QCOMPARE(model.selectedCount(), 1);
    QCOMPARE(model.physicalSelectedIds(), QStringList{"1000000"});
    model.selectAll(true);
    QCOMPARE(model.selectedCount(), 1000000);
    model.select(999999);
    QCOMPARE(model.selectedCount(), 999999);
    QCOMPARE(model.selectedIds(), QStringList{"q12.3.1:0:999998"});
    for (int i = 1; i < 12; ++i)
        model.installPage(i * 128, page(i * 128, 128));
    QVERIFY(model.cachedCount() <= 1024);
    QCOMPARE(model.selectedCount(), 999999);
    QVERIFY(model.invert());
    QCOMPARE(model.selectedCount(), 1);
    QVERIFY(model.isSelected(999999));
    QVERIFY(model.invert());
    QCOMPARE(model.selectedCount(), 999999);
    model.replace({});
    QCOMPARE(model.rowCount(), 0);
    QCOMPARE(model.selectedCount(), 0);
    QVERIFY(model.selectedIds().isEmpty());
}

void BrowserRequestTests::disjointSelectionLimitKeepsAnchorAndReportsCount() {
    BrowserController c;
    c.m_ready = true;
    c.m_model.replacePaged(10000, {}, "1.1.1");
    for (int offset = 0; offset <= 8192; offset += 128) {
        QList<BrowserRow> rows;
        for (int i = 0; i < 128; ++i) {
            BrowserRow row;
            row.id = QString::number(offset + i + 1);
            row.cells = {row.id, "0", "0", "", ""};
            rows.append(row);
        }
        c.m_model.installPage(offset, rows);
        if (offset != 8192)
            for (int i = 0; i < 128; i += 2)
                QVERIFY(c.m_model.select(offset + i));
    }
    c.m_selectionAnchorRow = 8190;
    c.selectRow(8192);
    QCOMPARE(c.m_model.selectedCount(), 4096);
    QVERIFY(!c.m_model.isSelected(8192));
    QCOMPARE(c.m_selectionAnchorRow, 8190);
    QVERIFY(!c.message().isEmpty());

    // Extend the final range, then attempt to split it into a 4097th range.
    QVERIFY(c.m_model.select(8191));
    QVERIFY(c.m_model.select(8192));
    c.selectRow(8191);
    QCOMPARE(c.m_model.selectedCount(), 4098);
    QVERIFY(c.m_model.isSelected(8191));
    QCOMPARE(c.m_selectionAnchorRow, 8190);
}

void BrowserRequestTests::viewportActivationBoundToOriginalQuery() {
    for (const bool stale : {false, true}) {
        BrowserController c;
        c.m_ready = c.m_busy = c.m_hasPayload = true;
        c.m_session = "3";
        c.m_pageQuery = c.m_pageGeneration = c.m_pageRevision = 1;
        c.m_result.kind = BrowserController::RequestKind::ViewportPage;
        c.m_result.session = c.m_session;
        c.m_result.query = c.m_result.generation = c.m_result.revision = 1;
        c.m_result.viewportOffset = 128;
        BrowserRow dir;
        dir.id = dir.navigationId = "d1";
        dir.navigable = dir.directory = true;
        dir.path = "folder/";
        dir.cells = {"folder", "", "", "", ""};
        c.m_model.replacePaged(2000, {dir}, "1.1.1");
        c.selectOnlyRow(0);
        c.copySelection(false);
        QCOMPARE(QGuiApplication::clipboard()->text(), QStringLiteral("folder"));
        c.openContextEntry("3", "d1");
        QVERIFY(c.m_result.activation.has_value());
        if (stale)
            ++c.m_pageQuery;
        xdzip::reader::Event event{};
        c.finishRequest(event);
        QCOMPARE(c.m_directory, stale ? QString{} : QStringLiteral("d1"));
    }
}

void BrowserRequestTests::realLargeArchiveFetchesDistantRowsAndReplacesItsQuery() {
    const auto fixture = qEnvironmentVariable("XDZIP_LARGE_INDEX_FIXTURE");
    if (fixture.isEmpty())
        QSKIP("Owned large-index fixture was not requested");
    QVERIFY(QFile::exists(fixture));
    BrowserController controller;
    controller.openPath(fixture);
    QTRY_VERIFY_WITH_TIMEOUT(controller.ready() && !controller.busy(), 15000);
    QCOMPARE(controller.archiveTotal(), 1000000);
    auto *model = qobject_cast<ArchiveTableModel *>(controller.entries());
    QVERIFY(model && model->paged());
    QVERIFY(model->cachedCount() <= 1024);
    const int finalRow = model->rowCount() - 1;
    model->data(model->index(finalRow, 0), Qt::DisplayRole);
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && model->rowAt(finalRow), 10000);
    const int last = model->rowAt(finalRow)->directory ? finalRow - 1 : finalRow;
    QVERIFY(model->rowAt(last));
    QVERIFY(model->cachedCount() <= 1024);
    QCOMPARE(model->rowAt(last)->id, "1000000");
    for (int offset = 128; offset <= 1024; offset += 128) {
        model->data(model->index(offset, 0), Qt::DisplayRole);
        QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && model->rowAt(offset), 10000);
    }
    QVERIFY(!model->rowAt(finalRow));
    controller.selectAll(true);     // Starts an uncached detail lookup for the last row.
    controller.selectOnlyRow(1024); // A newer user intent must win that race.
    const auto selectedId = model->rowAt(1024)->id;
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && model->rowAt(finalRow), 10000);
    QCOMPARE(controller.detail().value("id").toString(), selectedId);
    model->data(model->index(last, 0), Qt::DisplayRole);
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && model->rowAt(last), 10000);
    controller.selectOnlyRow(last);
    QCOMPARE(controller.selectedCount(), 1);
    QVERIFY(controller.canPreflight());
    QSignalSpy extraction(&controller, &BrowserController::extractionReady);
    controller.prepareExtraction(false);
    QTRY_VERIFY(!controller.busy());
    QCOMPARE(extraction.count(), 1);
    QCOMPARE(controller.m_extractionSelectors, QStringList{"1000000"});
    // A query smaller than the model cache can still span several transport batches.
    // Its continuation must never emit the idle state of a viewport page fetch.
    const auto previousQuery = controller.committedQueryId();
    bool reportedIdleBeforeCommit = false;
    const auto observation = connect(&controller, &BrowserController::changed, this, [&] {
        if (controller.committedQueryId() == previousQuery && !controller.browsingBusy())
            reportedIdleBeforeCommit = true;
    });
    controller.search("item-000");
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && controller.total() == 990, 10000);
    disconnect(observation);
    QVERIFY(!reportedIdleBeforeCommit);
    QVERIFY(!model->paged());
    QCOMPARE(model->rowCount(), 990);
    QCOMPARE(controller.selectedCount(), 0);
    const auto searchQuery = controller.committedQueryId();
    controller.sortByColumn(1);
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && controller.committedQueryId() > searchQuery,
                             10000);
    QCOMPARE(model->rowCount(), 990);
    controller.search(QString());
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && model->paged(), 10000);
    controller.search("099999");
    QTRY_VERIFY_WITH_TIMEOUT(!controller.busy() && controller.total() == 1, 10000);
    QCOMPARE(model->rowCount(), 1);
    QCOMPARE(controller.selectedCount(), 0);
    QCOMPARE(controller.m_extractionSelectors, QStringList{"1000000"});
}

void BrowserRequestTests::taskAdmissionCountsOriginatingRequestOnce_data() {
    QTest::addColumn<int>("kind");
    QTest::addColumn<int>("ordering");
    for (int kind = 0; kind < 3; ++kind)
        for (int ordering = 0; ordering < 4; ++ordering)
            QTest::newRow(qPrintable(QString("kind-%1-order-%2").arg(kind).arg(ordering)))
                << kind << ordering;
}

void BrowserRequestTests::taskAdmissionCountsOriginatingRequestOnce() {
    QFETCH(int, kind);
    QFETCH(int, ordering);
    BrowserController controller;
    controller.m_pending = 10001;
    controller.m_busy = true;
    controller.m_result = {};
    using RequestKind = BrowserController::RequestKind;
    controller.m_result.kind = kind == 0   ? RequestKind::Extraction
                               : kind == 1 ? RequestKind::Creation
                                           : RequestKind::ArchiveCheck;
    controller.m_result.taskSession = kind == 1 ? 0 : 23;
    const auto session = controller.m_result.taskSession;
    QCOMPARE(controller.activeTaskCount(), 1);
    QSignalSpy started(&controller, kind == 0   ? &BrowserController::extractionStarted
                                    : kind == 1 ? &BrowserController::creationStarted
                                                : &BrowserController::archiveTestStarted);
    xdzip::reader::Event event{};
    event.kind = xdzip::reader::EventKind::TaskUpdate;
    event.request_id = 10000;
    event.task.id = 7;
    event.task.session = session;
    event.task.status = rust::String("running");
    controller.receive(event);
    QCOMPARE(controller.activeTaskCount(), 2);
    QVERIFY(controller.m_result.taskId.isEmpty());
    event.request_id = 10001;
    event.task.id = 8;
    event.task.session = session + 1;
    controller.receive(event);
    QCOMPARE(controller.activeTaskCount(), 3);
    QVERIFY(controller.m_result.taskId.isEmpty());
    // An uncorrelated snapshot cannot consume a pending request's placeholder.
    event.request_id = 0;
    event.task.id = 10;
    event.task.session = session;
    controller.receive(event);
    QCOMPARE(controller.activeTaskCount(), 4);
    QVERIFY(controller.m_result.taskId.isEmpty());
    const auto accept = [&] {
        xdzip::reader::Event accepted{};
        accepted.kind = xdzip::reader::EventKind::TaskAccepted;
        accepted.request_id = 10001;
        accepted.task.id = 9;
        controller.receive(accepted);
    };
    if (ordering == 0)
        accept();
    event.request_id = 10001;
    event.task.id = 9;
    event.task.status = rust::String("waiting_password");
    event.task.password_prompt_id = 4;
    controller.receive(event);
    QCOMPARE(controller.activeTaskCount(), 4);
    QCOMPARE(controller.tasks().size(), 4);
    QCOMPARE(controller.m_result.observedTask, quint64(9));
    QCOMPARE(controller.m_result.taskId, ordering == 0 ? QStringLiteral("9") : QString{});
    QCOMPARE(controller.passwordPrompt().value("taskId").toString(), QStringLiteral("9"));
    QVERIFY(controller.taskStarting());
    QVERIFY(started.isEmpty());
    QCOMPARE(controller.m_hasPayload, ordering == 0);
    for (const auto *status : {"running", "waiting", "cancelling", "cleaning"}) {
        event.task.status = rust::String(status);
        event.task.password_prompt_id = 0;
        controller.receive(event);
        QCOMPARE(controller.activeTaskCount(), 4);
    }
    if (ordering == 2) {
        event.task.status = rust::String("cancelled");
        controller.receive(event);
        QCOMPARE(controller.activeTaskCount(), 3);
    }
    if (ordering == 1 || ordering == 2)
        accept();
    QCOMPARE(controller.activeTaskCount(), ordering == 2 ? 3 : 4);
    event.kind = xdzip::reader::EventKind::Finished;
    if (ordering == 3)
        event.error = rust::String("cancelled");
    controller.receive(event);
    QVERIFY(!controller.taskStarting());
    QCOMPARE(started.count(), ordering == 3 ? 0 : 1);
    if (ordering != 3)
        QCOMPARE(started.first().first().toString(), QStringLiteral("9"));
    QCOMPARE(controller.activeTaskCount(), ordering == 2 ? 3 : 4);
    event.kind = xdzip::reader::EventKind::TaskUpdate;
    event.task.status = rust::String("cancelled");
    controller.receive(event);
    QCOMPARE(controller.activeTaskCount(), 3);
    for (const quint64 id : {7, 8, 10}) {
        event.task.id = id;
        controller.receive(event);
    }
    QCOMPARE(controller.activeTaskCount(), 0);
    controller.requestClose();
    QTRY_VERIFY(controller.requestClose());
}

void BrowserRequestTests::unknownSizesRemainDistinctFromEmptyFilesAndNavigationSelection() {
    BrowserController controller;
    controller.m_pending = 10001;
    xdzip::reader::Event page{};
    page.kind = xdzip::reader::EventKind::Page;
    page.request_id = 10001;
    page.query = page.revision = page.session = 1;
    page.total = page.archive_total = 4;
    page.format = rust::String("RAR");
    for (int i = 0; i < 4; ++i) {
        xdzip::reader::Row row{};
        row.id = rust::String(i == 3 ? "d1" : std::to_string(i + 1));
        row.name = rust::String(i == 3 ? "folder/" : "file" + std::to_string(i + 1));
        row.size = i == 2 ? 7 : 0;
        row.size_known = i == 1 || i == 2;
        if (i == 1)
            row.modified_dos =
                ((2026 - 1980) << 25) | (10 << 21) | (15 << 16) | (12 << 11) | (34 << 5) | (56 / 2);
        row.physical = i != 3;
        row.directory = i == 3;
        page.rows.push_back(std::move(row));
    }
    controller.m_result.kind = BrowserController::RequestKind::Preflight;
    controller.receive(page);
    QCOMPARE(controller.m_result.error, QStringLiteral("stale_query"));
    QVERIFY(controller.m_result.rows.isEmpty());
    controller.m_result = {};
    controller.m_result.kind = BrowserController::RequestKind::Query;
    controller.receive(page);
    QVERIFY(controller.m_result.error.isEmpty());
    QCOMPARE(controller.m_result.rows.size(), 4);
    controller.m_model.replace(std::move(controller.m_result.rows));
    controller.m_pending = 0;
    controller.m_ready = true;
    QVERIFY(controller.m_model.rowAt(0)->cells[1].isEmpty());
    QVERIFY(controller.m_model.rowAt(0)->status.contains(qtTrId("archive.unknownSize")));
    QVERIFY(!controller.m_model.rowAt(3)->status.contains(qtTrId("archive.unknownSize")));
    QCOMPARE(controller.m_model.rowAt(1)->cells[1], QStringLiteral("0"));
    controller.m_model.select(1);
    QCOMPARE(controller.selectedBytes(), QStringLiteral("0"));
    controller.showRowDetail(1);
    QCOMPARE(controller.detail().value("modified").toString(),
             QStringLiteral("2026/10/15 12:34:56"));
    QCOMPARE(controller.m_model.rowAt(1)->cells[4], QStringLiteral("2026/10/15"));
    QVERIFY(controller.canPreflight());
    controller.m_model.select(0);
    QVERIFY(controller.selectedBytes().isEmpty());
    controller.showRowDetail(0);
    QVERIFY(controller.detail().value("modified").toString().isEmpty());
    QVERIFY(controller.m_model.rowAt(0)->cells[4].isEmpty());
    QVERIFY(controller.canPreflight());
    // Output preview accepts implicit folders, while their sizes remain absent.
    controller.m_model.select(3);
    QVERIFY(controller.canPreflight());
    controller.m_model.select(0);
    controller.m_model.select(3);
    controller.m_model.select(2);
    QCOMPARE(controller.selectedBytes(), QStringLiteral("7"));
    QVERIFY(controller.canPreflight());
}

void BrowserRequestTests::
    encryptedOpenAmbiguityReusesThePasswordPromptWithoutClaimingVerifierFailure() {
    BrowserController controller;
    quint64 previous = 0;
    for (const auto *code : {"password_required", "wrong_password", "password_or_integrity"}) {
        controller.m_pending = 10001;
        controller.m_busy = true;
        controller.m_title = QStringLiteral("owned-encrypted-header.7z");
        controller.m_result = {};
        controller.m_result.kind = BrowserController::RequestKind::Open;
        xdzip::reader::Event event{};
        event.kind = xdzip::reader::EventKind::Finished;
        event.request_id = 10001;
        event.error = rust::String(code);
        controller.receive(event);
        const auto prompt = controller.passwordPrompt();
        QCOMPARE(prompt.value("kind").toString(), QStringLiteral("open"));
        QCOMPARE(prompt.value("retry").toBool(), QString::fromLatin1(code) != "password_required");
        const auto token = prompt.value("promptId").toString().toULongLong();
        QVERIFY(token > previous);
        previous = token;
        QVERIFY(!controller.submitPassword("open", QString::number(token + 1), "ignored"));
        controller.m_openPasswordPrompt.clear();
    }
    QCOMPARE(BrowserController::explain("password_or_integrity"), qtTrId("password.ambiguous"));
}

void BrowserRequestTests::mailboxBackpressureShutdownAndIdle() {
    RuntimeConnection connection;
    QSignalSpy disconnected(&connection, &RuntimeConnection::disconnected);
    QSet<quint64> accepted;
    QSet<quint64> finished;
    bool duplicate = false;
    bool probeScheduled = false;
    bool guiYieldedBeforeDrainCompleted = false;
    connection.setConsumer([&](const xdzip::reader::Event &event) {
        if (!probeScheduled) {
            probeScheduled = true;
            // Posted during the first batch, before drain posts its continuation. Unlike a
            // millisecond timer, this tests yielding independently of machine speed.
            QMetaObject::invokeMethod(
                &connection,
                [&] { guiYieldedBeforeDrainCompleted = finished.size() < accepted.size(); },
                Qt::QueuedConnection);
        }
        if (event.kind == xdzip::reader::EventKind::Finished &&
            accepted.contains(event.request_id)) {
            duplicate |= finished.contains(event.request_id);
            finished.insert(event.request_id);
        }
    });
    QElapsedTimer limit;
    limit.start();
    // Deliberately do not drain GUI notifications while filling both bounded transports.
    while (connection.statistics().peakQueued < 256 && limit.elapsed() < 5000) {
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::Snapshot;
        const auto result = connection.submit(std::move(command));
        if (result.status == xdzip::reader::Admission::Accepted)
            accepted.insert(result.request_id);
        else
            QVERIFY(result.status == xdzip::reader::Admission::Busy);
        std::this_thread::yield();
    }
    QCOMPARE(connection.statistics().peakQueued, std::size_t(256));
    QVERIFY(connection.statistics().peakBytes <= xdzip::reader::mailbox_byte_limit());
    connection.shutdown();
    connection.shutdown();
    QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, 5000);
    QVERIFY(disconnected.first().first().toBool());
    QCOMPARE(finished, accepted);
    QVERIFY(!duplicate);
    QVERIFY(guiYieldedBeforeDrainCompleted);
    QVERIFY(connection.stopped());
    const auto notifications = connection.statistics().notifications;
    QTest::qWait(30);
    QCOMPARE(connection.statistics().notifications, notifications);
}

void BrowserRequestTests::nestedChangesReachTheOuterFile() {
    QTemporaryDir dir;
    const auto path = dir.filePath("outer.zip");
    QVERIFY(dir.isValid() &&
            QFile::copy(QStringLiteral(XDZIP_READONLY_FIXTURES "/nested.zip"), path));
    BrowserController reader;
    reader.m_temporaryCacheOverride = dir.filePath("cache");
    auto row = [&](const QString &name) {
        for (int i : reader.m_model.cachedRows())
            if (reader.m_model.rowAt(i)->cells.first() == name)
                return i;
        return -1;
    };
    auto enter = [&](const QString &name, const QString &child) {
        QTRY_VERIFY(!reader.busy() && row(name) >= 0);
        reader.enterDirectory(row(name));
        QTRY_VERIFY_WITH_TIMEOUT(!reader.busy() && row(child) >= 0, 10000);
    };
    reader.openPath(path);
    enter("folder", "middle.tar");
    enter("middle.tar", "docs");
    enter("docs", "inside.ZIP");
    enter("inside.ZIP", "note.txt");
    const auto inner = reader.place();
    QCOMPARE(inner.value("layers").toList().size(), 2);
    reader.travel(false);
    QTRY_VERIFY_WITH_TIMEOUT(!reader.busy() && reader.canForward() && row("inside.ZIP") >= 0,
                             10000);
    reader.travel(true);
    QTRY_VERIFY_WITH_TIMEOUT(!reader.busy() && !reader.restoringPlace() && row("note.txt") >= 0,
                             10000);
    const int file = row("note.txt");
    QVERIFY(file >= 0);
    reader.selectOnlyRow(file);
    const auto intent =
        reader.prepareEntryEdit(file, reader.sessionId(), reader.m_model.rowAt(file)->id, true);
    QVERIFY(reader.startEntryEdit(intent.value("token").toString(), "changed.txt"));
    QTRY_VERIFY_WITH_TIMEOUT(reader.ready() && !reader.browsingBusy() &&
                                 reader.activeTaskCount() == 0 && reader.title() == "outer.zip",
                             15000);
    QCOMPARE(reader.sourcePath(), path);
    reader.openPath(path);
    enter("folder", "middle.tar");
    enter("middle.tar", "docs");
    enter("docs", "inside.ZIP");
    enter("inside.ZIP", "changed.txt");
    QCOMPARE(row("note.txt"), -1);
    QVERIFY(row("changed.txt") >= 0);
    reader.selectOnlyRow(row("changed.txt"));
    reader.requestPreview(reader.m_model.rowAt(row("changed.txt"))->id);
    QTRY_COMPARE(reader.contentPreview().value("text").toString(), QStringLiteral("inner bytes"));
}
void BrowserRequestTests::progressBurstsKeepTransitionsImmediate() {
    BrowserController reader;
    QSignalSpy changes(&reader, &BrowserController::tasksChanged);
    xdzip::reader::Event event{};
    event.kind = xdzip::reader::EventKind::TaskUpdate;
    event.task.id = 7;
    event.task.status = rust::String("running");
    reader.receive(event);
    QCOMPARE(changes.size(), 1);
    for (int i = 0; i < 32; ++i)
        reader.receive(event);
    QCOMPARE(changes.size(), 1);
    QTRY_COMPARE(changes.size(), 2);
    reader.receive(event);
    event.task.status = rust::String("waiting_password");
    reader.receive(event);
    QCOMPARE(changes.size(), 3);
    event.task.status = rust::String("cancelled");
    reader.receive(event);
    QCOMPARE(changes.size(), 4);
    QVERIFY(!reader.m_progressRefresh.isActive());
}
void BrowserRequestTests::inputPreparationYieldsAndCancels() {
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    BrowserController reader;
    const QStringList inputs{QStringLiteral(XDZIP_FIXTURES "/normal.zip")};
    reader.startCreation(inputs, dir.path(), "cancelled.zip", 8, 6);
    QVERIFY(reader.m_capturingInputs && reader.m_waiting && !reader.m_pending);
    reader.cancel();
    QVERIFY(!reader.busy() && !reader.m_waiting && !reader.m_capturingInputs);
    reader.startCreation(inputs, dir.path(), "next.zip", 8, 6);
    QTRY_VERIFY_WITH_TIMEOUT(QFileInfo::exists(dir.filePath("next.zip")), 10000);
    QTRY_VERIFY(!reader.busy() && !reader.activeTaskCount());
    QVERIFY(!QFileInfo::exists(dir.filePath("cancelled.zip")));
}
void BrowserRequestTests::externalEditsRequireConfirmation() {
    QTemporaryDir dir;
    const auto path = dir.filePath("edit.zip");
    QVERIFY(dir.isValid() && QFile::copy(QStringLiteral(XDZIP_FIXTURES "/visual-main.zip"), path));
    BrowserController reader;
    reader.m_temporaryCacheOverride = dir.filePath("cache");
    QString temp;
    reader.m_fileOpener = [&](const QUrl &url) {
        temp = url.toLocalFile();
        return true;
    };
    auto bytes = [&]() {
        QFile f(path);
        return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray{};
    };
    const auto original = bytes();
    reader.openPath(path);
    QTRY_VERIFY(reader.ready() && !reader.busy());
    const auto name = QStringLiteral("旅行清单.txt");
    auto fileRow = [&]() {
        for (int i : reader.m_model.cachedRows())
            if (reader.m_model.rowAt(i)->cells.first() == name)
                return i;
        return -1;
    };
    QVERIFY(fileRow() >= 0);
    reader.openContextEntry(reader.sessionId(), reader.m_model.rowAt(fileRow())->id,
                            BrowserController::UseAssociation);
    QTRY_VERIFY(!temp.isEmpty() && !reader.busy());
    QVERIFY(reader.externalChange().isEmpty());
    QFile copy(temp);
    QVERIFY(copy.open(QIODevice::WriteOnly | QIODevice::Truncate));
    copy.write("first");
    copy.close();
    QTRY_VERIFY(!reader.externalChange().isEmpty());
    auto token = [&]() { return reader.externalChange().value("token").toString(); };
    const auto ignored = token();
    QVERIFY(reader.resolveExternal(ignored, 0, nullptr));
    QCOMPARE(bytes(), original);
    for (const auto &text : {QByteArray("edited"), QByteArray("saved again")}) {
        QSaveFile changed(temp);
        QVERIFY(changed.open(QIODevice::WriteOnly));
        changed.write(text);
        QVERIFY(changed.commit());
        QTRY_VERIFY(!token().isEmpty());
        QVERIFY(!reader.resolveExternal(ignored, 1, nullptr));
        const auto session = reader.sessionId();
        QVERIFY(reader.resolveExternal(token(), 1, nullptr));
        QTRY_VERIFY_WITH_TIMEOUT(
            reader.ready() && !reader.browsingBusy() && reader.sessionId() != session, 10000);
        QVERIFY(fileRow() >= 0);
        reader.selectOnlyRow(fileRow());
        reader.requestPreview(reader.m_model.rowAt(fileRow())->id);
        QTRY_COMPARE(reader.contentPreview().value("text").toString(), QString::fromUtf8(text));
    }
}
void BrowserRequestTests::searchEditsAndNewEntries() {
    QTemporaryDir dir;
    const auto path = dir.filePath("edit.zip");
    QVERIFY(dir.isValid() && QFile::copy(QStringLiteral(XDZIP_FIXTURES "/visual-main.zip"), path));
    BrowserController reader;
    reader.m_temporaryCacheOverride = dir.filePath("cache");
    reader.openPath(path);
    QTRY_VERIFY(reader.ready() && !reader.busy());
    for (const auto &name : {QString("test-folder"), QString("exampleA.txt"),
                             QString("exampleB.txt"), QString("hiddenA.txt")}) {
        const auto old = reader.sessionId();
        auto edit = reader.prepareNewEntry(!name.endsWith(".txt"));
        QVERIFY(reader.startEntryEdit(edit.value("token").toString(), name));
        QTRY_VERIFY_WITH_TIMEOUT(
            reader.ready() && !reader.browsingBusy() && old != reader.sessionId(), 10000);
    }
    QSignalSpy plans(&reader, &BrowserController::maintenanceLoaded);
    auto history = [&](int action) {
        const auto old = reader.sessionId();
        plans.clear();
        QVERIFY(reader.requestMaintenance(0, {}, {}, {}));
        QTRY_COMPARE(plans.size(), 1);
        const auto report = plans.at(0).at(1).toMap();
        QVERIFY(report.value("current").toBool());
        QVERIFY(report.value("size").toLongLong() > 0);
        QVERIFY(reader.requestMaintenance(action, {}, report.value("proof").toString(), {}));
        QTRY_VERIFY_WITH_TIMEOUT(reader.ready() && !reader.busy() && old != reader.sessionId(),
                                 10000);
        QVERIFY(!reader.m_tasks.isEmpty());
        QCOMPARE(reader.m_tasks.last().value("maintenance").toInt(), action);
    };
    const auto countBefore = reader.total();
    history(1);
    QCOMPARE(reader.total(), countBefore - 1);
    history(2);
    QCOMPARE(reader.total(), countBefore);
    reader.search("example");
    QTRY_VERIFY(!reader.busy() && reader.total() == 2);
    plans.clear();
    QVERIFY(reader.requestMaintenance(7, "*B.txt", {}, {}));
    QTRY_COMPARE(plans.size(), 1);
    QCOMPARE(reader.selectedCount(), 1);
    const auto selected = reader.m_model.selectedIds();
    reader.sortByColumn(0);
    QTRY_VERIFY(!reader.busy());
    QCOMPARE(reader.m_model.selectedIds(), selected);
    reader.invertSelection();
    QCOMPARE(reader.selectedCount(), 1);
    QVERIFY(reader.m_model.selectedIds() != selected);
    reader.search("");
    QTRY_VERIFY(!reader.busy() && reader.total() == countBefore);
    reader.search("example");
    QTRY_VERIFY(!reader.busy() && reader.total() == 2);
    QCOMPARE(reader.selectedCount(), 1);
    QVERIFY(reader.m_model.selectedIds() != selected);
    reader.selectAll(true);
    auto prepare = [&](bool rename) {
        return reader.prepareEntryEdit(0, reader.sessionId(), reader.m_model.rowAt(0)->id, rename)
            .value("token")
            .toString();
    };
    auto token =
        reader.prepareEntryEdit(-1, reader.sessionId(), {}, true).value("token").toString();
    QVERIFY(!token.isEmpty());
    const auto numbered = reader.previewNames(token, 3, "记录-", {});
    QVERIFY(numbered.value("valid").toBool());
    const auto rowsByNumber = numbered.value("rows").toList();
    QCOMPARE(rowsByNumber.size(), 2);
    for (int i = 0; i < 2; ++i) {
        const auto row = rowsByNumber.at(i).toMap();
        QCOMPARE(row.value("before").toString(), reader.m_model.rowAt(i)->path);
        QCOMPARE(row.value("after").toString(), QStringLiteral("记录-00%1.txt").arg(i + 1));
    }
    for (int mode : {4, 5}) {
        const auto converted = reader.previewNames(token, mode, {}, {});
        QVERIFY(converted.value("valid").toBool());
        const auto rows = converted.value("rows").toList();
        QCOMPARE(rows.size(), 2);
        for (const auto &value : rows) {
            const auto row = value.toMap();
            const auto stem = row.value("before").toString().chopped(4);
            QCOMPARE(row.value("after").toString(),
                     (mode == 4 ? stem.toLower() : stem.toUpper()) + ".txt");
        }
    }
    const auto hidden = reader.previewNames(token, 0, "example", "hidden");
    QCOMPARE(hidden.value("error").toString(), qtTrId("entry.edit.nameExists"));
    QVERIFY(!hidden.value("valid").toBool());
    QVERIFY(!reader.startEntryEdit(token, {}));
    QVERIFY(!reader.previewNames(token, 1, "[AB]", "").value("valid").toBool());
    QVERIFY(reader.previewNames(token, 1, "[AB]", "X\\0").contains("rows"));
    QVERIFY(reader.previewNames(token, 2, "example-", "").value("valid").toBool());
    const auto old = reader.sessionId();
    QVERIFY(reader.startEntryEdit(token, {}));
    QTRY_VERIFY_WITH_TIMEOUT(reader.ready() && !reader.browsingBusy() &&
                                 reader.sessionId() != old && reader.total() == 2,
                             10000);
    QVERIFY(reader.searchActive());
    QVERIFY(reader.m_model.rowAt(0)->path.startsWith("example-"));
    reader.selectOnlyRow(0);
    const auto selection = reader.conversionSource(false);
    QCOMPARE(selection.value("count").toInt(), 1);
    QCOMPARE(selection.value("selectors").toStringList(), reader.m_model.selectedIds());
    QVERIFY(!selection.value("all").toBool());
    QVERIFY(reader.startEntryEdit(prepare(false), {}));
    QTRY_VERIFY_WITH_TIMEOUT(reader.ready() && !reader.browsingBusy() && reader.total() == 1,
                             10000);
    QVERIFY(reader.searchActive());
    reader.search({});
    QTRY_VERIFY(!reader.busy() && !reader.searchActive());
    const auto rows = reader.m_model.cachedRows();
    const auto folder = std::find_if(rows.cbegin(), rows.cend(), [&](int index) {
        return reader.m_model.rowAt(index)->cells.first() == "test-folder";
    });
    QVERIFY(folder != rows.cend());
    reader.enterDirectory(*folder);
    QTRY_VERIFY(!reader.busy() && reader.total() == 0);
    const auto cancelled = reader.prepareNewEntry(false).value("token").toString();
    QVERIFY(!cancelled.isEmpty());
    reader.discardEntryEdit(cancelled);
    QVERIFY(!reader.startEntryEdit(cancelled, "cancelled.txt"));
    QCOMPARE(reader.total(), 0);
    const auto draft = reader.prepareNewEntry(false).value("token").toString();
    QVERIFY(!reader.startEntryEdit(draft, "../escape.txt"));
    QVERIFY(reader.startEntryEdit(draft, "blank.txt"));
    QTRY_VERIFY_WITH_TIMEOUT(reader.ready() && !reader.browsingBusy() && reader.total() == 1,
                             10000);
    QCOMPARE(reader.m_model.rowAt(0)->path, QString("test-folder/blank.txt"));
    QSignalSpy ready(&reader, &BrowserController::entryViewReady);
    reader.openContextEntry(reader.sessionId(), reader.m_model.rowAt(0)->id,
                            BrowserController::UseBuiltIn);
    QTRY_COMPARE(ready.size(), 1);
    auto *doc = reader.entryDocuments().constFirst();
    QVERIFY(doc->writable() && doc->text().isEmpty());
    doc->setDirty(true);
    QVERIFY(doc->canSave());
}
