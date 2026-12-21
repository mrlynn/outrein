import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch
import acceptance


class PublicAcceptanceTests(unittest.TestCase):
    def test_bare_fixture_fails_solution_passes_and_protected_mutation_fails(self):
        for name in ('01-fix-discount', '06-answer-question', '08-csv-to-json'):
            with self.subTest(task=name), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                task = Path(__file__).resolve().parent / 'tasks' / name
                ws = root / 'workspace'
                shutil.copytree(task / 'fixture', ws)
                manifest = root / 'check.json'
                answer = root / 'answer.txt'
                answer.write_text('')
                acceptance.prepare(name[:2], ws, manifest)
                with patch.dict(os.environ, {'OUTREIN_ANSWER_FILE': str(answer)}), contextlib.redirect_stdout(io.StringIO()):
                    self.assertFalse(acceptance.check(manifest))
                    if (task / 'solution').exists():
                        shutil.copytree(task / 'solution', ws, dirs_exist_ok=True)
                    if (task / 'solution-answer.txt').exists():
                        answer.write_text((task / 'solution-answer.txt').read_text())
                    self.assertTrue(acceptance.check(manifest))
                    if name.startswith('06'):
                        correct = answer.read_text()
                        answer.write_text('<think>' + correct + '</think> Unsupported final answer.')
                        self.assertFalse(acceptance.check(manifest))
                        answer.write_text(correct)
                    protected = next(iter(json.loads(manifest.read_text())['protected']))
                    (ws / protected).write_text('changed')
                    self.assertFalse(acceptance.check(manifest))


if __name__ == '__main__':
    unittest.main()
