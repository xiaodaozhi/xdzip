#!/usr/bin/env python3
"""Summarize opt-in Qt geometry captures; failed visual checks remain explicit findings.

This checks shared component behavior. The independent main-window acceptance gate is
check-qt-fidelity.py, which uses frozen HTML/source measurements rather than Qt tokens.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess


ROOT = Path(__file__).resolve().parents[1]


def luminance(color):
    values = [int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    values = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in values]
    return sum(v * w for v, w in zip(values, [.2126, .7152, .0722]))


def audit_list_rows(nodes, layout):
    rows = [n for n in nodes if n['visible'] and re.fullmatch(r'entry-\d+-0', n['name'])]
    names = [row['name'] for row in rows]
    if not {'entry-0-0', 'entry-1-0'}.issubset(names) or len(set(names)) != len(names):
        raise ValueError('Expected unique directory and file list rows')
    expected = layout['main']['interaction']['fileRowHeight']
    return [dict(title=f"列表行高 {row['name']}", actual=row['height'], expected=expected,
                 passed=abs(row['height'] - expected) <= .01,
                 source='layout-scale.main.interaction.fileRowHeight', tolerance=.01)
            for row in rows]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, default=ROOT / '.cache/visual-audit')
    parser.add_argument('--output', type=Path, default=ROOT / 'build/review/visual-audit')
    parser.add_argument('--fail-on-differences', action='store_true', help='Fail on measured regressions; unresolved fonts remain explicitly unverified')
    parser.add_argument('--require-navigation', action='store_true', help='Require the real tree interaction capture')
    parser.add_argument('--product-commit', help='Revision that produced the captures')
    parser.add_argument('--print-checks', action='store_true', help='Emit ASCII JSON for native CI log review')
    args = parser.parse_args()
    captures = {p.stem: json.loads(p.read_text(encoding='utf-8')) for p in sorted(args.input.glob('*.json'))}
    tokens = json.loads((ROOT / 'specs/visual/tokens.json').read_text(encoding='utf-8'))
    layout = json.loads((ROOT / 'specs/visual/layout-scale.json').read_text(encoding='utf-8'))
    reference = json.loads((ROOT / 'specs/visual/qt-main-reference.json').read_text(encoding='utf-8'))
    scale = reference['logical_width'] / reference['source_window'][2]
    pane_size = round(reference['source_type']['paneTitle'] * scale)
    checks = []

    def one(scene, predicate):
        nodes = [n for n in captures[scene]['nodes'] if n['visible'] and predicate(n)]
        if len(nodes) != 1:
            raise ValueError(f'{scene}: expected one node, found {len(nodes)}')
        return nodes[0]

    def label(scene, text):
        return one(scene, lambda n: n['class'].startswith('QQuickText') and n.get('text') == text)

    def check(title, actual, expected, source, tolerance=.01):
        if '字号' in title and (actual <= 0 or expected <= 0):
            # QFontInfo may not resolve a font in a platform's offscreen backend. A -1
            # sentinel is missing evidence, not a negative font size or a visual failure.
            checks.append(dict(title=title, actual=None, expected=expected if expected > 0 else None,
                               raw_actual=actual, raw_expected=expected, passed=None, source=source,
                               note='QFontInfo 未解析；需要原生字体后端复核'))
            return
        passed = abs(actual - expected) <= tolerance if isinstance(actual, (float, int)) else actual == expected
        checks.append(dict(title=title, actual=actual, expected=expected, passed=passed,
                           source=source, tolerance=tolerance))

    light = captures['browser-light']
    for field, expected in zip(['width', 'height', 'minimumWidth', 'minimumHeight'],
                               tokens['size']['initialWindow'] + tokens['size']['minimumWindow']):
        check('主窗口 ' + field, light[field], expected, 'tokens.size')
    sidebar = one('browser-light', lambda n: n['name'] == 'archiveSidebar' or (n.get('color') == tokens['light']['sidebar'].lower() and n['height'] > 500))
    inspector = one('browser-light', lambda n: n['name'] == 'archiveInspector' or (n['class'] == 'QQuickRectangle' and n['x'] > 1000 and n['height'] > 500 and n['width'] > 200))
    check('侧栏宽度', sidebar['width'], round(tokens['size']['sidebar']), 'logical pixel rounding')
    check('详情栏宽度', inspector['width'], round(tokens['size']['inspector']), 'logical pixel rounding')
    row = one('browser-light', lambda n: n['name'] == 'entry-0-0')
    checks.extend(audit_list_rows(light['nodes'], layout))
    button = one('browser-light', lambda n: n['name'] == 'archiveOpen' or (n['class'].startswith('AppButton') and n.get('text') == '打开归档'))
    check('工具栏按钮高度', button['height'], tokens['size']['toolbarButton'], 'tokens.size.toolbarButton')
    search = one('browser-light', lambda n: n['name'] == 'archiveSearch')
    check('搜索框高度', search['height'], tokens['size']['toolbarButton'], 'tokens.size.toolbarButton')
    check('详情面板标题字号', label('browser-light', '文件预览')['resolvedPixelSize'], pane_size, 'qt-main-reference.source_type.paneTitle')
    for scene, scale in [('browser-light', 1), ('browser-dark', 1), ('browser-large-type', 2)]:
        left = one(scene, lambda n: n['name'] == 'filePaneHeader')
        right = one(scene, lambda n: n['name'] == 'inspectorPaneHeader')
        left_title = one(scene, lambda n: n['name'] == 'filePaneTitle')
        right_title = one(scene, lambda n: n['name'] == 'inspectorPaneTitle')
        check(scene + ' 分栏标题顶边差', left['y'] - right['y'], 0, 'shared PaneHeader', .5)
        check(scene + ' 分栏标题栏高差', left['height'] - right['height'], 0, 'shared PaneHeader', .5)
        check(scene + ' 标题文字中心 Y 差', left_title['y'] + left_title['height'] / 2 - right_title['y'] - right_title['height'] / 2, 0, 'Text.AlignVCenter', .5)
        check(scene + ' 标题文字基线差', left_title['y'] + left_title['baselineOffset'] - right_title['y'] - right_title['baselineOffset'], 0, 'same pane title baseline', .5)
        caption = one(scene, lambda n: n['name'] == 'archiveCaption')
        check(scene + ' 档案标题中心 Y 差', caption['y'] + caption['height'] / 2 - left_title['y'] - left_title['height'] / 2, 0, '档案标题与面包屑共享垂直中心', .5)
        for title, node in [('面包屑', left_title), ('详情标题', right_title)]:
            check(scene + ' ' + title + '声明字号', node['fontPixelSize'], pane_size * scale, '同一分栏标题字号')
    name = one('browser-light', lambda n: n['path'].startswith(row['path'] + '/') and n.get('text') == '旅行')
    check('列表正文字号', name['resolvedPixelSize'], round(reference['source_type']['table'] * reference['logical_width'] / reference['source_window'][2]), 'tokens.type.table')
    check('按钮正文字号', label('browser-light', button['text'])['resolvedPixelSize'], round(reference['source_type']['toolbar'] * reference['logical_width'] / reference['source_window'][2]), 'tokens.type.toolbar')
    header = label('browser-light', '名称')
    check('名称表头与文件名起点差', name['x'] - header['x'] - header['leftPadding'], 60 * reference['logical_width'] / 1548, '冻结 HTML：名称表头位于图标区', 1)
    icon = one('browser-light', lambda n: n['path'].startswith(row['path'] + '/') and n['class'] == 'QQuickImage' and n['width'] > 30)
    check('列表图标容器网格', icon['width'], 48 * reference['logical_width'] / 1548, 'qt-main-reference.source_geometry.fileIconSize', .5)
    dark_inspector = one('browser-dark', lambda n: n['path'] == inspector['path'])
    check('深色详情栏背景', dark_inspector['color'], tokens['dark']['inspector'].lower(), 'tokens.dark.inspector')
    for scene in ['task-light', 'task-dark', 'task-large-type']:
        hints = [one(scene, lambda n, text=text: n['class'].startswith('InfoRow') and n.get('text') == text)
                 for text in ['实际耗时取决于文件与磁盘状态。', '关闭此窗口后，任务仍会继续。']]
        images = [one(scene, lambda n, h=h: n['path'].startswith(h['path'] + '/') and n['class'] == 'QQuickImage') for h in hints]
        labels = [label(scene, h['text']) for h in hints]
        check(scene + ' 提示图标中心 X 差', (images[0]['x'] + images[0]['width'] / 2) - (images[1]['x'] + images[1]['width'] / 2), 0, '两行提示对齐约束', .5)
        check(scene + ' 提示文字起点 X 差', labels[0]['x'] - labels[1]['x'], 0, '两行提示对齐约束', .5)
    headings = [label('task-light', t) for t in ['平均写入', '预计剩余', '当前阶段']]
    check('任务三列标题 Y 极差', max(n['y'] for n in headings) - min(n['y'] for n in headings), 0, '同排标题顶边对齐', .5)
    values = [label('task-light', t) for t in ['6.2 MB/s', '约 5 秒', '写入文件']]
    baselines = [n['y'] + n['baselineOffset'] for n in values]
    check('任务三列数值基线极差', max(baselines) - min(baselines), 0, '同排数字基线对齐', .5)
    for text in [button['text'], '文件预览']:
        check('200% 字号：' + text, label('browser-large-type', text)['resolvedPixelSize'], label('browser-light', text)['resolvedPixelSize'] * 2, 'Theme.fontScale 传播')
    # Archive names also appear in tabs; select the sidebar by its horizontal region.
    archive_name = lambda scene: one(scene, lambda n: n['class'].startswith('QQuickText') and n.get('text') == 'normal.zip' and n['x'] < 100)
    check('200% 字号：侧栏归档名', archive_name('browser-large-type')['resolvedPixelSize'], archive_name('browser-light')['resolvedPixelSize'] * 2, 'Theme.fontScale 传播')
    search_large = one('browser-large-type', lambda n: n['name'] == 'archiveSearch')
    check('200% 字号：搜索输入', search_large['resolvedPixelSize'], search['resolvedPixelSize'] * 2, 'Theme.fontScale 传播')
    large_header = one('browser-large-type', lambda n: n['name'] == 'sort-column-1')
    check('200% 表头文字可容纳', large_header['contentWidth'] <= large_header['width'] - large_header['leftPadding'], True, 'contentWidth <= width - leftPadding')
    if any(n['name'] == 'archiveInspector' for n in captures['browser-light']['nodes']):
        for scene in ['browser-light', 'browser-large-type']:
            for column in [1, 2]:
                cell = one(scene, lambda n: n['name'] == f'entry-1-{column}')
                number = one(scene, lambda n: n['path'].startswith(cell['path'] + '/') and n['class'].startswith('QQuickText') and n.get('text') == '5 B')
                check(f'{scene} 数字列 {column} 右对齐', number['horizontalAlignment'], 'AlignRight', 'Text.AlignRight')
                check(f'{scene} 数字列 {column} 文字可容纳', number['contentWidth'] <= number['width'], True, 'not elided')
        narrow = captures['browser-request-minimum']
        narrow_inspector = next(n for n in narrow['nodes'] if n['name'] == 'archiveInspector')
        check('832 窄窗口详情栏收起', narrow_inspector['visible'], False, 'inspectorCollapseWidth')
        check('最小窗口宽度可达', narrow['width'], 832, 'minimumWindow')
        for scene in ['browser-light', 'browser-large-type']:
            opened = one(scene, lambda n: n['name'] == 'archiveOpen')
            searched = one(scene, lambda n: n['name'] == 'archiveSearch')
            check(scene + ' 工具栏控件中心 Y 差', opened['y'] + opened['height'] / 2 - searched['y'] - searched['height'] / 2, 0, 'shared controlHeight', .5)
    if args.require_navigation and 'navigation-tree' not in captures:
        raise ValueError('Missing required navigation-tree capture')
    if 'navigation-tree' in captures:
        scene = 'navigation-tree'
        def directory_label(name, text):
            node = one(scene, lambda n: n['name'] == name)
            return one(scene, lambda n: n['path'].startswith(node['path'] + '/')
                       and n['class'].startswith('QQuickText') and n.get('text') == text)
        parent = directory_label('directory-d1', 'photos')
        child = directory_label('directory-d2', '2026')
        sibling = directory_label('directory-d3', 'documents')
        check('目录树父子缩进', child['x'] - parent['x'], 12.8, 'tree indentation', .5)
        check('目录树同层文字起点差', sibling['x'] - parent['x'], 0, 'same-depth alignment', .5)
        node = one(scene, lambda n: n['name'] == 'directory-d2')
        check('目录树行高', node['height'], 32, 'directory-tree.json: normal row')
        icon = one(scene, lambda n: n['name'] == 'directoryFolder-d2')
        check('目录树图标网格', icon['width'], 16, 'directory-tree.json: 16 px folder container')
        check('目录树图文间距', child['x'] - icon['x'] - icon['width'], 6.4, 'tree spacing', .5)
        check('目录树文字与行中心 Y 差', child['y'] + child['height'] / 2 - node['y'] - node['height'] / 2, 0, 'row content centered', .5)
        check('目录树图标与行中心 Y 差', icon['y'] + icon['height'] / 2 - node['y'] - node['height'] / 2, 0, 'row content centered', .5)
        tree = one(scene, lambda n: n['name'] == 'directoryTree')
        counts = [n for n in captures[scene]['nodes'] if n['visible'] and n['path'].startswith(node['path'] + '/') and n.get('text') == '2']
        check('目录树不显示文件数', len(counts), 0, 'count-free tree selection revision')
    for theme in ['light', 'dark']:
        for foreground, background in [('text', 'surface'), ('textSecondary', 'surface'), ('accentText', 'accent')]:
            a, b = sorted([luminance(tokens[theme][foreground]), luminance(tokens[theme][background])])
            ratio = (b + .05) / (a + .05)
            checks.append(dict(title=f'{theme} {foreground}/{background} 对比度', actual=round(ratio, 2), expected='>= 4.5', passed=ratio >= 4.5, source='WCAG sRGB token 色；不代表所有实际状态组合'))

    output = args.output
    output.mkdir(parents=True, exist_ok=True)
    files = {}
    for name in captures:
        for suffix in ['.json', '.png']:
            source = args.input / (name + suffix)
            destination = output / source.name
            shutil.copyfile(source, destination)
            files[source.name] = hashlib.sha256(source.read_bytes()).hexdigest()
    inputs = ['apps/desktop/ui/' + p.name for p in (ROOT / 'apps/desktop/ui').glob('*.qml')]
    inputs += ['design/hifi/screens/main-light.png', 'design/hifi/screens/progress.png',
               'specs/visual/tokens.json', 'specs/visual/layout-scale.json']
    environment = {key: light[key] for key in ['os', 'architecture', 'qt', 'platform', 'requestedQuickBackend', 'dpr']}
    report = dict(status='differences_found' if any(c['passed'] is False for c in checks) else 'incomplete' if any(c['passed'] is None for c in checks) else 'measured_checks_pass', environment=environment,
                  product_commit=args.product_commit or subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True, encoding='utf-8').strip(), checks=checks,
                  failed=sum(c['passed'] is False for c in checks), passed=sum(c['passed'] is True for c in checks),
                  unverified=sum(c['passed'] is None for c in checks),
                  evidence_sha256=files, input_sha256={p: hashlib.sha256((ROOT / p).read_bytes()).hexdigest() for p in sorted(inputs)})
    # Manually identified raster boundaries, +/- 2 source pixels. Width-only normalization
    # preserves aspect ratio; it is not an instruction to stretch the art to fit the app.
    report['art_reference'] = {
        'source': 'design/hifi/screens/progress.png',
        'content_rect_xyxy': [85, 114, 1361, 1036],
        'boundary_uncertainty_source_px': 2,
        'scale_to_760_content_width': 760 / 1276,
        'target_card_xyxy': [123, 279, 1323, 429],
        'progress_card_xyxy': [123, 447, 1323, 712],
        'file_card_xyxy': [123, 730, 1323, 876],
        'footer_divider_y': 943,
        'note': '参考估计；不推导生成式图片的精确字号，也不作为规范 token'
    }
    (output / 'measurements.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    lines = ['| 检查项 | 期望 | 实测 | 结果 |', '| --- | --- | --- | --- |']
    lines += [f"| {c['title']} | {c['expected']} | {c['actual']} | {'待验证' if c['passed'] is None else '通过' if c['passed'] else '差异'} |" for c in checks]
    (output / 'measurements.md').write_text('# 自动采集检查表\n\n原始坐标与来源见 [measurements.json](measurements.json)。几何容差 0.5 逻辑像素；尺寸 token 按精确值比较。以下计数只描述本表，不是视觉还原率。\n\n' + '\n'.join(lines) + '\n', encoding='utf-8')
    print(json.dumps({k: report[k] for k in ['status', 'passed', 'failed', 'unverified']}, ensure_ascii=False))
    if args.print_checks:
        print('VISUAL_AUDIT_CHECKS=' + json.dumps(dict(environment=environment, checks=checks), ensure_ascii=True))

    if args.fail_on_differences and report['failed']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
