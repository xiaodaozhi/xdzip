#include "../WindowsFrame.h"
#include <QCursor>
#include <QGuiApplication>
#include <QScopeGuard>
#include <QWindow>
#include <cstdio>
#include <qt_windows.h>

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    // A private hidden window lets us inspect native messages without desktop input.
    QWindow window;
    window.resize(500, 300);
    WindowsFrame frame;
    frame.setWindow(&window);
    window.create();
    const auto diagnostic = frame.diagnostics();
    if (!diagnostic.value(QStringLiteral("attached")).toBool()) {
        std::fprintf(stderr, "Native frame was not attached\n");
        return 1;
    }
    if (!diagnostic.value(QStringLiteral("resizeStyle")).toBool() ||
        diagnostic.value(QStringLiteral("captionStyle")).toBool() !=
            diagnostic.value(QStringLiteral("expectedCaptionStyle")).toBool() ||
        (diagnostic.value(QStringLiteral("composition")).toBool() &&
         !diagnostic.value(QStringLiteral("nonClientRendering")).toBool())) {
        std::fprintf(stderr, "Unexpected native caption, resize, or DWM rendering policy\n");
        return 8;
    }
    const int topInset = diagnostic.value(QStringLiteral("topInsetPixels")).toInt();
    if (topInset != 1) {
        std::fprintf(stderr, "Unexpected native client top inset: %d\n", topInset);
        return 7;
    }
    const auto hwnd = reinterpret_cast<HWND>(window.winId());
    RECT outer{};
    if (!GetWindowRect(hwnd, &outer))
        return 2;
    for (const WPARAM validRects : {WPARAM(0), WPARAM(1)}) {
        WINDOWPOS pos{};
        NCCALCSIZE_PARAMS params{};
        params.rgrc[0] = outer;
        params.lppos = &pos;
        RECT simple = outer;
        NCCALCSIZE_PARAMS nativeParams = params;
        RECT nativeRect = outer;
        const auto nativePayload = validRects ? reinterpret_cast<LPARAM>(&nativeParams)
                                              : reinterpret_cast<LPARAM>(&nativeRect);
        DefWindowProcW(hwnd, WM_NCCALCSIZE, validRects, nativePayload);
        const RECT expected = validRects ? nativeParams.rgrc[0] : nativeRect;
        MSG message{};
        message.hwnd = hwnd;
        message.message = WM_NCCALCSIZE;
        message.wParam = validRects;
        message.lParam =
            validRects ? reinterpret_cast<LPARAM>(&params) : reinterpret_cast<LPARAM>(&simple);
        qintptr result = -1;
        if (!frame.nativeEventFilter(QByteArrayLiteral("windows_generic_MSG"), &message, &result)) {
            std::fprintf(stderr, "WM_NCCALCSIZE form %llu was not handled\n",
                         static_cast<unsigned long long>(validRects));
            return 3;
        }
        const RECT actual = validRects ? params.rgrc[0] : simple;
        if (result != 0 || actual.top != outer.top + 1 || actual.left != expected.left ||
            actual.right != expected.right || actual.bottom != expected.bottom) {
            std::fprintf(stderr, "WM_NCCALCSIZE form %llu returned unexpected bounds\n",
                         static_cast<unsigned long long>(validRects));
            return 4;
        }
    }
    MSG invalid{};
    invalid.hwnd = hwnd;
    invalid.message = WM_NCCALCSIZE;
    invalid.wParam = 1;
    qintptr invalidResult = -1;
    if (frame.nativeEventFilter(QByteArrayLiteral("windows_generic_MSG"), &invalid,
                                &invalidResult)) {
        std::fprintf(stderr, "Invalid payload was handled\n");
        return 5;
    }
    struct HitCase {
        int x;
        int y;
        int expected;
    };
    const int midX = outer.left + (outer.right - outer.left) / 2;
    const int midY = outer.top + (outer.bottom - outer.top) / 2;
    const HitCase cases[] = {
        {outer.left, outer.top, HTTOPLEFT},
        {midX, outer.top, HTTOP},
        {outer.right - 1, outer.top, HTTOPRIGHT},
        {outer.left, midY, HTLEFT},
        {outer.right - 1, midY, HTRIGHT},
        {outer.left, outer.bottom - 1, HTBOTTOMLEFT},
        {midX, outer.bottom - 1, HTBOTTOM},
        {outer.right - 1, outer.bottom - 1, HTBOTTOMRIGHT},
    };
    for (const auto &sample : cases) {
        MSG hit{};
        hit.hwnd = hwnd;
        hit.message = WM_NCHITTEST;
        hit.lParam = MAKELPARAM(sample.x, sample.y);
        qintptr hitResult = 0;
        if (!frame.nativeEventFilter(QByteArrayLiteral("windows_generic_MSG"), &hit, &hitResult) ||
            hitResult != sample.expected) {
            std::fprintf(stderr, "Resize hit test failed: expected %d, got %lld\n", sample.expected,
                         static_cast<long long>(hitResult));
            return 6;
        }
    }
    const auto originalCursor = GetCursor();
    const auto restoreCursor = qScopeGuard([&] { SetCursor(originalCursor); });
    const auto arrow = LoadCursorW(nullptr, IDC_ARROW);
    const auto text = LoadCursorW(nullptr, IDC_IBEAM);
    const auto hand = LoadCursorW(nullptr, IDC_HAND);
    const auto setClientCursor = [&](UINT trigger = WM_MOUSEMOVE) {
        SendMessageW(hwnd, WM_SETCURSOR, reinterpret_cast<WPARAM>(hwnd),
                     MAKELPARAM(HTCLIENT, trigger));
    };
    struct CursorCase {
        Qt::CursorShape shape;
        HCURSOR handle;
    };
    for (const CursorCase client :
         {CursorCase{Qt::ArrowCursor, arrow}, CursorCase{Qt::IBeamCursor, text},
          CursorCase{Qt::PointingHandCursor, hand}}) {
        window.setCursor(QCursor(client.shape));
        for (const auto resource : {IDC_SIZEWE, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZENESW}) {
            SetCursor(LoadCursorW(nullptr, resource));
            setClientCursor();
            if (GetCursor() != client.handle) {
                std::fprintf(stderr,
                             "Client retained the wrong cursor after resizing, Qt shape %d\n",
                             int(client.shape));
                return 9;
            }
        }
    }
    window.setCursor(QCursor(Qt::ArrowCursor));
    const auto size = LoadCursorW(nullptr, IDC_SIZENS);
    SendMessageW(hwnd, WM_SETCURSOR, reinterpret_cast<WPARAM>(hwnd),
                 MAKELPARAM(HTBOTTOM, WM_MOUSEMOVE));
    if (GetCursor() != size) {
        std::fprintf(stderr, "System cursor for the resize edge did not take effect\n");
        return 10;
    }
    setClientCursor();
    if (GetCursor() != arrow) {
        std::fprintf(stderr, "Cursor did not return to the client arrow\n");
        return 11;
    }
    QGuiApplication::setOverrideCursor(QCursor(Qt::WaitCursor));
    SetCursor(size);
    setClientCursor();
    const bool preservedOverride = GetCursor() == LoadCursorW(nullptr, IDC_WAIT);
    QGuiApplication::restoreOverrideCursor();
    if (!preservedOverride) {
        std::fprintf(stderr, "Application override cursor was replaced\n");
        return 12;
    }
    window.setCursor(QCursor(Qt::SplitHCursor));
    MSG clientCursor{hwnd, WM_SETCURSOR, reinterpret_cast<WPARAM>(hwnd),
                     MAKELPARAM(HTCLIENT, WM_MOUSEMOVE)};
    qintptr clientResult = 0;
    SetCursor(size);
    if (frame.nativeEventFilter(QByteArrayLiteral("windows_generic_MSG"), &clientCursor,
                                &clientResult)) {
        std::fprintf(stderr, "Qt's splitter cursor was intercepted\n");
        return 13;
    }
    window.setCursor(QCursor(Qt::ArrowCursor));
    clientCursor.lParam = MAKELPARAM(HTCLIENT, 0);
    if (frame.nativeEventFilter(QByteArrayLiteral("windows_generic_MSG"), &clientCursor,
                                &clientResult)) {
        std::fprintf(stderr, "The native menu cursor was intercepted\n");
        return 14;
    }
    std::puts("Native policy, resize hit tests, and client cursor transitions passed");
    return 0;
}
