#!/usr/bin/env python3
"""Compare unedited Qt captures with the frozen C01 control review contract."""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--input', type=Path, required=True)
p.add_argument('--output', type=Path, required=True)
args = p.parse_args()
reference = json.loads((ROOT/'specs/visual/create-reference.json').read_text(encoding="utf-8"))
assert hashlib.sha256((ROOT/reference['source']).read_bytes()).hexdigest() == reference['sha256']
contract = reference['reviewed_control_contract']
palette = json.loads((ROOT/'specs/visual/tokens.json').read_text(encoding="utf-8"))
adding = json.loads((ROOT/'specs/visual/layout-scale.json').read_text(encoding="utf-8"))['operation']['adding']
destination = json.loads((ROOT/reference['destination_field_reference']).read_text(encoding="utf-8"))
destination_scale = destination['source_to_logical'][0] / destination['source_to_logical'][1]
checks = []
def check(name, actual, expected, tolerance=.5):
    passed = abs(actual-expected) <= tolerance if isinstance(actual,(int,float)) and isinstance(expected,(int,float)) else actual == expected
    checks.append(dict(name=name,actual=actual,expected=expected,tolerance=tolerance,passed=passed))
for scene in ['create-light','create-dark','create-remove-hover','create-field-focus','create-dropdown','create-removed']:
    capture = json.loads((args.input/(scene+'.json')).read_text(encoding="utf-8"))
    nodes = {n['name']:n for n in capture['nodes'] if n['visible'] and n.get('name')}
    check(scene+'/width', capture['width'], reference['logical_width'])
    check(scene+'/DPR width', capture['imageWidth']/capture['dpr'], capture['width'],1)
    check(scene+'/DPR height', capture['imageHeight']/capture['dpr'], capture['height'],1)
    check(scene+'/actual summary',nodes['createInputSummary']['text'], '2 个文件，19.0 MB' if scene=='create-removed' else reference['summary_fixture']['display'])
    header = nodes['createInputHeader']
    heading = nodes['createInputHeading']
    add_file = nodes['createAddFiles']
    add_folder = nodes['createAddDirectories']
    surface = nodes['createInputSurface']
    input_list = nodes['createInputList']
    summary = nodes['createInputSummary']
    check(scene+'/source heading and actions vertically centered',
          heading['y'] + heading['height']/2, add_file['y'] + add_file['height']/2, 1)
    check(scene+'/source actions right edge',add_folder['x']+add_folder['width'],header['x']+header['width'])
    check(scene+'/source frame below heading',surface['y']-header['y']-header['height'],6)
    check(scene+'/source summary below frame',summary['y']-surface['y']-surface['height'],6)
    check(scene+'/source list top inset',input_list['y']-surface['y'],adding['source_list_vertical_inset'])
    check(scene+'/source list bottom inset',surface['y']+surface['height']-input_list['y']-input_list['height'],
          adding['source_list_vertical_inset'])
    options_heading = nodes['createOptionsHeading']
    options_note = nodes['createProfileNote']
    format_field = nodes['createFormat']
    check(scene+'/options note aligned with heading',options_note['x'],options_heading['x'])
    check(scene+'/options use full card width',format_field['x'] + format_field['width'],
          options_note['x'] + options_note['width'])
    dark = scene=='create-dark'
    password = nodes['createPasswordBackground']
    check(scene+'/disabled password fill',password['color'].upper(),
          palette['dark' if dark else 'light']['operationFieldInactiveSurface'].upper())
    for name in ['createName','createFormat','createVolume','createLevel']:
        field,bg = nodes[name],nodes[name+'Background']
        check(scene+'/'+name+'/radius',bg['radius'],contract['field_radius'],.01)
        check(scene+'/'+name+'/body font',field['fontPixelSize'],reference['body_size'],.01)
        # Focus uses the same normal border, without an extra outline.
        if scene in ['create-light','create-dark']:
            check(scene+'/'+name+'/border',bg['border.color'].upper(),'#485469' if dark else contract['field_border'])
        if name != 'createName':
            check(scene+'/'+name+'/height',field['height'],reference['field_height'],1.5)
            icon = nodes[name+'Indicator']
            check(scene+'/'+name+'/chevron right inset',field['x']+field['width']-icon['x']-icon['width'],contract['select_icon_right_inset'],.01)
            check(scene+'/'+name+'/chevron center',field['y']+field['height']/2,icon['y']+icon['height']/2,.01)
    frame = nodes['createDestinationField']
    name_field = nodes['createName']
    path = nodes['createTarget']
    change = nodes['createChangeTarget']
    folder = nodes['createDestinationFieldFolder']
    check(scene+'/destination height',frame['height'],destination['source_field_height']*destination_scale,1.5)
    check(scene+'/destination aligned left with filename',frame['x'],name_field['x'])
    check(scene+'/destination equal width to filename',frame['width'],name_field['width'])
    check(scene+'/destination equal height to filename',frame['height'],name_field['height'],.01)
    check(scene+'/destination body font',path['fontPixelSize'],reference['body_size'],.01)
    check(scene+'/destination folder icon',folder['source'].endswith('/folder.png'),True)
    check(scene+'/destination order',frame['x'] < folder['x'] < path['x'] < change['x'],True)
    check(scene+'/destination button inset',frame['x']+frame['width']-change['x']-change['width'],change['y']-frame['y'])
    check(scene+'/destination button centered',change['y']+change['height']/2,frame['y']+frame['height']/2)
    check(scene+'/destination frame border',frame['border.color'].upper(),'#485469' if dark else contract['field_border'])
    for name in ['createCancel','startCreate','createAddFiles','createAddDirectories']:
        button,bg = nodes[name],nodes[name+'Background']
        check(scene+'/'+name+'/radius',bg['radius'],contract['button_radius'],.01)
        footer = name in ['createCancel','startCreate']
        check(scene+'/'+name+'/height',button['height'],32 if footer else 28,1.5)
        if footer:
            check(scene+'/'+name+'/fully visible',0<=button['y'] and button['y']+button['height']<=capture['height'],True)
        if scene in ['create-light','create-dark']:
            check(scene+'/'+name+'/border',bg['border.color'].upper(),'#485469' if dark else contract['neutral_button_border'])
    row_count = 2 if scene=='create-removed' else 3
    for i in range(row_count):
        check(scene+f'/source row {i} divider',f'createInputRow-{i}Divider' in nodes,i < row_count - 1)
        button,icon = nodes[f'createRemoveInput-{i}'],nodes[f'createRemoveInput-{i}Icon']
        check(scene+f'/remove{i}/hit width',button['width'],contract['remove_hit_size'],.01)
        check(scene+f'/remove{i}/artwork',icon['width'],contract['remove_artwork_size'],.01)
        check(scene+f'/remove{i}/x center',button['x']+button['width']/2,icon['x']+icon['width']/2,.01)
        check(scene+f'/remove{i}/y center',button['y']+button['height']/2,icon['y']+icon['height']/2,.01)
        check(scene+f'/remove{i}/canonical glyph',icon['source'].endswith('/remove.png'),True)
report = dict(passed=sum(c['passed'] for c in checks),failed=sum(not c['passed'] for c in checks),checks=checks,
              source=reference['source'],source_sha256=reference['sha256'],
              limits=['Offscreen client captures exclude OS decorations; native desktop appearance needs manual review.',
                      'Measured controls do not imply pixel-identical fonts or identical file icons to historical artwork.'])
args.output.parent.mkdir(parents=True,exist_ok=True)
args.output.write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n', encoding='utf-8')
for check in checks:
    if not check['passed']: print(json.dumps(check,ensure_ascii=False))
print(f"C01 Qt control review: {report['passed']} passed, {report['failed']} failed")
raise SystemExit(bool(report['failed']))
