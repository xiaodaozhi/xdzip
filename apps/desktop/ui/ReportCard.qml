pragma ComponentBehavior: Bound
import QtQuick

// Keep lists on the reading surface. Summary and detail groups use the tinted surface.
Rectangle {
    property bool listSurface: false
    readonly property real inset: Theme.operationResultCardInset
    readonly property real gap: Theme.operationResultCardGap
    color: listSurface ? Theme.surface : Theme.operationCard
    border.color: Theme.operationCardBorder
    radius: Theme.operationResultCardRadius
}
