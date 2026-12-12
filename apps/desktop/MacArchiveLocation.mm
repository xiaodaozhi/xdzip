#include "MacArchiveLocation.h"
#import <AppKit/AppKit.h>
#include <QFileInfo>
#include <QString>

bool revealArchiveInFinder(const QString &path, const QString &directory) {
    return [NSWorkspace.sharedWorkspace selectFile:path.toNSString()
                          inFileViewerRootedAtPath:directory.toNSString()];
}

bool showDirectoryInFinder(const QString &directory) {
    if (directory.isEmpty() || !QFileInfo(directory).isDir())
        return false;
    // Ask Finder to browse the path, including package directories. Sending it
    // to the general URL opener may dispatch an application bundle for launch.
    return [NSWorkspace.sharedWorkspace selectFile:nil
                          inFileViewerRootedAtPath:directory.toNSString()];
}
