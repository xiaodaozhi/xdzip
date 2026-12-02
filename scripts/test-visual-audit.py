#!/usr/bin/env python3
"""Keep the release visual audit aligned with the reviewed list-row contract."""

import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('visual_audit', ROOT / 'scripts/build-visual-audit.py')
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class VisualAuditTest(unittest.TestCase):
    def test_directory_and_file_rows_use_reviewed_layout(self):
        layout = json.loads((ROOT / 'specs/visual/layout-scale.json').read_text(encoding='utf-8'))
        expected = layout['main']['interaction']['fileRowHeight']
        rows = [dict(name=f'entry-{i}-0', height=expected, visible=True) for i in range(2)]
        self.assertTrue(all(result['passed'] for result in audit.audit_list_rows(rows, layout)))
        for index in range(2):
            changed = [dict(row) for row in rows]
            changed[index]['height'] = expected - 2
            results = audit.audit_list_rows(changed, layout)
            self.assertEqual([result['passed'] for result in results],
                             [i != index for i in range(2)])
        layout['main']['interaction']['fileRowHeight'] = expected + 3
        self.assertTrue(all(not result['passed'] for result in audit.audit_list_rows(rows, layout)))

    def test_missing_or_duplicate_rows_fail(self):
        layout = {'main': {'interaction': {'fileRowHeight': 45}}}
        row = dict(name='entry-0-0', height=45, visible=True)
        with self.assertRaises(ValueError):
            audit.audit_list_rows([row], layout)
        with self.assertRaises(ValueError):
            audit.audit_list_rows([row, row, dict(name='entry-1-0', height=45, visible=True)], layout)


if __name__ == '__main__':
    unittest.main()
