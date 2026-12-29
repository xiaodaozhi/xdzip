#!/usr/bin/env python3
"""Generate the shared QML palette from the authoritative visual tokens."""
import argparse
import json
import re
from pathlib import Path
from textwrap import wrap

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
tokens = json.loads((ROOT / 'specs/visual/tokens.json').read_text())
controls = json.loads((ROOT / 'specs/visual/controls.json').read_text())
tree = json.loads((ROOT / 'specs/visual/directory-tree.json').read_text())
main = json.loads((ROOT / 'specs/visual/qt-main-reference.json').read_text())
layout = json.loads((ROOT / 'specs/visual/layout-scale.json').read_text())
welcome = json.loads((ROOT / 'specs/visual/welcome-reference.json').read_text())
about = json.loads((ROOT / 'specs/visual/about-reference.json').read_text())
settings = json.loads((ROOT / 'specs/visual/settings-reference.json').read_text())
preflight = json.loads((ROOT / 'specs/visual/preflight-reference.json').read_text())
password = json.loads((ROOT / 'specs/visual/password-reference.json').read_text())
result = json.loads((ROOT / 'specs/visual/result-reference.json').read_text())
drag_preview = json.loads((ROOT / 'specs/visual/drag-preview.json').read_text())
main_scale = main['logical_width'] / main['source_window'][2]


def qt_color(value):
    """JSON uses CSS RGBA; QColor's eight-digit notation is ARGB."""
    return '#' + value[7:9] + value[1:7] if len(value) == 9 and value.startswith('#') else value


def channels(color):
    if not re.fullmatch(r'#[0-9A-Fa-f]{6}', color):
        raise ValueError(f'Expected an opaque sRGB color, got {color}')
    return tuple(int(color[i:i + 2], 16) for i in (1, 3, 5))


def mix(background, color, percent):
    return '#' + ''.join(f'{(a * (100 - percent) + b * percent + 50) // 100:02X}'
                         for a, b in zip(channels(background), channels(color)))


def contrast(first, second):
    def luminance(color):
        srgb = [value / 255 for value in channels(color)]
        linear = [value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4
                  for value in srgb]
        return sum(value * weight for value, weight in zip(linear, (0.2126, 0.7152, 0.0722)))

    low, high = sorted((luminance(first), luminance(second)))
    return (high + 0.05) / (low + 0.05)


def wallpaper_selection(mode, ink):
    theme = tokens[mode]
    wallpaper = welcome['wallpaper']
    index = int(mode == 'dark')
    fill = mix(theme['surface'], ink, wallpaper['archive_selection_accent_percent'][index])
    pairs = [(ink, 3), (theme['text'], 4.5), (wallpaper['glass_secondary_ink'][index], 4.5)]
    for foreground, minimum in pairs:
        if contrast(foreground, fill) < minimum:
            raise ValueError(f'{mode} wallpaper selection: {foreground} on {fill} is below {minimum}:1')
    return fill


def accent_palette(preset, mode):
    dark = mode == 'dark'
    defaults = tokens[mode]
    base = preset[mode]
    ink = preset['darkInk'] if dark else preset.get('lightInk', base)
    surface = defaults['surface']
    palette = {
        'accent': base,
        'accentText': preset.get('fillText', defaults['accentText']),
        'accentInk': ink,
        'accentHover': mix(base, '#FFFFFF', 6) if dark else mix(base, '#000000', 10),
        'accentPressed': mix(base, '#000000', 22),
        'progressStart': mix(base, '#FFFFFF', 5),
        'progressEnd': mix(base, '#000000', 14),
        'progressFillText': preset.get('fillText', defaults['progressFillText']),
        'selection': mix(surface, ink, 20 if dark else 12),
        'wallpaperArchiveSelection': wallpaper_selection(mode, ink),
        'controlHover': mix(surface, ink, 10 if dark else 8),
        'controlPressed': mix(surface, ink, 19 if dark else 15),
        'menuHover': mix(controls[mode]['menuSurface'], ink, 16 if dark else 10),
        'treeHover': mix(defaults['sidebar'], ink, 9 if dark else 8),
    }
    pairs = [(palette['accentText'], palette[role], 4.5) for role in
             ('accent', 'accentHover', 'accentPressed')]
    pairs.extend((palette['progressFillText'], palette[role], 4.5) for role in
                 ('progressStart', 'progressEnd'))
    pairs.extend((ink, background, 4.5) for background in
                 (surface, defaults['canvas'], defaults['sidebar'], palette['selection'],
                  controls[mode]['menuSurface'], palette['menuHover']))
    pairs.extend(((defaults['text'], palette['selection'], 4.5),
                  (defaults['progressText'], defaults['taskTrack'], 4.5),
                  (ink, palette['controlPressed'], 3)))
    for foreground, background, minimum in pairs:
        if contrast(foreground, background) < minimum:
            raise ValueError(f'{preset["id"]}/{mode}: {foreground} on {background} is below {minimum}:1')
    return palette


accent_ids = [preset['id'] for preset in tokens['accentPresets']]
if accent_ids[0] != 'blue' or len(set(accent_ids)) != len(accent_ids) or any(
        not re.fullmatch(r'[a-z][a-z0-9]*', name) for name in accent_ids):
    raise ValueError('Expected unique accent preset IDs starting with the default blue')
palettes = {preset['id']: {mode: accent_palette(preset, mode) for mode in ('light', 'dark')}
            for preset in tokens['accentPresets'][1:]}
accent_roles = set(next(iter(palettes.values()))['light'])


def color_binding(role, light, dark, override=None):
    legacy = f'dark ? "{qt_color(dark)}" : "{qt_color(light)}"'
    expression = legacy if override is None else f'activeAccent ? activeAccent.{override} : ({legacy})'
    return f'    readonly property color {role}: {expression}'


lines = ['// Generated by scripts/generate-qml-theme.py; edit tokens.json for palette changes.',
         'pragma Singleton', 'import QtQuick', 'import Xdzip.Settings 1.0', '', 'QtObject {',
         '    property bool dark: false', '    property real fontScale: 1.0',
         '    readonly property string userDataFontFamily: UiFonts.systemFamily',
         '    readonly property string uiFontFamily: UiFonts.uiFamily']
lines.extend([
    f'    readonly property var accentPresetIds: {json.dumps(accent_ids)}',
    '    readonly property var accentPalettes: ({',
])
for name, palette in palettes.items():
    lines.append(f'        {name}: {{')
    for mode, roles in palette.items():
        lines.append(f'            {mode}: {{')
        lines.extend(f'                {role}: "{value}",' for role, value in roles.items())
        lines.append('            },')
    lines.append('        },')
lines.extend([
    '    })',
    '    readonly property var activeAccent: {',
    '        const preset = accentPalettes[AppSettings.accentPreset];',
    '        return preset ? preset[dark ? "dark" : "light"] : null;',
    '    }',
    '    readonly property color accentIndicator: activeAccent ? accentInk : accent',
    '    readonly property bool accentUsesDarkForeground: accentText.r + accentText.g + accentText.b < 1.5',
    color_binding('taskSuccessInk', tokens['light']['accentInk'], tokens['dark']['accentInk']),
    '    function accentSwatch(preset: string): color {',
    '        const colors = accentPalettes[preset];',
    f'        return colors ? colors[dark ? "dark" : "light"].accent : '
    f'(dark ? "{tokens["dark"]["accent"]}" : "{tokens["light"]["accent"]}");',
    '    }',
])
lines.append(f'    readonly property real mainDensity: {layout["main"]["density"]}')
lines += ['    // Converts legacy logical insets; never applies a rendering transform.',
          '    function mainUnits(value: real): real { return value * mainDensity; }',
          '    // Round the density-adjusted base size before applying the accessibility scale.',
          '    function controlFontSize(size: real, density: real): real {',
          '        return Math.round(size / fontScale * density) * fontScale;',
          '    }']
for name, value in zip(['mainWindowWidth', 'mainWindowHeight'], layout['main']['logical_window']):
    lines.append(f'    readonly property int {name}: {value}')
for name, value in zip(['mainMinimumWidth', 'mainMinimumHeight'], layout['main']['minimum_window']):
    lines.append(f'    readonly property int {name}: {value}')
for key, value in layout['entry_viewer'].items():
    lines.append(f'    readonly property int entryViewer{key[0].upper() + key[1:]}: {value}')
for key, value in welcome.items():
    if key != "schema_version" and isinstance(value, (int, float)):
        if key == 'statusbar_height':
            value = layout['main']['interaction']['statusbarHeight']
        name = ''.join(part.title() for part in key.split('_'))
        lines.append(f'    readonly property real welcome{name}: {value}')
for key, value in drag_preview.items():
    if isinstance(value, (int, float)) and key != 'schema_version':
        name = ''.join(part.title() for part in key.split('_'))
        lines.append(f'    readonly property real dragPreview{name}: {value}')
for key, value in about.items():
    if key != 'schema_version' and isinstance(value, (int, float)):
        name = ''.join(part.title() for part in key.split('_'))
        lines.append(f'    readonly property real about{name}: {value}')
for key in ['logical_width', 'content_inset', 'section_gap', 'row_gap', 'title_size',
            'body_size', 'note_size', 'maximum_height', 'theme_artwork_width', 'theme_artwork_height',
            'theme_card_gap', 'theme_card_vertical_inset', 'hero_artwork_size', 'hero_gap', 'compact_list_factor']:
    name = ''.join(part.title() for part in key.split('_'))
    lines.append(f'    readonly property real settings{name}: {settings[key]}')
for key in ['logical_width', 'maximum_height', 'content_inset', 'section_gap', 'title_size',
            'body_size', 'note_size', 'count_size', 'card_radius', 'card_inset']:
    value = preflight[key]
    if isinstance(value, (int, float)):
        name = 'preflight' + ''.join(part.title() for part in key.split('_'))
        scale = ' * fontScale' if key.endswith('_size') else ''
        lines.append(f'    readonly property real {name}: {value}{scale}')
for key, value in layout['operation']['logical_widths'].items():
    identifier = ''.join(part.title() for part in key.split('-'))
    lines.append(f'    readonly property int operation{identifier}Width: {value}')
for key, value in layout['operation']['adding'].items():
    identifier = ''.join(part.title() for part in key.split('_'))
    lines.append(f'    readonly property real operationAdding{identifier}: {value}')
for key, value in password.items():
    if key != 'schema_version' and isinstance(value, (int, float)):
        name = 'password' + ''.join(part.title() for part in key.split('_'))
        scale = ' * fontScale' if key.endswith('_size') else ''
        lines.append(f'    readonly property real {name}: {value}{scale}')
lines.append(f'    readonly property real operationExtractDensity: {layout["operation"]["extract_density"]}')
lines.append(f'    readonly property real operationProgressDensity: {layout["operation"]["progress_density"]}')
lines.append(f'    readonly property real operationCreateDensity: {layout["operation"]["create_density"]}')
for key, value in layout['operation']['confirmation'].items():
    scale = ' * fontScale' if key.endswith('Size') else ''
    lines.append(f'    readonly property real confirmation{key[0].upper() + key[1:]}: {value}{scale}')
for key, value in layout['operation']['archive_comment'].items():
    lines.append(f'    readonly property real archiveComment{key[0].upper() + key[1:]}: {value}')
for key, value in layout['operation']['footer'].items():
    scale = ' * fontScale' if key.endswith('Size') else ''
    lines.append(f'    readonly property real operationFooter{key[0].upper() + key[1:]}: {value}{scale}')
for key, value in layout['operation']['support'].items():
    lines.append(f'    readonly property real operationSupport{key[0].upper() + key[1:]}: {value} * fontScale')
for key, value in layout['operation']['header'].items():
    scale = ' * fontScale' if key in ['titleSize', 'subtitleSize'] else ''
    lines.append(f'    readonly property real operationHeader{key[0].upper() + key[1:]}: {value}{scale}')
for key, value in layout['operation']['settings'].items():
    lines.append(f'    readonly property real settings{key[0].upper() + key[1:]}: {value}')
for key in ['task_menu_maximum_height', 'task_menu_footer_inset', 'task_indicator_size',
            'task_indicator_glyph_size', 'task_indicator_overlap']:
    name = ''.join(part.title() for part in key.split('_'))
    lines.append(f'    readonly property real {name[0].lower() + name[1:]}: {layout["controls"][key]}')
for key, value in layout['operation']['controls'].items():
    lines.append(f'    readonly property real operationControl{key[0].upper() + key[1:]}: {value}')
for key, value in layout['operation']['task_progress'].items():
    scale = ' * fontScale' if key.endswith('Size') else ''
    lines.append(f'    readonly property real taskProgress{key[0].upper() + key[1:]}: {value}{scale}')
for key, value in layout['operation']['components'].items():
    suffix = ' * fontScale' if key.endswith('Size') else ''
    lines.append(f'    readonly property real operation{key[0].upper() + key[1:]}: {value}{suffix}')
lines.extend([
    '    function operationFormHeight(lineHeight: real): real {',
    '        return Math.max(operationCreateFieldHeight, lineHeight + 2 * operationControlVerticalInset);',
    '    }',
    '    readonly property real operationInputRowHeight: Math.max(operationCreateInputRowHeight,',
    '        operationCreateBodySize * operationAddingRowLineFactor + operationAddingRowVerticalInset)',
])
for key in ['title_size', 'subtitle_size', 'body_size', 'section_size', 'note_size', 'count_size',
            'card_radius', 'card_inset', 'card_gap', 'row_height', 'details_height', 'client_height']:
    name = 'operationResult' + ''.join(word.title() for word in key.split('_'))
    scale = ' * fontScale' if key.endswith('_size') else ''
    lines.append(f'    readonly property real {name}: {result[key]}{scale}')
for key, value in tokens['light'].items():
    lines.append(color_binding(key, value, tokens['dark'][key], key if key in accent_roles else None))
for name, palette in [('Light', 'light'), ('Dark', 'dark')]:
    for role in ['text', 'textSecondary', 'accentInk']:
        prop = role[0].upper() + role[1:]
        lines.append(f'    readonly property color wallpaper{name}{prop}: "{tokens[palette][role]}"')
for prop, key in [('GlassTint', 'glass_tint_opacity'), ('GlassDangerInk', 'glass_danger_ink'),
                  ('ArchiveVisibilityMaximum', 'archive_visibility_maximum'),
                  ('ArchiveExposureMaximum', 'archive_exposure_maximum'),
                  ('ArchiveListTintOpacity', 'archive_list_tint_opacity'),
                  ('DiscoverySearchTintOpacity', 'discovery_search_tint_opacity'),
                  ('DiscoveryLightPanelTintOpacity', 'discovery_light_panel_tint_opacity'),
                  ('ArchiveHighlightOpacity', 'archive_highlight_opacity'),
                  ('GlassDividerOpacity', 'glass_divider_opacity'),
                  ('CreateTint', 'create_tint_opacity'), ('DropTint', 'drop_tint_opacity'),
                  ('DropBorderWidth', 'drop_border_width'),
                  ('GlassInk', 'glass_secondary_ink'), ('BlurSigma', 'blur_sigma'),
                  ('PreferredContrast', 'foreground_preferred_contrast')]:
    value = welcome['wallpaper'][key]
    if isinstance(value, list):
        light, dark = map(json.dumps, value)
        kind = 'color' if isinstance(value[0], str) else 'real'
        lines.append(f'    readonly property {kind} wallpaper{prop}: dark ? {dark} : {light}')
    else:
        lines.append(f'    readonly property real wallpaper{prop}: {value}')
lines.append('    readonly property color wallpaperGlassBorder: Qt.rgba(border.r, border.g, border.b,'
             ' border.a * wallpaperGlassDividerOpacity)')
lines.append('    readonly property color wallpaperArchiveListTint:'
             ' Qt.alpha(dark ? "#000000" : "#FFFFFF", wallpaperArchiveListTintOpacity)')
lines.append('    readonly property color wallpaperDiscoverySearchTint:'
             ' Qt.alpha(dark ? "#000000" : "#FFFFFF", wallpaperDiscoverySearchTintOpacity)')
lines.append('    readonly property color wallpaperDiscoveryLightPanelTint:'
             ' Qt.alpha("#FFFFFF", wallpaperDiscoveryLightPanelTintOpacity)')
lines.append(color_binding('wallpaperArchiveSelection',
                           wallpaper_selection('light', tokens['light']['accentInk']),
                           wallpaper_selection('dark', tokens['dark']['accentInk']),
                           'wallpaperArchiveSelection'))
lines.extend([
    '    function wallpaperArchiveHighlight(fill: color): color {',
    '        return Qt.rgba(fill.r, fill.g, fill.b, fill.a * wallpaperArchiveHighlightOpacity);',
    '    }',
])
for region, factor in welcome['wallpaper']['archive_exposure_factors'].items():
    name = ''.join(part.capitalize() for part in region.split('_'))
    lines.append(f'    readonly property real wallpaperArchive{name}Exposure: {factor}')
lines.append('    readonly property real wallpaperArchiveExposure: AppSettings.wallpaperVisibility'
             ' / wallpaperArchiveVisibilityMaximum * wallpaperArchiveExposureMaximum')
for index, mode in enumerate(('light', 'dark')):
    wallpaper = welcome['wallpaper']
    tint = round(wallpaper['glass_tint_opacity'][index] * 100)
    extreme = '#000000' if mode == 'light' else '#FFFFFF'
    for surface in ('canvas', 'surface'):
        backdrop = mix(extreme, tokens[mode][surface], tint)
        inks = [tokens[mode]['text'], wallpaper['glass_secondary_ink'][index],
                wallpaper['glass_danger_ink'][index]]
        if any(contrast(ink, backdrop) < 4.5 for ink in inks):
            raise ValueError(f'{mode} wallpaper glass ink on {backdrop} is below 4.5:1')
for key, value in tokens['type'].items():
    lines.append(f'    readonly property real {key}Size: {value} * fontScale')
    if key not in main['source_type']:
        lines.append(f'    readonly property real main{key[0].upper() + key[1:]}Size: {int(value * layout["main"]["density"] + .5)} * fontScale')
for key, value in controls['light'].items():
    lines.append(color_binding(key, value, controls['dark'][key], key if key in accent_roles else None))
for key, value in controls['size'].items():
    lines.append(f'    readonly property real {key}: {value} * fontScale')
for key, value in controls['shadow'].items():
    lines.append(f'    readonly property real menuShadow{key[0].upper() + key[1:]}: {value}')
for key, value in controls['motion'].items():
    if isinstance(value, int) and not isinstance(value, bool):
        lines.append(f'    readonly property int {key}: {value}')
for key, value in tree['geometry'].items():
    name = 'tree' + ''.join(word.title() for word in key.split('_'))
    lines.append(f'    readonly property real {name}: {value}')
for key, value in tree['colors']['light'].items():
    values = []
    for theme in ('light', 'dark'):
        color = tree['colors'][theme][key]
        if not color.startswith('#'):
            source_theme, color_key = color.split('.')
            color = tokens[source_theme][color_key]
        values.append(color)
    name = 'tree' + ''.join(word.title() for word in key.split('_')) + 'Color'
    override = {'selection': 'selection', 'hover': 'treeHover', 'focus': 'accentInk',
                'current_indicator': 'accentInk', 'branch_dot': 'accentInk'}.get(key)
    lines.append(color_binding(name, *values, override))
for name, value in [('gutter',24), ('gap',12), ('iconSize',20), ('controlRadius',tokens['radius']['control']),
                    ('panelRadius',tokens['radius']['panel']), ('buttonHeight',tokens['size']['button']),
                    ('toolbarButtonHeight',tokens['size']['toolbarButton']),
                    ('toolbarIconSize',tokens['size']['toolbarIcon']), ('toolbarRadius',tokens['radius']['toolbar']),
                    ('rowHeight',tokens['size']['row']), ('sidebarWidth',tokens['size']['sidebar']),
                    ('inspectorWidth',tokens['size']['inspector']),
                    ('inspectorCollapseWidth',tokens['size']['inspectorCollapseWidth'])]:
    lines.append(f'    readonly property real {name}: {value}')
lines.append(f'    readonly property real mainControlRadius: {tokens["radius"]["control"] * layout["main"]["density"]}')
lines.append(f'    readonly property real mainToolbarRadius: {tokens["radius"]["toolbar"] * layout["main"]["density"]}')
for key in ['inset', 'gap', 'iconSize', 'spinnerSize']:
    value = layout['main']['content_preview'][key]
    lines.append(f'    readonly property real contentPreview{key[0].upper() + key[1:]}: mainUnits({value})')
for key, value in layout['main']['content_preview']['selectionStack'].items():
    lines.append(f'    readonly property real contentPreviewStack{key[0].upper() + key[1:]}: {value}')
for key, value in layout['main']['content_preview']['refresh'].items():
    lines.append(f'    readonly property real contentPreviewRefresh{key[0].upper() + key[1:]}: {value}')
lines.append(f'    readonly property int contentPreviewImageSample: {layout["main"]["content_preview"]["image_display_sample"][0]}')
for key, value in layout['main']['interaction'].items():
    lines.append(f'    readonly property real main{key[0].upper() + key[1:]}: {value}')
for key, value in layout['main']['linux_frame'].items():
    lines.append(f'    readonly property real mainLinux{key[0].upper() + key[1:]}: {value}')
wordmark = layout['brand_wordmark']
wordmark_width, wordmark_height = wordmark['canvas']
lines.append(f'    readonly property real brandWordmarkAspect: {wordmark_width} / {wordmark_height}')
lines.append(f'    readonly property real titlebarWordmarkHeight: {wordmark["titlebar_height"]}')
lines.append(f'    readonly property real welcomeWordmarkHeight: {wordmark["welcome_height"]}')
for key, value in layout['main']['titlebar'].items():
    if key.startswith('tab_') and key not in ('tab_height', 'tab_vertical_inset', 'tab_radius'):
        name = 'main' + ''.join(part.title() for part in key.split('_'))
        lines.append(f'    readonly property real {name}: {value}')
for key, value in main['source_geometry'].items():
    if key in {'folderRowHeight', 'fileRowHeight'}:
        continue
    name = 'main' + key[0].upper() + key[1:]
    converted = value * main_scale
    if key == 'toolbarHeight':
        # Round shared boundaries, not every band independently: avoid accumulated drift.
        converted = round((main['source_geometry']['titleHeight'] + value) * main_scale) - round(main['source_geometry']['titleHeight'] * main_scale)
    elif key == 'statusHeight':
        converted = layout['main']['interaction']['statusbarHeight']
    title = layout['main']['titlebar']
    converted = {'titleHeight': title['height'], 'tabHeight': title['tab_height'],
                 'tabTopInset': title['tab_vertical_inset']}.get(key, converted)
    if key in {'nameIconInset', 'nameTextInset', 'nameHeaderInset'}:
        geometry = main['source_geometry']
        source_gap = geometry['nameIconInset'] - geometry['checkboxInset'] - geometry['checkboxSize']
        converted += layout['main']['interaction']['fileSelectionGap'] - source_gap * main_scale
    lines.append(f'    readonly property real {name}: {converted:.8f}')
for key, value in main['source_type'].items():
    name = 'main' + key[0].upper() + key[1:] + 'Size'
    lines.append(f'    readonly property real {name}: {int(value * main_scale + .5)} * fontScale')
lines += ['}', '']
header = '\n'.join([
    '// Generated by scripts/generate-qml-theme.py; edit tokens.json for palette changes.',
    '#pragma once', '', '#include <array>', '', 'namespace xdzip {',
    'inline constexpr std::array accentPresetIds{',
    *wrap(', '.join(json.dumps(name) for name in accent_ids) + ',', width=100,
          initial_indent='    ', subsequent_indent='    ', break_long_words=False),
    '};',
    '} // namespace xdzip', '',
])
for name, output in {'apps/desktop/ui/Theme.qml': '\n'.join(lines),
                     'apps/desktop/UiAccentPresets.h': header}.items():
    path = ROOT / name
    if args.check:
        if path.read_text() != output:
            raise SystemExit(f'{name} differs from source tokens; regenerate it')
    else:
        path.write_text(output)
