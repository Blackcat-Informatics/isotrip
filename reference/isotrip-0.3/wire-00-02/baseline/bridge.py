"""isotrip 0.1 T5 interchange demo for the bundled, trusted fixtures only.

Run python3 bridge.py --test with Node 24+ and the dependencies of build.py.
The demo keeps all rows in RAM. It uses the kit decoder at both endpoints
and does not implement general input validation or arbitrary table mapping.
"""
import argparse
import base64
import csv
import io
import json
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
import build
import views

HERE = Path(__file__).resolve().parent
EXAMPLES = {'a-rdf12', 'a-overlay'}
JS = """
import {decode} from './verify.mjs'
import {readFileSync} from 'node:fs'
process.stdout.write(JSON.stringify(decode(readFileSync(0))))
"""


def decode(wire):
    return json.loads(subprocess.check_output(
        ['node', '--input-type=module', '-e', JS], input=wire, cwd=HERE))


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def t5(result):
    # Sort for locally reproducible examples. Asset sequence remains significant.
    explicit = result['logical']
    names = sorted(['G', compact(g), '', '', ''] for g in explicit['names'])
    quads = sorted(['Q', compact(g) if g else '', compact(s), compact(p), compact(o)]
                   for g, s, p, o in explicit['quads'])
    return names + quads + [['A', *a] for a in result['assetRows']]


def csv_bytes(rows):
    out = io.StringIO(newline='')
    csv.writer(out, quoting=csv.QUOTE_ALL, lineterminator='\r\n').writerows(rows)
    return out.getvalue().encode('utf-8')


def from_rows(rows):
    """Re-intern from scratch. The stream uses one raw batch if any RDF is present."""
    terms, index, names, quads, assets = [], {}, [], [], []

    def intern(term):
        label = compact(term)
        if label in index:
            return index[label]
        match term:
            case ['I', iri]:
                raw = build.iri(iri)
            case ['B', number]:
                raw = build.blank(int(number))
            case ['L', lexical, datatype]:
                raw = build.lit(intern(['I', datatype]), lexical)
            case ['D', lexical, language, direction]:
                raw = build.lang(language, direction, lexical)
            case ['T', s, p, o]:
                raw = build.triple(intern(s), intern(p), intern(o))
            case _:
                raise ValueError('Unknown term')
        # Recursive dependencies were inserted first.
        terms.append(raw)
        index[label] = len(terms)
        return len(terms)

    for op, g, s, p, o in rows:
        if op == 'G' and g and not (s or p or o or quads or assets):
            names.append(intern(json.loads(g)))
        elif op == 'Q' and not assets:
            graph = intern(json.loads(g)) if g else 0
            if graph and graph not in names:
                raise ValueError('Undeclared graph')
            quads.append([graph, *(intern(json.loads(x)) for x in (s, p, o))])
        elif op == 'A' and g == str(len(assets) + 1):
            data = base64.b64decode(o, validate=True)
            if base64.b64encode(data).decode('ascii') != o:
                raise ValueError('Noncanonical base64')
            views.expand(int(g), int(s), p, data)
            assets.append(build.asset(int(g), int(s), p, data))
        else:
            raise ValueError('Unexpected T5 row')
    rdf = [build.reset(), build.batch(terms, names, quads)] if names or quads else []
    return build.stream(*rdf, *assets)


def check(case):
    path = HERE / case['file']
    source = path.read_bytes()
    if build.h(source).hex() != case['sha256']:
        raise AssertionError(path)
    decoded = decode(source)
    expected = case['expected']
    rows = t5(decoded)
    if decoded['assets'] != expected['assets'] or rows != t5(dict(
            logical=expected['logical'], assetRows=decoded['assetRows'])):
        raise AssertionError(f'{path.name}: unexpected source dataset')

    table = csv_bytes(rows)
    document = compact(rows).encode('utf-8')
    by_csv = list(csv.reader(io.StringIO(table.decode('utf-8'), newline=''), strict=True))
    by_json = json.loads(document.decode('utf-8'))
    rebuilt = []
    for route in (by_csv, by_json):
        wire = from_rows(route)
        if route != rows or t5(decode(wire)) != rows:
            raise AssertionError(f'{path.name}: T5 round trip changed the dataset or assets')
        rebuilt.append(wire)
    if rebuilt[0] != rebuilt[1]:
        raise AssertionError(f'{path.name}: nondeterministic fixture encoding')
    return {'csv': table, 'json': document, 'itp': rebuilt[0]}


def test():
    count = 0
    for case in json.loads((HERE / 'manifest.json').read_bytes()):
        name = Path(case['file']).stem
        if case['error'] or name.startswith('size-'):
            continue
        files = check(case)
        if name in EXAMPLES:
            for suffix, data in files.items():
                path = HERE / 'bridge' / f'{name}.{suffix}'
                if path.read_bytes() != data:
                    raise AssertionError(f'Frozen example changed: {path.name}')
        count += 1
    print(f'{count} fixtures × CSV and JSON = {2 * count} T5 round trips passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--test', action='store_true', required=True)
    parser.parse_args()
    test()
