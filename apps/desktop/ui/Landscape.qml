pragma ComponentBehavior: Bound
import QtQuick
import "Landscapes.js" as Landscapes

Canvas {
    required property string landscape
    antialiasing: true
    renderStrategy: Canvas.Threaded
    Accessible.ignored: true
    onCanvasSizeChanged: requestPaint()
    onPaint: Landscapes.draw(getContext("2d"), landscape, width, height)
}
