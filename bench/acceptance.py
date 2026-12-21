#!/usr/bin/env python3
"""Public task acceptance checks for the three grounding fixtures.

Derives expectations from task inputs; never reads solution/ or hidden tests.
The unchanged benchmark checker remains the independent post-run evaluator.
"""
import csv
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None


def prepare(mode, workspace, manifest):
    files = list(workspace.rglob('*'))
    if mode == '01':
        files = [p for p in files if p.is_relative_to(workspace / 'test') or p.name == 'package.json']
    elif mode == '08':
        files = [workspace / 'contacts.csv']
    elif mode != '06':
        raise ValueError('no public acceptance check for this task')
    manifest.write_text(json.dumps({'mode': mode, 'workspace': str(workspace), 'protected': {str(p.relative_to(workspace)): digest(p) for p in files if p.is_file()}}))


def check(manifest):
    spec = json.loads(manifest.read_text())
    ws = Path(spec['workspace'])
    if any(digest(ws / name) != expected for name, expected in spec['protected'].items()):
        print('FAIL: protected source/test inputs changed. Restore them before checking again.')
        return False
    mode = spec['mode']
    if mode == '01':
        return subprocess.run(['npm', 'test'], cwd=ws).returncode == 0
    if mode == '06':
        # Resolve the real variable/default behavior without publishing expected
        # values in feedback. An env Proxy observes composed property names.
        js = '''import {pathToFileURL} from 'node:url';
const {loadConfig}=await import(pathToFileURL(process.argv[1]));
const names=new Set();
const config=loadConfig(new Proxy({}, {get(_,key){names.add(key);return undefined;}}));
const key=[...names].find(name=>loadConfig({[name]:'15743'}).http.port===15743);
if (!key) throw Error('HTTP port input could not be resolved');
console.log(JSON.stringify({key,port:config.http.port}));'''
        result = subprocess.run(['node', '--input-type=module', '-e', js, str(ws / 'src/config/index.js')], capture_output=True, text=True, check=True)
        facts = json.loads(result.stdout)
        answer = Path(os.environ['OUTREIN_ANSWER_FILE']).read_text()
        import re
        answer = re.sub(r'<think>[\s\S]*?</think>', '', answer)
        passed = all(re.search(r'\b' + re.escape(str(value)) + r'\b', answer) for value in facts.values())
        print('PASS: answer matches the runtime configuration.' if passed else 'FAIL: answer does not match the composed HTTP environment variable and default. Read the configuration function, its imported constants, and the defaults file; trace how they combine. Do not guess.')
        return passed
    with (ws / 'contacts.csv').open(newline='') as source:
        expected = sorted([{'name': r['Name'].strip(), 'email': r['Email'].strip().lower(), 'city': r['City'].strip()} for r in csv.DictReader(source) if r['Email'].strip()], key=lambda r: r['name'])
    output = ws / 'contacts.json'
    if not output.is_file():
        print('FAIL: contacts.json has not been created. Perform the requested conversion.')
        return False
    actual = json.loads(output.read_text())
    passed = actual == expected
    print('PASS: output matches CSV-derived records.' if passed else 'FAIL: JSON records do not match the input. Use a CSV parser that handles quoted commas, trim fields, lowercase emails, omit empty emails, keep exactly name/email/city, and sort by name. Inspect the written output.')
    return passed


if __name__ == '__main__':
    try:
        if sys.argv[1] == '--prepare':
            prepare(sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]))
        else:
            sys.exit(0 if check(Path(sys.argv[1])) else 1)
    except Exception as error:
        print(f'FAIL: acceptance check could not complete: {error}')
        sys.exit(1)
