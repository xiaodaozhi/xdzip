#!/usr/bin/env python3
"""Compare real Qt captures against frozen HTML/art measurements, never Qt theme tokens.

The gate measures geometry, declared font metrics, alignment and asset provenance.
It does not turn different archive contents or OS rasterization into a likeness score.
"""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def audit(directory):
    reference = json.loads((ROOT / 'specs/visual/qt-main-reference.json').read_text(encoding='utf-8'))
    layout = json.loads((ROOT / 'specs/visual/layout-scale.json').read_text(encoding='utf-8'))
    welcome = json.loads((ROOT / 'specs/visual/welcome-reference.json').read_text(encoding='utf-8'))
    scale = reference['logical_width'] / reference['source_window'][2]
    geometry = {key: value * scale for key, value in reference['source_geometry'].items()}
    # Preserve the frozen artwork and apply its explicitly documented selection
    # spacing revision, just as the independent titlebar revision below.
    source_gap = geometry['nameIconInset'] - geometry['checkboxInset'] - geometry['checkboxSize']
    selection_translation = layout['main']['interaction']['fileSelectionGap'] - source_gap
    row_height = layout['main']['interaction']['fileRowHeight']
    for key in ('nameIconInset', 'nameTextInset'):
        geometry[key] += selection_translation
    title = layout['main']['titlebar']
    geometry.update(titleHeight=title['height'], tabHeight=title['tab_height'], tabTopInset=title['tab_vertical_inset'])
    title_delta = title['height'] - round(reference['source_geometry']['titleHeight'] * scale)
    status_height = layout['main']['interaction']['statusbarHeight']
    status_delta = status_height - reference['source_geometry']['statusHeight'] * scale
    sizes = {key: round(value * scale) for key, value in reference['source_type'].items()}
    checks = []

    def check(name, actual, expected, tolerance=1):
        numeric = isinstance(actual, (int, float)) and not isinstance(actual, bool)
        passed = abs(actual - expected) <= tolerance if numeric else actual == expected
        checks.append(dict(name=name, actual=actual, expected=expected,
                           tolerance=tolerance if numeric else None, passed=passed))

    for path_key, hash_key in [('source', 'source_sha256')]:
        digest = hashlib.sha256((ROOT / reference[path_key]).read_bytes()).hexdigest()
        check('frozen/' + path_key, digest, reference[hash_key])

    environments = {}
    for scene in ['main-light', 'main-dark', 'main-integrated-layout']:
        data = json.loads((directory / f'{scene}.json').read_text(encoding='utf-8'))
        environments[scene] = {key: data[key] for key in ['os', 'architecture', 'qt', 'platform', 'dpr']}
        nodes = [n for n in data['nodes'] if n['visible']]

        def record(name, actual, expected, tolerance=1):
            check(scene + '/' + name, actual, expected, tolerance)

        def one(predicate):
            matches = [n for n in nodes if predicate(n)]
            if len(matches) != 1:
                raise ValueError(f'{scene}: expected one node, found {len(matches)}')
            return matches[0]

        def named(name):
            return one(lambda n: n['name'] == name)

        def within(parent, predicate):
            return one(lambda n: n['path'].startswith(parent['path'] + '/') and predicate(n))

        def center(n):
            return n['y'] + n['height'] / 2

        record('userDataFontFamilyKnown', bool(data['userDataFontFamily']), True)
        record('window.width', data['width'], reference['logical_width'], 0)
        record('image.logicalWidth', data['imageWidth'] / data['dpr'], data['width'], 1 / data['dpr'])
        record('image.logicalHeight', data['imageHeight'] / data['dpr'], data['height'], 1 / data['dpr'])
        record('window.height', data['height'], reference['source_window'][3] * scale)
        task_background = within(named('browserTasks'), lambda n: n['name'] == 'actionBackground')
        task_radius = task_background['height'] * layout['main']['interaction']['taskButtonRadiusFactor']
        record('taskButton.radius', task_background['radius'], task_radius, 0)
        for name, rectangle in reference['anchors'].items():
            node = named(name)
            for field, expected in zip(['x', 'y', 'width', 'height'], rectangle):
                target = expected * scale
                if name == 'browserStatus':
                    if field == 'y':
                        target = data['height'] - status_height
                    elif field == 'height':
                        target = status_height
                else:
                    if field == 'y':
                        target += title_delta
                    elif field == 'height' and name in ['archiveSidebar', 'archiveInspector']:
                        target -= title_delta + status_delta
                record(f'{name}.{field}', node[field], target)

        left, right = named('filePaneHeader'), named('inspectorPaneHeader')
        for field in ['y', 'height']:
            record('paneHeaders.' + field, left[field], right[field], .01)
        left_title, right_title = named('filePaneTitle'), named('inspectorPaneTitle')
        for node in [left_title, right_title]:
            record(node['name'] + '.font', node['fontPixelSize'], sizes['paneTitle'], 0)
            record(node['name'] + '.family', node['fontFamily'], 'Xdzip Design Sans SC')
        record('paneTitles.centerY', center(left_title), center(right_title), .5)
        record('paneTitles.baseline', left_title['y'] + left_title['baselineOffset'],
               right_title['y'] + right_title['baselineOffset'], .5)
        breadcrumb = within(left, lambda n: n['class'].startswith('QQuickText') and n.get('text') == '北境旅行.zip')
        record('breadcrumb.archiveNameFamily', breadcrumb['fontRequestedFamily'], data['userDataFontFamily'])
        record('breadcrumb.archiveNameFits', breadcrumb['width'] + .01 >= breadcrumb['implicitWidth'], True)
        preview = named('previewContent')
        record('preview.top', preview['y'], named('fileTableHeader')['y'], .01)
        record('preview.height', preview['height'], geometry['previewHeight'])
        record('preview.left', preview['x'] - named('archiveInspector')['x'], geometry['inspectorLeftInset'])
        extract = named('inspectorExtract')
        scroll = named('inspectorScroll')
        inspector = named('archiveInspector')
        track = named('inspectorVerticalScrollBar')
        inspector_right = inspector['x'] + inspector['width']
        track_right = track['x'] + track['width']
        preview_right = preview['x'] + preview['width']
        modified = named('inspectorPropertyValue2')
        record('preview.rightInset', inspector_right - preview_right, geometry['inspectorRightInset'])
        record('preview.scrollTrackRightInset', inspector_right - track_right,
               layout['main']['interaction']['inspectorScrollbarRightInset'], .05)
        record('preview.scrollTrackClearsCard', track['x'] >= preview_right, True)
        record('preview.scrollTrackClearsModified', track['x'] >= modified['x'] + modified['width'], True)
        record('preview.actionInScrollContent', extract['path'].startswith(scroll['path'] + '/'), True)

        for row_index in range(9):
            row = named(f'entry-{row_index}-0')
            record(f'row{row_index}.height', row['height'], row_height, .05)
            glyph = within(row, lambda n: n['class'] == 'QQuickImage' and n['width'] > 30)
            label = within(row, lambda n: n['class'].startswith('QQuickText') and bool(n.get('text')))
            record(f'row{row_index}.iconWidth', glyph['width'], geometry['fileIconSize'], .05)
            record(f'row{row_index}.iconHeight', glyph['height'], geometry['fileIconSize'], .05)
            record(f'row{row_index}.iconInset', glyph['x'] - row['x'], geometry['nameIconInset'], .05)
            record(f'row{row_index}.nameInset', label['x'] - row['x'], geometry['nameTextInset'], .05)
            record(f'row{row_index}.iconCenterY', center(glyph), center(row), .5)
            record(f'row{row_index}.textCenterY', center(label), center(row), .5)
            record(f'row{row_index}.font', label['fontPixelSize'], sizes['table'], 0)
            record(f'row{row_index}.family', label['fontRequestedFamily'], data['userDataFontFamily'])
            record(f'row{row_index}.canonicalIcon', glyph['source'].startswith('qrc:/xdzip/assets/'), True)
            for column in [1, 2, 3, 4]:
                cell = named(f'entry-{row_index}-{column}')
                text = within(cell, lambda n: n['class'].startswith('QQuickText') and 'text' in n)
                header = named(f'sort-column-{column}')
                align_right = column in [1, 2]
                expected_align = 'AlignRight' if align_right else 'AlignLeft'
                if row_index < 3 and align_right:
                    record(f'row{row_index}.col{column}.folderSize', text['text'], '')
                record(f'row{row_index}.col{column}.alignment', text['horizontalAlignment'], expected_align)
                header_edge = header['x'] + header['width'] - header['rightPadding'] if align_right else header['x'] + header['leftPadding']
                text_edge = text['x'] + text['width'] if align_right else text['x']
                record(f'row{row_index}.col{column}.edge', text_edge, header_edge, .5)
        for column in range(5):
            header = named(f'sort-column-{column}')
            record(f'header{column}.font', header['fontPixelSize'], sizes['header'], 0)
            record(f'header{column}.alignment', header['horizontalAlignment'], 'AlignRight' if column in [1, 2] else 'AlignLeft')

        opened, search = named('archiveOpen'), named('archiveSearch')
        record('toolbar.controlHeight', opened['height'], geometry['toolbarControlHeight'], .05)
        record('toolbar.searchHeight', search['height'], geometry['toolbarControlHeight'], .05)
        record('toolbar.searchWidth', search['width'], geometry['searchWidth'])
        record('toolbar.searchX', search['x'], 886 * scale)
        record('toolbar.centerY', center(opened), center(search), .5)
        record('toolbar.font', search['fontPixelSize'], sizes['toolbar'], 0)
        icon = within(opened, lambda n: n['name'] == 'actionIcon')
        record('toolbar.iconSize', icon['width'], geometry['toolbarIconSize'], .05)
        disclosure_width = welcome['recent_disclosure_width'] * layout['main']['interaction']['toolbarRecentWidthFactor']
        split_width = max(geometry['toolbarActionWidth'], opened['implicitWidth'] + disclosure_width)
        record('toolbar.openSplitWidth', named('toolbarOpenSplit')['width'], split_width, .05)
        record('toolbar.disclosureWidth', named('toolbarRecentToggle')['width'], disclosure_width, .05)
        split_delta = split_width - geometry['toolbarActionWidth']
        selected_view = within(named('browserViewMenuButton'), lambda n: n['name'] == 'actionIcon')
        record('view.selectedAsset', selected_view['source'].split('/')[-1], 'view-list-selected.png')
        for name, source_x in reference['toolbar_icon_source_x'].items():
            action = named(name)
            glyph = within(action, lambda n: n['name'] == 'actionIcon')
            record(name + '.iconX', glyph['x'], source_x * scale + (split_delta if name != 'archiveOpen' else 0), 1)
        close, plus = named('archiveTabClose'), named('archiveNewTab')
        record('tab.closePlusCenterY', center(close), center(plus), .5)
        tab = named('activeArchiveTab')
        record('tab.width', tab['width'], geometry['tabWidth'], .05)
        record('tab.top', tab['y'], geometry['tabTopInset'], .05)
        record('tab.height', tab['height'], title['tab_height'], .05)
        record('tab.bottomInset', title['height'] - tab['y'] - tab['height'], title['tab_vertical_inset'], .05)
        record('tab.titleCenter', center(tab), title['height'] / 2, .05)
        record('tab.settingsCenter', center(named('archiveSettings')), center(tab), .5)
        tab_x = geometry['tabFirstMacX' if scene == 'main-integrated-layout' else 'tabFirstOtherX']
        record('tab.left', tab['x'], tab_x, .05)
        settings = named('archiveSettings')
        caption_width = 3 * layout['main']['interaction']['captionButtonWidth'] if data.get('windowsCaption') else 0
        record('settings.right', data['width'] - settings['x'] - settings['width'], geometry['settingsRightInset'] + caption_width, .05)
        if caption_width:
            for name in ['windowMinimize', 'windowMaximize', 'windowClose']:
                button = named(name)
                record(name + '.width', button['width'], layout['main']['interaction']['captionButtonWidth'], .05)
                record(name + '.center', center(button), center(tab), .5)
            record('caption.right', named('windowClose')['x'] + named('windowClose')['width'], data['width'], .05)

    bottom = json.loads((directory / 'main-inspector-bottom.json').read_text(encoding='utf-8'))
    bottom_nodes = {n['name']: n for n in bottom['nodes'] if n['visible'] and n['name'] in ('inspectorScroll', 'inspectorExtract')}
    scroll, extract = bottom_nodes['inspectorScroll'], bottom_nodes['inspectorExtract']
    check('main-inspector-bottom/actionInViewport',
          extract['y'] >= scroll['y'] - .5 and extract['y'] + extract['height'] <= scroll['y'] + scroll['height'] + .5, True)

    # Check the composed proportions, not just unrelated main/menu token values.
    for scene in ['main-dropdown', 'main-context']:
        data = json.loads((directory / f'{scene}.json').read_text(encoding='utf-8'))
        nodes = [n for n in data['nodes'] if n['visible']]
        popups = [n for n in nodes if n['class'] == 'QQuickPopupItem']
        if len(popups) != 1:
            raise ValueError(f'{scene}: expected one actual menu popup')
        popup = popups[0]
        check(scene + '/window.width', data['width'], 1024, 0)
        check(scene + '/menu.width', popup['width'], 240, .01)
        check(scene + '/menu.font', popup['fontPixelSize'], 13, 0)
        check(scene + '/menu.fitsX', popup['x'] >= 0 and popup['x'] + popup['width'] <= data['width'], True)
        check(scene + '/menu.fitsY', popup['y'] >= 0 and popup['y'] + popup['height'] <= data['height'], True)
        proportion = popup['fontPixelSize'] / sizes['table']
        low, high = layout['verification']['menu_to_table_font_ratio']
        check(scene + '/menu.tableFontRatio', low <= proportion <= high, True)
        content = next(n for n in nodes if n['name'] == 'xdzipCommandMenuContent')
        check(scene + '/menu.paddingLeft', content['x'] - popup['x'], 6, .01)
        check(scene + '/menu.paddingTop', content['y'] - popup['y'], 6, .01)
        items = [n for n in nodes if n['class'].startswith('CommandMenuItem') and n['height'] > 0]
        for index, item in enumerate(items):
            check(f'{scene}/item{index}.font', item['fontPixelSize'], 13, 0)
            check(f'{scene}/item{index}.minimumHeight', item['height'] >= 32, True)
        check(scene + '/menu.firstItemTop', min(n['y'] for n in items), content['y'], .01)

    return dict(reference=reference['source_commit'], scale=scale,
                method='Frozen source geometry normalized to 1024 logical pixels; explicit 48px floating titlebar revision; integer structural boundaries and QFont sizes.',
                environments=environments, checks=checks,
                passed=sum(c['passed'] for c in checks), failed=sum(not c['passed'] for c in checks),
                exceptions=reference['intentional_exceptions'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = audit(args.input)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    for failure in (c for c in result['checks'] if not c['passed']):
        print(json.dumps(failure, ensure_ascii=True))
    print(f"Independent Qt fidelity: {result['passed']} passed, {result['failed']} failed")
    if result['failed']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
