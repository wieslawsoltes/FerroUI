#!/usr/bin/env python3
"""Validate the FerroBoard component; no .NET or native-device certification."""
from pathlib import Path
import hashlib, json, subprocess
ROOT = Path(__file__).resolve().parents[1]
def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)
for row in json.loads((ROOT/'docs/upstream-files.json').read_text()):
    path=ROOT/'reference/ScreenKeyboardControl'/row['source']
    assert hashlib.sha256(path.read_bytes()).hexdigest()==row['sha256'], row['source']
for row in json.loads((ROOT/'docs/resources.json').read_text()):
    assert hashlib.sha256((ROOT/row['target']).read_bytes()).hexdigest()==row['sha256'], row['target']
for generator in ['resources', 'icon_data', 'builtin_themes']:
    run('python3', 'scripts/generate_'+generator+'.py', '--check')
# The crates of the component are members of the FerroUI workspace: they are named, so that a
# command does not select the whole workspace. The consumer is built on its own, as a downstream
# crate builds the libraries.
PACKAGES = ['-p', 'ferroboard-core', '-p', 'ferroboard-core-ferro', '-p', 'ferroboard-controls', '-p', 'ferroboard-sample']
CONSUMER = ['-p', 'ferroboard-native-consumer']
run('cargo', 'fmt', *PACKAGES, '--', '--check')
run('cargo', 'fmt', *CONSUMER, '--', '--check')
run('cargo', 'test', '--locked', *PACKAGES, '--no-fail-fast')
run('cargo', 'test', '--locked', *CONSUMER)
# Lints the component's own crates only: the framework crates they depend on are linted by the
# framework's own CI jobs, with the same toolchain.
run('cargo', 'clippy', '--locked', '--no-deps', *PACKAGES, '--all-targets', '--', '-D', 'warnings')
run('cargo', 'clippy', '--locked', '--no-deps', *CONSUMER, '--all-targets', '--', '-D', 'warnings')
print('Component crates, independent consumer and pinned reference/resources verified. Native devices remain separate.')
