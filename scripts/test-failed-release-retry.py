#!/usr/bin/env python3
import json
import runpy
import unittest
from unittest.mock import patch

m = runpy.run_path('scripts/check-version-commits.py')
f = m['check_failed_retry']
g = f.__globals__
old = {'version':'0.24.20','display_version':'0.24.20','channel':'stable','build':131}
new = {'version':'0.24.21','display_version':'0.24.21','channel':'stable','build':132}
source = 'a' * 40
run = {'path':'.github/workflows/release.yml','event':'workflow_dispatch','head_branch':'main','head_sha':source,'status':'completed','conclusion':'failure'}
jobs = [{'jobs':[{'name':n,'status':'completed','conclusion':'success'} for n in ('resolve','draft')]}]
drafts = [[{'tag_name':'v0.24.20','draft':True,'published_at':None}]]

class TestRetry(unittest.TestCase):
 def check(self, r, d):
  responses = iter([r, jobs, d])
  with patch.dict(g, {'version':lambda _: old, 'git':lambda *args: source, 'next_version':lambda *_:'0.24.21'}), patch.object(g['subprocess'], 'check_output', side_effect=lambda *a,**k: (''.join(json.dumps(x) for x in (v if isinstance(v, list) else [v]))).encode() if (v := next(responses)) is not None else b''):
   f('parent',new,'123')
 def test_accept(self): self.check(run,drafts)
 def test_nonfailure_rejected(self):
  with self.assertRaises(ValueError): self.check({**run,'conclusion':'success'},drafts)
 def test_wrong_sha_rejected(self):
  with self.assertRaises(ValueError): self.check({**run,'head_sha':'b'*40},drafts)
 def test_public_rejected(self):
  with self.assertRaises(ValueError): self.check(run,[[{**drafts[0][0],'draft':False,'published_at':'now'}]])
 def test_wrong_tag_rejected(self):
  with self.assertRaises(ValueError): self.check(run,[[{**drafts[0][0],'tag_name':'v0.24.19'}]])

if __name__ == '__main__': unittest.main()
