.pragma library

function toNativeSeparators(path) {
    return Qt.platform.os === "windows" ? path.replace(/\//g, "\\") : path;
}
