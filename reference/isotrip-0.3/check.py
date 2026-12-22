"""Offline isotrip 0.3 kit checks. Use --full to reproduce the larger experiments.

Run with Python 3.11+, zstandard 0.25.0, Node 24+, a C compiler, GNU
binutils and sh. The full run also builds the wire lab with a C++20 compiler.
All generated output goes to temporary directories.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
EX = ROOT / 'examples'
WIRE = ROOT / 'wire-00-02'
PYTHON = (sys.executable, '-B', '-X', 'utf8')
STUDY = 'binary-study'


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def checksums():
    # Nested releases have their own manifests. Read paths relative to this one.
    manifest = ROOT / 'SHA256SUMS'
    if not manifest.exists():
        return
    seen = set()
    for line in manifest.read_text(encoding='utf-8').splitlines():
        expected, name = line.split('  ', 1)
        path = (ROOT / name).resolve()
        require(path.is_relative_to(ROOT) and path not in seen, f'Invalid checksum path {name}')
        require(digest(path) == expected, f'Checksum mismatch for {name}')
        seen.add(path)
    require(seen, 'Empty SHA256SUMS')
    print(f'Checked {len(seen)} release checksums', flush=True)


def section(text, number):
    heading = re.search(r'^(#{1,6}) +' + re.escape(number) + r'\.? +.*$', text, re.M)
    require(heading, f'Missing §{number}')
    end = r'^#{1,' + str(len(heading[1])) + r'} +'
    return re.split(end, text[heading.end():], maxsplit=1, flags=re.M)[0]


def specification():
    spec = (ROOT / 'isotrip-specification-0.3.md').read_text(encoding='utf-8')
    blocks = re.findall(r'^```text\n(.+?)\n```$', section(spec, '15'), re.M | re.S)
    names = ('vectors/a-empty.itp', 'vectors/s-empty.itp', 'vectors/s-one.itp', 'compact/one.itp')
    require(len(blocks) == len(names), 'Expected four complete hex blocks in §15')
    for block, name in zip(blocks, names):
        require(bytes.fromhex(block) == (WIRE / name).read_bytes(), f'§15 differs from {name}')
    known = section(spec, '7.3.5')
    contexts = re.findall(r'^```json\n(.+?)\n```$', known, re.M | re.S)
    context = (EX / 'radio-context.json').read_bytes()
    require(contexts and contexts[0].encode('utf-8') == context, '§7.3.5 context differs')
    radio = json.loads((EX / 'radio.json').read_bytes())
    pin = sha256(context).hexdigest()
    require(pin == radio['contextSHA256'] and f'`{pin}`' in known, '§7.3.5 context digest differs')
    fields = json.loads(context)
    require(fields[6] == radio['schemaSHA256'] == sha256(fields[7].encode()).hexdigest(),
            'Radio schema digest differs')
    packet = (EX / 'reading.bin').read_bytes()
    require(packet.hex() == radio['packet'] and f"`{packet.hex(' ')}`" in known, 'Radio packet differs')
    print('Four §15 units and the §7.3.5 context, pins and first packet matched', flush=True)


def reports():
    # Bind each digest to its intended file, including the output that becomes
    # the input of the second conversion. Never look up a file by digest alone.
    files = {
        'intrinsic': (EX / 'canonical.csv', EX / 'matrix.json'),
        'residual': (EX / 'input.csv', EX / 'matrix.json'),
        'archival': (EX / 'input.csv', EX / 'matrix.json'),
        'irreversible': (EX / 'input.csv', EX / 'matrix.json'),
        'refuse': (EX / 'input.csv', None),
        'to-stream': (WIRE / 'query/annotated.itp', EX / 'to-stream.itp'),
        'to-archive': (EX / 'to-stream.itp', EX / 'to-archive.itp'),
    }
    def pin(path):
        return 'file-sha256:' + digest(path)
    witnesses = {
        'residual': [{'role': 'residual', 'format': 'csv-shape-1', 'commitment': pin(EX / 'shape.json')}],
        'archival': [{'role': 'archive', 'format': 'csv-rect', 'commitment': pin(EX / 'input.csv')}],
    }
    for suffix in ('.report.json', '.request.json'):
        actual = {p.name for p in EX.glob('*' + suffix)}
        require(actual == {key + suffix for key in files}, f'Unexpected example inventory {actual}')
    for key, (source, target) in files.items():
        request = EX / (key + '.request.json')
        req = json.loads(request.read_bytes())
        report = json.loads((EX / (key + '.report.json')).read_bytes())
        require(key == report['id'] == req['id'], f'{key} ID')
        require(report['request'] == pin(request), f'{key} request bytes')
        require(report['input'] == req['input'] == pin(source), f'{key} input bytes')
        require(report['witnesses'] == witnesses.get(key, []), f'{key} witness bytes')
        if target is None:
            require(report['status'] == 'refused' and report['commitment'] is None and
                    report['error']['code'] == 'E_LOSS', f'{key} refusal')
        else:
            require(report['status'] == 'committed' and report['commitment'] == pin(target),
                    f'{key} output bytes')
        if key.startswith('to-'):
            [binding] = report['types']
            require(binding['schemaHash'] == req['pins']['1'] == digest(WIRE / 'gpd/station.schema.json')
                    and binding['sourceHash'] == digest(WIRE / 'gpd/station.csv'), f'{key} type pins')
    print(f'{len(files)} report pairs checked, including both witnesses and both typed handoffs', flush=True)


def run(*args, cwd=ROOT, quiet=False):
    print('Running', args[-1], flush=True)
    result = subprocess.run(args, cwd=cwd, stdout=subprocess.PIPE if quiet else None)
    if result.returncode and result.stdout:
        sys.stdout.buffer.write(result.stdout)
    result.check_returncode()


def studies(work):
    # Copy only independent inputs and scripts into the experiment folders.
    # The two frozen graph projections are inputs. Never run extract.py here.
    scripts = (f'{STUDY}/compare.py', 'stream-study/run.py',
               'ontology/run.py', 'ontology/whole.py', 'ontology/engine.py')
    inputs = set(map(Path, (*scripts, 'ontology/module.ttl', 'ontology/input.json', 'ontology/full.json')))
    for name in inputs:
        dest = work / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, dest)
    wire = work / WIRE.name
    shutil.copytree(WIRE, wire, ignore=shutil.ignore_patterns('__pycache__'))
    for script in scripts:
        run(*PYTHON, script, cwd=work, quiet=True)
    expected = {Path(STUDY) / 'results.json', Path('stream-study/results.json')}
    expected.update(p.relative_to(ROOT) for p in (ROOT / 'ontology').iterdir()
                    if p.is_file() and p.suffix in {'.json', '.nt', '.zst', '.itp'})
    expected -= inputs
    built = {p.relative_to(work) for folder in (STUDY, 'stream-study', 'ontology')
             for p in (work / folder).rglob('*') if p.is_file()} - inputs
    require(expected == built, f'Missing outputs {expected - built}, unexpected outputs {built - expected}')
    changed = [str(p) for p in sorted(built) if digest(work / p) != digest(ROOT / p)]
    require(not changed, f'Rebuilt experiment bytes differ in {changed}')
    print(f'{len(built)} study outputs matched byte for byte', flush=True)
    run(*PYTHON, 'check.py', cwd=wire)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--full', action='store_true',
                        help='also rebuild the binary comparison, Stream, ontology and native wire studies')
    args = parser.parse_args()
    require(sys.version_info >= (3, 11) and not sys.flags.optimize, 'Use Python 3.11+ without -O')
    checksums()
    specification()
    reports()
    run(*PYTHON, 'exercise.py')
    run(*PYTHON, 'composition.py')
    run(*PYTHON, 'radio_gateway.py')
    run('sh', 'radio/run.sh')
    if args.full:
        with tempfile.TemporaryDirectory(prefix='isotrip-03-') as folder:
            studies(Path(folder))
    print('Full kit checks passed' if args.full else 'Smoke checks passed', flush=True)


if __name__ == '__main__':
    main()
