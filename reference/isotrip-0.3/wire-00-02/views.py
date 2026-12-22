"""isotrip 0.2 asset views. Run python3 views.py --test beside the views/ folder.

This reference expands one asset in memory. It does not authorize I/O, select
asset keys, check the enclosing message or merge application assertions.
"""
import hashlib
import json
import re
from pathlib import Path

BASE = 'https://isotrip.dev/0.2/'
INTEGER = 'http://www.w3.org/2001/XMLSchema#integer'
MEDIA = re.compile(r'[a-z0-9][a-z0-9.+_-]*/[a-z0-9][a-z0-9.+_-]*')
ALLOWED = {1: ('application/json',), 2: ('text/csv',), 3: ('text/plain', 'text/markdown'), 4: ('application/json',)}
WS = re.compile(r'[ \t\r\n]*')
NUMBER = re.compile(r'-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[Ee][+-]?[0-9]+)?')
FIELD = re.compile(r'[^,"\r\n]*')


def require(ok):
    if not ok:
        raise ValueError('E_PROFILE')


def json_nodes(text):
    """Yield preorder events. Read only strings with the library JSON decoder."""
    decoder = json.JSONDecoder()

    def string(pos):
        require(text.startswith('"', pos))
        value, end = decoder.raw_decode(text, pos)
        value.encode('utf-8')  # Reject unpaired surrogate escapes, including in names.
        return value, end

    stack = []
    pos = slot = ordinal = 0
    parent = name = None
    while True:
        pos = WS.match(text, pos).end()
        char = text[pos:pos + 1]
        value = None
        if char in ('{', '['):
            kind = 'object' if char == '{' else 'array'
            stack.append([ordinal, '}' if char == '{' else ']', 0])
            pos += 1
        elif char == '"':
            kind = 'string'
            value, pos = string(pos)
        elif text.startswith(('true', 'false'), pos):
            kind = 'boolean'
            value = 'true' if char == 't' else 'false'
            pos += len(value)
        elif text.startswith('null', pos):
            kind = 'null'
            pos += 4
        else:
            number = NUMBER.match(text, pos)
            require(number)
            kind, value, pos = 'number', number[0], number.end()
        yield parent, slot, name, kind, value
        ordinal += 1
        while stack:
            pos = WS.match(text, pos).end()
            parent, close, slot = stack[-1]
            if text.startswith(close, pos):
                pos += 1
                stack.pop()
                continue
            if slot:
                require(text.startswith(',', pos))
                pos = WS.match(text, pos + 1).end()
            name = None
            if close == '}':
                name, pos = string(pos)
                pos = WS.match(text, pos).end()
                require(text.startswith(':', pos))
                pos += 1
            stack[-1][2] += 1
            break
        else:
            require(WS.match(text, pos).end() == len(text))
            return


def csv_rows(text):
    pos = 0
    while pos < len(text):
        row = []
        while True:
            if text.startswith('"', pos):
                start = pos + 1
                end = text.find('"', start)
                while end >= 0 and text.startswith('""', end):
                    end = text.find('"', end + 2)
                require(end >= 0)
                row.append(text[start:end].replace('""', '"'))
                pos = end + 1
            else:
                field = FIELD.match(text, pos)
                row.append(field[0])
                pos = field.end()
            if not text.startswith(',', pos):
                break
            pos += 1
        if pos < len(text):
            require(text.startswith(('\r\n', '\n'), pos))
            pos += 2 if text[pos] == '\r' else 1
        yield row


def expand(key: int, profile: int, media: str, data: bytes) -> bytes:
    """Return byte-sorted LF-terminated N-Quads, or raise ValueError('E_PROFILE')."""
    require(type(key) is int and 0 < key < 2**64)
    require(type(profile) is int and 0 <= profile <= 4)
    require(isinstance(media, str) and MEDIA.fullmatch(media))
    require(profile == 0 or media in ALLOWED[profile])
    require(isinstance(data, bytes))
    digest = hashlib.sha256(data).hexdigest()
    asset = f'{BASE}a/{key}/{digest}'
    lines = []

    def put(subject, predicate, obj, iri=False):
        if iri:
            term = f'<{obj}>'
        elif type(obj) is int:
            term = f'"{obj}"^^<{INTEGER}>'
        else:
            term = json.dumps(obj, ensure_ascii=False)
        lines.append(f'<{subject}> <{BASE}v#{predicate}> {term} <{asset}/view> .\n'.encode())

    put(asset, 'profile', profile)
    put(asset, 'media', media)
    put(asset, 'sha256', digest)
    put(asset, 'bytes', len(data))
    try:
        text = data.decode('utf-8') if profile else ''
        if profile in (1, 2):
            require(not text.startswith('\ufeff'))
        if profile == 1:
            put(asset, 'root', asset + '/j/0', iri=True)
            for i, (parent, slot, name, kind, value) in enumerate(json_nodes(text)):
                node = f'{asset}/j/{i}'
                put(node, 'kind', kind)
                if parent is not None:
                    put(node, 'parent', f'{asset}/j/{parent}', iri=True)
                    put(node, 'index', slot)
                if name is not None:
                    put(node, 'key', name)
                if value is not None:
                    put(node, 'value', value)
        elif profile == 2:
            rows = columns = 0
            for fields in csv_rows(text):
                if not rows:
                    columns = len(fields)
                require(len(fields) == columns)
                row = f'{asset}/r/{rows}'
                put(row, 'index', rows)
                for j, value in enumerate(fields):
                    cell = f'{row}/c/{j}'
                    put(cell, 'parent', row, iri=True)
                    put(cell, 'index', j)
                    put(cell, 'value', value)
                rows += 1
            put(asset, 'rows', rows)
            put(asset, 'columns', columns)
        elif profile == 4:
            import gpd
            (name,slot,p,digest,pin,s),_=gpd.header(data,key)
            put(asset, 'binds', f'{BASE}a/{slot}/{digest}', iri=True)
            put(asset, 'mapping', BASE+name, iri=True)
            put(asset, 'sourceProfile', int(p))
            put(asset, 'schemaHash', pin)
            put(asset, 'schema', s)
        elif profile == 3:
            count = start = 0
            while start < len(data):
                end = data.find(b'\n', start) + 1 or len(data)
                line = f'{asset}/l/{count}'
                put(line, 'index', count)
                put(line, 'start', start)
                put(line, 'end', end)
                put(line, 'value', data[start:end].decode('utf-8'))
                count += 1
                start = end
            put(asset, 'lines', count)
    except (UnicodeError, json.JSONDecodeError):
        raise ValueError('E_PROFILE') from None
    return b''.join(sorted(lines))


def test():
    folder = Path(__file__).with_name('views')
    cases = json.loads((folder / 'manifest.json').read_bytes())
    for case in cases:
        path = folder / case['file']
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != case['sha256']:
            raise AssertionError(f'{path}: source bytes changed')
        try:
            nq = expand(case['key'], case['profile'], case['media'], data)
        except ValueError as error:
            if case['error'] != str(error):
                raise AssertionError(path) from error
        else:
            if case['error'] or nq != (folder / case['nq']).read_bytes():
                raise AssertionError(path)
            if nq.count(b'\n') != case['quads']:
                raise AssertionError(path)
    print(f'{len(cases)} asset view tests passed')


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--test', action='store_true', required=True)
    parser.parse_args()
    test()
