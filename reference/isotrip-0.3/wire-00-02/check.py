"""Verify the frozen isotrip 0.2 kit and reproduce its experiments offline.

Run python3 check.py after installing requirements.txt. Use --skip-native
to omit the optional C++20 build and native/results.json reproduction.
"""
import argparse
import ctypes.util
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
PYTHON = (sys.executable, '-B', '-X', 'utf8')
GENERATORS = (
    'build.py', 'lifting.py', 'columns.py', 'chunks.py', 'compact.py',
    'identity.py', 'adaptive.py', 'neighbourhood.py', 'proofs.py',
    'test-gpd.py', 'query.py', 'web/fixtures.py',
)
OUTPUTS = (
    'vectors', 'priors', 'lifting', 'columns', 'chunks', 'compact', 'identity',
    'adaptive', 'neighbourhood', 'proofs', 'gpd', 'query',
)


def need(ok, message):
    if not ok:
        raise RuntimeError(message)


def checksums():
    # Nested releases are payload. Only interpret the 0.2 root manifest.
    path = ROOT / 'SHA256SUMS'
    if not path.exists():
        return
    seen = set()
    for line in path.read_text(encoding='utf-8').splitlines():
        digest, name = line.split('  ', 1)
        source = ROOT / name
        need(source.resolve().is_relative_to(ROOT) and name not in seen,
             f'Unexpected checksum path {name}')
        seen.add(name)
        need(hashlib.sha256(source.read_bytes()).hexdigest() == digest,
             f'Checksum mismatch for {name}')
    need(seen, 'Empty SHA256SUMS')
    print(f'Verified {len(seen)} release checksums', flush=True)


def section(spec, number):
    start = re.search(r'^(#{1,6}) +' + re.escape(number) + r'\.? +.*$', spec, re.M)
    need(start, f'Missing section {number}')
    following = spec[start.end():]
    return re.split(r'^#{1,' + str(len(start[1])) + r'} +', following, maxsplit=1, flags=re.M)[0]


def examples():
    spec = (ROOT / 'isotrip-specification-0.2.md').read_text(encoding='utf-8')
    blocks = re.findall(r'^```text\n(.+?)\n```$', section(spec, '15'), re.M | re.S)
    files = ('vectors/a-empty.itp', 'vectors/s-empty.itp', 'vectors/s-one.itp', 'compact/one.itp')
    need(len(blocks) == len(files), 'Expected four wire examples in §15')
    for path, text in zip(files, blocks):
        need((ROOT / path).read_bytes() == bytes.fromhex(text), f'§15 differs from {path}')
    schema = re.findall(r'^```json\n(.+?)\n```$', section(spec, '9.10.4'), re.M | re.S)
    expected = (ROOT / 'gpd/station.schema.json').read_bytes()
    need(len(schema) == 1 and schema[0].encode('utf-8') == expected,
         '§9.10.4 differs from gpd/station.schema.json')
    print('Four wire examples and the station schema match the specification', flush=True)


def frozen_tests():
    for test in ('verify.mjs', 'test-new.mjs', 'test-sizes.mjs', 'test-packed.mjs',
                 'test-gpd.mjs', 'web/test-web.mjs'):
        subprocess.run(['node', test], cwd=ROOT, check=True)
    subprocess.run(['node', '--check', 'web/page.mjs'], cwd=ROOT, check=True)
    subprocess.run([*PYTHON, 'gpd-limits.py'], cwd=ROOT, check=True)
    for script in ('views.py', 'bridge.py'):
        subprocess.run([*PYTHON, script, '--test'], cwd=ROOT, check=True)


def files(folder):
    return {p.relative_to(folder) for p in folder.rglob('*') if p.is_file()}


def rebuild(work, native):
    # Start without any wire vectors or measured results. Only the generators,
    # reference decoders, public input and native dependencies are copied.
    for pattern in ('*.py', '*.mjs', 'web/fixtures.py', 'data/seattle-weather.csv'):
        for path in ROOT.glob(pattern):
            target = work / path.relative_to(ROOT)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
    if native:
        src = ROOT / 'native'
        shutil.copytree(src, work / 'native', ignore=shutil.ignore_patterns('results.json', '__pycache__'))
    inputs = files(work)
    # On hosts without ZDICT_getDictHeaderSize adaptive.py locates the cut by
    # matching this exact suffix in a freshly trained dictionary.
    try:
        lib = ctypes.util.find_library('zstd')
        header_api = lib and hasattr(ctypes.CDLL(lib), 'ZDICT_getDictHeaderSize')
    except OSError:
        header_api = False
    if not header_api:
        print('Using the reference suffix to identify the trained dictionary header', flush=True)
        (work / 'adaptive').mkdir()
        shutil.copyfile(ROOT / 'adaptive/training-content.bin', work / 'adaptive/training-content.bin')
    scripts = GENERATORS + (('native/measure.py',) if native else ())
    for script in scripts:
        print(f'Rebuilding {script}', flush=True)
        run = subprocess.run([*PYTHON, script], cwd=work, stdout=subprocess.PIPE)
        if run.returncode:
            sys.stdout.buffer.write(run.stdout)
            run.check_returncode()
    generated = files(work) - inputs
    expected = {Path('sizes.json'), Path('manifest.json')}
    expected.update(path.relative_to(ROOT) for path in (ROOT / 'web').glob('*.itp'))
    if native:
        expected.add(Path('native/results.json'))
    for folder in OUTPUTS:
        expected.update(Path(folder) / p for p in files(ROOT / folder)
                        if p.suffix != '.md' or p.name == 'source.md')
    need(expected == generated,
         f'Output inventory differs. Missing {sorted(expected-generated)}, new {sorted(generated-expected)}')
    changed = [str(p) for p in sorted(generated) if (work / p).read_bytes() != (ROOT / p).read_bytes()]
    need(not changed, f'Byte differences in {changed}')
    result = json.loads((work / 'lifting/results.json').read_bytes())
    need(result['extraction_and_overlay_verified'], 'CSV extraction or overlay failed')
    print(f'All {len(generated)} rebuilt files match the frozen kit byte for byte', flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--skip-native', action='store_true', help='omit the native ALP and FSST rebuild')
    args = parser.parse_args()
    need(sys.version_info >= (3, 11), 'Use Python 3.11+')
    need(not sys.flags.optimize, 'Run without -O so the fixture assertions execute')
    import zstandard as z
    node = subprocess.check_output(['node', '--version'], text=True).strip()
    print(f'Python {sys.version.split()[0]}, Node {node}, zstandard {z.__version__}, '
          f'libzstd {z.ZSTD_VERSION}', flush=True)
    need(int(node.lstrip('v').split('.')[0]) >= 24, 'Use Node 24+')
    need(z.__version__ == '0.25.0' and z.ZSTD_VERSION == (1, 5, 7),
         'Byte reproduction requires zstandard 0.25.0 built with libzstd 1.5.7')
    checksums()
    examples()
    frozen_tests()
    if args.skip_native:
        print('Skipping native rebuild by request', flush=True)
    with tempfile.TemporaryDirectory(prefix='isotrip-') as directory:
        rebuild(Path(directory), not args.skip_native)


if __name__ == '__main__':
    main()
