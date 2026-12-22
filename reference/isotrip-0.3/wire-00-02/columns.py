"""isotrip 0.2 TABLE experiment on bounded CSV fixtures.

python3 columns.py regenerates columns/{*.itp,results.json}. For local fixtures.
The trusted caller verifies normal framing before decode(body). The helper
unwrap() checks the one-record archives and streams in this directory only.
"""
from collections import Counter
from pathlib import Path
import base64, csv, io, itertools, math, re, sys
sys.dont_write_bytecode = True
import zstandard as z
import build as w
import lifting, views

ROOT = Path(__file__).resolve().parent / 'columns'
BYTES, CELLS = 8 << 20, 1 << 18     # fixed lab limits, not protocol constants
ENDS = (b'', b'\n', b'\r\n')
FIXED = re.compile(r'([+-]?)([0-9]+)(?:\.([0-9]+))?')


def need(ok, code='E_TABLE'):
    if not ok:
        raise ValueError(code)


class Reader:
    def __init__(self, data):
        self.data = memoryview(data)
        self.pos = 0

    def take(self, n):
        start = self.pos
        need(0 <= n <= len(self.data)-start, 'E_EOF')
        self.pos += n
        return self.data[start:self.pos]

    def byte(self):
        return self.take(1)[0]

    def u(self):
        value = 0
        for i in range(10):
            b = self.byte()
            need((i < 9 or b == 1) and (not i or b), 'E_VARINT')
            value |= (b & 127) << (7*i)
            if b < 128:
                return value
        raise ValueError('E_VARINT')

    def blob(self):
        return self.take(self.u())

    def text(self):
        try:
            return self.blob().tobytes().decode('utf-8')
        except UnicodeDecodeError:
            raise ValueError('E_UTF8') from None

    def done(self):
        need(self.pos == len(self.data), 'E_TRAILING')


def coefficient(text, scale):
    """Parse exactly in base ten. Never round and never construct unbounded ints."""
    m = FIXED.fullmatch(text)
    need(m)
    sign, whole, fraction = m.groups()
    fraction = fraction or ''
    need(not fraction[scale:].strip('0'))
    digits = (whole + fraction[:scale].ljust(scale, '0')).lstrip('0') or '0'
    need(len(digits) <= 19)
    value = int(digits) * (-1 if sign == '-' else 1)
    need(-2**63 <= value < 2**63)
    return value


def render(value, scale, width):
    digits = str(abs(value)).zfill(width + scale)
    if scale:
        digits = digits[:-scale] + '.' + digits[-scale:]
    return ('-' if value < 0 else '') + digits


def numeric(cells, delta):
    matches = [FIXED.fullmatch(s) for s in cells]
    if not all(matches):
        return None
    scale = max(len(m[3] or '') for m in matches)
    if scale > 18:
        return None
    try:
        vals = [coefficient(s, scale) for s in cells]
    except ValueError:
        return None
    # Width is a minimum, so an unpadded integer column defaults to one.
    widths = [len(m[2]) if m[2].startswith('0') else 1 for m in matches]
    width = min(255, Counter(widths).most_common(1)[0][0])
    extras = [w.u(i) + w.t(s) for i, (s, v) in enumerate(zip(cells, vals))
              if s != render(v, scale, width)]
    tag = 1
    if delta:
        diffs = [x-y for x,y in zip(vals, [0]+vals)]
        if all(-2**63 <= d < 2**63 for d in diffs):
            vals, tag = diffs, 2
    return bytes([tag, scale, width]) + w.us([(v << 1) ^ (v >> 63) for v in vals]) + w.seq(extras)


def field(s, quoted):
    src = s.encode()
    if quoted:
        return b'"' + src.replace(b'"', b'""') + b'"'
    need(not any(x in src for x in b'",\r\n'))
    return src


def matrix(source):
    need(len(source) <= BYTES, 'E_LIMIT')
    try:
        text = source.decode('utf-8')
    except UnicodeDecodeError:
        raise ValueError('E_PROFILE') from None
    need(not text.startswith('\ufeff'), 'E_PROFILE')
    out = []
    for row in views.csv_rows(text):
        need(not out or len(row) == len(out[0]), 'E_PROFILE')
        need((len(out)+1)*len(row) <= CELLS, 'E_LIMIT')
        out.append(row)
    return out


def encode(source, typed=True, delta=False):
    rows = matrix(source)
    n, m = len(rows), len(rows[0]) if rows else 0
    masks = [bytearray((n + 7)//8) for _ in range(m)]
    pos, ends = 0, bytearray()
    for i, row in enumerate(rows):
        for j, value in enumerate(row):
            quoted = source.startswith(b'"', pos)
            masks[j][i//8] |= int(quoted) << (i % 8)
            token = field(value, quoted) + (b',' if j+1 < m else b'')
            need(source.startswith(token, pos), 'E_PROFILE')
            pos += len(token)
        end = 2 if source.startswith(b'\r\n', pos) else int(source.startswith(b'\n', pos))
        need(end or i == n-1, 'E_PROFILE')
        ends.append(end)
        pos += len(ENDS[end])
    need(pos == len(source), 'E_PROFILE')
    body = bytearray(w.u(len(source)) + w.h(source) + w.us([n, m]) + ends)
    for j, cells in enumerate(zip(*rows)):
        num = numeric(cells, delta) if typed else None
        raw = num if num is not None else b'\0' + b''.join(w.t(s) for s in cells)
        body.extend(w.b(bytes(masks[j]) + raw))
    return bytes(body)


def parts(body):
    need(len(body) <= BYTES, 'E_LIMIT')
    r = Reader(body)
    length, digest, n, m = r.u(), r.take(32), r.u(), r.u()
    need((n == 0) == (m == 0))
    need(length <= BYTES and n*m <= CELLS, 'E_LIMIT')
    ends = r.take(n)
    need(all(x in (1,2) or (x == 0 and i+1 == n) for i,x in enumerate(ends)))
    columns = [r.blob() for _ in range(m)]
    r.done()
    return length, digest, n, m, ends, columns


def contest(candidates):
    """Compare complete archives. The lab's budget is 243 column combinations."""
    groups = [parts(body)[-1] for body in candidates]
    size = sum(len(w.b(c)) for c in groups[0])
    header = candidates[0][:len(candidates[0])-size]
    choices = [list(dict.fromkeys(w.b(c) for c in variants)) for variants in zip(*groups)]
    count = math.prod(map(len, choices))
    if count > 243:
        return min(candidates, key=lambda x: len(w.archive(w.record(0x33,x,1,1)))), len(candidates)
    bodies = (header + b''.join(columns) for columns in itertools.product(*choices))
    return min(bodies, key=lambda x: len(w.archive(w.record(0x33,x,1,1)))), count


def optimize(source):
    return contest([encode(source, typed=False),encode(source),encode(source,delta=True)])[0]


def column(raw, n):
    r = Reader(raw)
    flags = r.take((n+7)//8)
    need(not n%8 or not flags[-1] >> (n%8))
    kind = r.byte()
    need(kind in (0, 1, 2))
    if kind == 0:
        texts = [r.text() for _ in range(n)]
        numeric_values = None
    else:
        scale, width = r.byte(), r.byte()
        need(scale <= 18 and width > 0)
        vals = [(u >> 1) ^ -(u & 1) for u in (r.u() for _ in range(n))]
        if kind == 2:
            for i in range(1,n):
                vals[i] += vals[i-1]
                need(-2**63 <= vals[i] < 2**63)
        texts = [render(v, scale, width) for v in vals]
        count, previous = r.u(), -1
        need(count <= n)
        for _ in range(count):
            i, text = r.u(), r.text()
            need(previous < i < n)
            need(text != texts[i] and coefficient(text, scale) == vals[i])
            texts[i] = text
            previous = i
        numeric_values = (scale, vals)
    r.done()
    return flags, texts, numeric_values


def decode(body):
    length, digest, n, m, ends, cols = parts(body)
    data = [column(c, n) for c in cols]
    out = bytearray()
    for i in range(n):
        for j, (flags, texts, _) in enumerate(data):
            if j:
                out.append(44)
            out.extend(field(texts[i], (flags[i//8] >> (i%8)) & 1))
            need(len(out) <= length, 'E_LENGTH')
        out.extend(ENDS[ends[i]])
    need(len(out) == length, 'E_LENGTH')
    need(w.h(out) == digest, 'E_HASH')
    raw = bytes(out)
    check = matrix(raw)
    need(len(check) == n and all(len(row) == m and all(row[j] == data[j][1][i]
                for j in range(m)) for i, row in enumerate(check)), 'E_PROFILE')
    return raw


def unwrap(data):
    """Read the tests' standalone single-TABLE archive or stream, no priors."""
    head = data[:8]
    need(head in (w.A, w.S))
    r = Reader(data)
    r.take(8)
    need(r.byte() == 0x33 and r.u() == 1)
    codec, size, stored = r.byte(), r.u(), r.blob()
    need(size <= BYTES and codec in (0, 1))
    record = data[8:r.pos]
    if head == w.A:
        start = r.pos
        need((r.u(), r.byte(), r.u(), r.u()) == (1, 0x33, 1, len(record)))
        need(r.take(32) == w.h(record), 'E_HASH')
        directory = data[start:r.pos]
        length = r.take(8).tobytes()
        need(int.from_bytes(length, 'little') == len(directory))
        need(r.take(32) == w.h(head+directory+length+b'IEND'), 'E_ROOT')
        need(r.take(4) == b'IEND')
    else:
        chain = w.h(w.h(head)+record)
        need(r.take(32) == chain, 'E_HASH')
        end = r.take(5).tobytes()
        need(end == b'\x7f\0\0\0\0' and r.take(32) == w.h(chain+end), 'E_HASH')
    r.done()
    raw = (z.ZstdDecompressor().decompress(stored, max_output_size=size,
           allow_extra_data=False) if codec else bytes(stored))
    need(len(raw) == size, 'E_LENGTH')
    return decode(raw)


def cases():
    def dump(rows):
        f = io.StringIO(newline='')
        csv.writer(f, lineterminator='\r\n').writerows(rows)
        return f.getvalue().encode()

    public = (ROOT.parent/'data'/'seattle-weather.csv').read_bytes()
    yield 'seattle', public
    yield 'seattle-no-header', public.split(b'\n',1)[1]
    yield 'zero', b''
    yield 'tiny', b'0011,"x"\r\n'
    yield 'station', lifting.sample()
    yield 'numeric', dump((f'{i:08}', str(1_800_000_000+i), f'{i%250}.{i*7%100:02}', str(i%33-16))
                          for i in range(4096))
    yield 'text', dump((w.h(w.u(i)).hex()[:16], w.h(w.u(i+4096)).hex()[:24],
                        w.h(w.u(i+8192)).hex()[0:12]) for i in range(1024))
    # Deterministic high-entropy strings, distinct from the periodic sensors.
    def noisy(i, j):
        return base64.b64encode(w.h(b'csv-noise'+w.us([i,j]))).decode('ascii')

    yield 'entropy', dump(tuple(noisy(i,j) for j in range(4)) for i in range(1024))
    # Deliberately variable spelling, quoting, record endings and embedded CRLF.
    quoted = bytearray()
    for i in range(1024):
        r = w.h(b'quotes'+w.u(i))
        number = ('+' if r[0] & 1 else '') + ('0' * (r[1] % 4)) + str(i%57)
        frac = ('-' if r[2] & 1 else '') + str(i%9) + '.2' + '0' * (r[3]%3)
        text = 'Québec, 48°\r\n"nord"' if r[4] & 1 else '猫, 53°'
        quoted.extend(b','.join((field(number, r[5]&1), field(frac, r[6]&1), field(text, True))))
        if i != 1023:
            quoted.extend(ENDS[1+(r[7]&1)])
    yield 'quoted', bytes(quoted)
    yield 'irregular', ('"0011",+01.20,"a, b",""\n'
                        '11,-0,"a\r\nb","null"\r\n'
                        '"+0011",2.3,"""Été""",\n'
                        '00011,001.00,🦊,NULL').encode()
    yield 'limits', (b'-9223372036854775808,9223372036854775808,1e-5,0.0000000000000000001\n'
                     b'9223372036854775807,-9223372036854775809,+.2,.3\r\n')
    yield 'mixed', dump((str(i%120), f'{i//120:02}', 'Nord, baie' if i%3 else 'Sud, bois',
                         str(w.h(w.u(i))[0]), '0011') for i in range(4096))


def malformed():
    def head(source, n, m):
        return w.u(len(source))+w.h(source)+w.us([n,m])

    # Standalone malformed TABLE bodies inside valid archive containers.
    simple = head(b'1', 1, 1)+b'\0'
    overflow = w.us([2**64 - 2, 2, 0])
    yield 'overflow', head(b'1\n2',2,1)+b'\1\0'+w.b(b'\0\2\0\1'+overflow), 'E_TABLE'
    yield 'dimensions', head(b'', 0, 1), 'E_TABLE'
    yield 'early-end', head(b'1\n2',2,1)+b'\0\0'+w.b(b'\0\0'+w.t('1')+w.t('2')), 'E_TABLE'
    yield 'padding', simple+w.b(b'\x80\0'+w.t('1')), 'E_TABLE'
    yield 'kind', simple+w.b(b'\0\3'), 'E_TABLE'
    yield 'scale', simple+w.b(b'\0\1\x13\1\2\0'), 'E_TABLE'
    yield 'width', simple+w.b(b'\0\1\0\0\2\0'), 'E_TABLE'
    for name, form in [('contradiction','+2'), ('redundant','1'), ('exponent','1e0')]:
        yield name, simple+w.b(b'\0\1\0\1\2\1\0'+w.t(form)), 'E_TABLE'
    yield 'quote', simple+w.b(b'\0\0'+w.t(',')), 'E_TABLE'
    yield 'missing-row', head(b'',1,1)+b'\0'+w.b(b'\0\0'+w.t('')), 'E_PROFILE'
    yield 'digest', simple+w.b(b'\0\0'+w.t('2')), 'E_HASH'
    yield 'length', simple+w.b(b'\0\0'+w.t('22')), 'E_LENGTH'
    yield 'surplus', simple+w.b(b'\0\0'+w.t('1')+b'\0'), 'E_TRAILING'


def randomized(seed=2602, count=500):
    """Cross-check source values with a different CSV reader, excluding blank physical rows."""
    import random
    r = random.Random(seed)
    pool = ['', 'null', 'NULL', '001', '+000111.9990', '-0.0', '-9223372036854775808',
            '9223372036854775807', '1e-5', '½', 'ز', '🐾', '"of""', 'a\nb', 'x\ry', '\x00',
            '1,2', ' 42', 'ten', 'cat', '🐈\r\n"😀"', 'x\0y']
    for _ in range(count):
        n, m = r.randrange(1,16), r.randrange(1,9)
        buf = bytearray()
        for i in range(n):
            cells = []
            for j in range(m):
                v = r.choice(pool) if j%2 else (r.choice(['','+','-']) + '0'*r.randint(0,9)
                    + str(r.randrange(99)) + r.choice(['','.00','.432','']))
                quoted = v == '' or any(x in v for x in ',"\r\n') or r.randrange(2)
                cells.append(field(v, quoted))
            buf.extend(b','.join(cells))
            buf.extend(r.choice([b'\n',b'\r\n']+([b''] if i==n-1 else [])))
        src = bytes(buf)
        for typed, delta in [(False,False), (True,False), (True,True)]:
            assert decode(encode(src, typed, delta)) == src
        assert list(csv.reader(io.StringIO(src.decode(), newline=''), strict=True)) == matrix(src)
    print(count, 'seeded second-parser comparisons and', 3*count, 'additional round trips passed')


def run():
    randomized()
    ROOT.mkdir(exist_ok=True)
    results = {'zstd':list(z.ZSTD_VERSION), 'level':6, 'cases':{}, 'refusals':{}}
    for name, source in cases():
        absolute, plain, delta = encode(source), encode(source, typed=False), encode(source, delta=True)
        def a_zstd(raw):
            return w.archive(w.record(0x33,raw,1,1))
        body, tried = contest([plain, absolute, delta])
        assert decode(delta) == decode(absolute) == decode(plain) == source
        length, _, n, m, _, cols = parts(body)
        typed = {}
        for j, raw in enumerate(cols):
            _, _, nums = column(raw, n)
            if nums is not None:
                scale, coefs = nums
                # Column-only aggregations from the decoded TABLE body. The
                # ordinary ASSET view supplies an independent lexical check.
                import decimal
                expected = sum(decimal.Decimal(row[j]) for row in matrix(source))
                assert expected == decimal.Decimal(sum(coefs)).scaleb(-scale)
                typed[str(j)] = {'scale':scale,'coefficientSum':str(sum(coefs)), 'sliceBytes':len(raw)}
        archive = w.archive(w.record(0x33,body,1,1))
        stream = w.stream(w.record(0x33,body,1,1))
        sourceA = w.archive(w.asset(1,2,'text/csv',source,1))
        sourceS = w.stream(w.asset(1,2,'text/csv',source,1))
        recovered = unwrap(archive)
        assert recovered == unwrap(stream) == source
        view = views.expand(1,2,'text/csv',source)
        assert view == views.expand(1,2,'text/csv',recovered)
        assert view.count(b'\n') == 6 + n*(3*m+1)
        variants = {'assetRaw': len(w.archive(w.asset(1,2,'text/csv',source))),
                    'assetZstd':len(sourceA), 'textColumnsZstd':len(w.archive(w.record(0x33,plain,1,1))),
                    'absoluteColumnsZstd':len(a_zstd(absolute)), 'deltaColumnsZstd':len(a_zstd(delta)),
                    'bestZstdLayoutRaw':len(w.archive(w.record(0x33,body,1))),
                    'bestColumnsZstd':len(archive)}
        results['cases'][name] = {'sourceBytes':length,'rows':n,'columns':m,
            'sourceSha256':w.h(source).hex(), 'graphSha256':w.h(view).hex(), 'quads':view.count(b'\n'),
            'fixedColumns':typed,'archiveBytes':variants,
            'selectedColumnTags':[col[(n+7)//8] for col in cols], 'combinations':tried,
            'streamBytes':{'assetZstd':len(sourceS),'bestColumnsZstd':len(stream)},
            'smallestArchive':min(variants, key=variants.get)}
        (ROOT/(name+'.itp')).write_bytes(archive)
        if name in ('station','irregular','quoted','numeric'):
            # Include explicitly typed test vectors even when the all-text layout wins.
            (ROOT/(name+'-fixed.itp')).write_bytes(w.archive(w.record(0x33,absolute,1)))
        if name in ('station','irregular','quoted'):
            (ROOT/(name+'.csv')).write_bytes(source)
            (ROOT/(name+'-stream.itp')).write_bytes(stream)
        print(f'{name:18} {length:7} B   ASSET zstd {len(sourceA):6}   TABLE text {variants["textColumnsZstd"]:6}   absolute {len(a_zstd(absolute)):6} delta {len(a_zstd(delta)):6}   best {len(archive):6} {results["cases"][name]["selectedColumnTags"]}')
    for label, body, code in malformed():
        wire = w.archive(w.record(0x33,body,1))
        try:
            unwrap(wire)
        except ValueError as e:
            assert str(e) == code, label
        else:
            raise AssertionError(label)
        name = 'bad-'+label+'.itp'
        (ROOT/name).write_bytes(wire)
        results['refusals'][name] = code
    w.save(ROOT/'results.json',results)
    print('TABLE checks passed,',len(results['cases']),'sources,',len(results['refusals']),'expected refusals')


if __name__ == '__main__':
    run()
