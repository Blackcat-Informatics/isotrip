"""isotrip 0.2 Compact fixture generator and size experiment.

Run python3 compact.py to regenerate compact/*.itp and both JSON files.
The independent term-level checks are in the accompanying Node reader.
"""
from pathlib import Path
import itertools, json, sys
sys.dont_write_bytecode = True
import zstandard as z
import build as w

DIR = Path(__file__).resolve().parent / 'compact'
H = w.H + b'\x02\0'
CAP = 65536
MANIFEST = []


def wrap(payload):
    """Wrap even deliberately invalid payloads for negative fixtures."""
    prefix = H + w.b(payload)
    return prefix + w.h(prefix)


def put(label, wire, logical=None, error=None):
    path = DIR / (label + '.itp')
    path.write_bytes(wire)
    item = {'file':'compact/'+path.name, 'bytes':len(wire),
            'sha256':w.h(wire).hex(), 'error':error}
    if not error:
        item['expected'] = dict(quads=len(logical['quads']), names=len(logical['names']),
                                assets=[], logical=logical)
    MANIFEST.append(item)


def one(text='cat'):
    terms = [w.iri('urn:s'), w.front(4,b'p'), w.string(text)]
    logical = dict(names=[], quads=[[None,w.I('urn:s'),w.I('urn:p'),w.L(text)]])
    return terms, [], [[0,1,2,3]], logical, f'<urn:s> <urn:p> "{text}" .\n'.encode()


def rdf12():
    terms = [w.blank(7), w.iri('urn:p'), w.iri('urn:g'), w.iri(w.RDF+'reifies'),
             w.iri(w.XSD+'integer'), w.lit(5,'01'), w.integer(1), w.lang('ar',2,'قطة'),
             w.triple(1,2,8), w.triple(3,2,9), w.iri('urn:r'), w.iri('urn:r2')]
    qs = [[0,1,2,6], [0,1,2,7], [3,11,4,10], [3,12,4,10], [3,1,2,8]]
    a,p,g,d,f = w.node(7),w.I('urn:p'),w.I('urn:g'),['D','قطة','ar',2],w.I(w.RDF+'reifies')
    outer = w.T(g,p,w.T(a,p,d))
    logical = dict(names=[a,g], quads=[
        [None,a,p,w.L('01','integer')],[None,a,p,w.L('1','integer')],
        [g,w.I('urn:r'),f,outer],[g,w.I('urn:r2'),f,outer],[g,a,p,d]])
    # No N-Quads size, since the empty named graph would disappear.
    return terms, [1], qs, logical, None


def readings(n, unique=False, start=0):
    ids = range(start,start+n)
    subjects = [f'urn:obs:{i:06}' for i in ids]
    p = 'urn:reading'
    objects = [w.h(f'isotrip/{i}'.encode()).hex()[:32] if unique else
               f'{10+(i%17)}.{(i*3)%10}' for i in ids]
    terms = []
    previous = ''
    for x in subjects+[p]:
        prefix = 0
        while prefix < min(len(previous),len(x)) and x[prefix] == previous[prefix]:
            prefix += 1
        terms.append(w.front(prefix,x[prefix:].encode()) if prefix else w.iri(x))
        previous = x
    oid = {}
    for obj in objects:
        if obj not in oid:
            terms.append(w.string(obj))
            oid[obj] = len(terms)
    qs = [[0,j+1,n+1,oid[obj]] for j,obj in enumerate(objects)]
    logical = dict(names=[],quads=[[None,w.I(s),w.I(p),w.L(o)] for s,o in zip(subjects,objects)])
    text = ''.join(f'<{s}> <{p}> "{o}" .\n' for s,o in zip(subjects,objects)).encode()
    return terms, [], qs, logical, text


def options(column):
    yield ('u', w.vec(column))
    yield ('packed', w.pack(column))
    if all(a<=b for a,b in zip(column,column[1:])):
        yield ('gaps', w.gaps(column))


def variants(terms, graphs, rows):
    base = w.seq(terms)+w.ids(graphs)+w.u(len(rows))
    yield 'rows', base + b''.join(w.us(row) for row in rows)
    cols = [[row[j] for row in rows] for j in range(4)]
    for group in itertools.product(*(options(c) for c in cols)):
        yield '/'.join(name for name,_ in group), base+b''.join(encoded for _,encoded in group)


def encode(selector, body):
    if selector >= 2:
        packed = w.Z.compress(body)
        assert z.ZstdDecompressor().decompress(packed,allow_extra_data=False) == body
        return w.byte(selector)+w.u(len(body))+packed
    return w.byte(selector)+body


def measure(label, data, extra_vectors=False):
    terms, names, qs, logical, nq = data
    compact, stream = {}, []
    for vector_name,raw in variants(terms,names,qs):
        for codec in (0,1):
            rows = vector_name == 'rows'
            selector = (0 if rows else 1) + 2*codec
            if len(raw) <= CAP:
                payload = encode(selector,raw)
                if len(payload) <= CAP:
                    wire = wrap(payload)
                    if selector not in compact or len(wire)<len(compact[selector][0]):
                        compact[selector] = (wire,vector_name)
            if not rows:
                swire = w.stream(w.reset(), w.record(0x21,raw,codec=codec))
                stream.append((swire,vector_name,codec))
    baseline = w.batch(terms,names,qs)
    # The discarded 0.1 paper's uncompressed packed single-BATCH hypothesis.
    bare = w.S + baseline[2]
    hypothesis = bare+w.h(bare)
    if not terms and not names and not qs:
        compact[None] = (wrap(b''), 'empty')
        stream.append((w.stream(), 'empty',0))
    s,opts,codec = min(stream,key=lambda x:len(x[0]))
    selected = min(compact,key=lambda sel:len(compact[sel][0]))
    wire,vec = compact[selected]
    put(label,wire,logical)
    if extra_vectors:
        for sel,(buf,_) in compact.items():
            if sel != selected:
                put(f'{label}-tag-{sel}',buf,logical)
    fixed_stream = w.stream(w.reset(),baseline) if terms or names or qs else w.stream()
    result = dict(quads=len(qs),names=len(logical['names']),
                  nq=None if nq is None else len(nq),
                  nqZstd6=None if nq is None else len(w.Z.compress(nq)),
                  packedStream=len(fixed_stream),optimizedStream=len(s),
                  streamVectors=opts, streamCodec=codec,
                  proposedPackedSingleBatch=len(hypothesis),
                  compactBySelector={str(k):len(v[0]) for k,v in compact.items() if k is not None},
                  compact=len(wire),selector=selected,vectors=vec)
    if label=='one':
        assert len(fixed_stream)==150 and len(hypothesis)==76 and len(wire)==65
    if extra_vectors or label.endswith('-1024'):
        put(label+'-optimized-stream',s,logical)
    return result


def read_b(buf,pos):
    n = 0
    for i in range(10):
        b = buf[pos]
        pos += 1
        n |= (b & 127) << (7*i)
        if b < 128:
            assert pos+n <= len(buf)
            return buf[pos:pos+n], pos+n
    raise ValueError('unterminated length')


def grouped(count,unique):
    # Separate independent units, each with its own dictionary and blank scope.
    rows = [next(variants(*readings(1,unique,i)[:3]))[1] for i in range(count)]
    compact = [wrap(b'\0'+r) for r in rows]
    together = b''.join(compact)
    zjoined = w.Z.compress(together)
    assert z.ZstdDecompressor().decompress(zjoined) == together
    # Experimental aggregate, with a single external commitment instead of
    # distinct commitments per unit. No such representation in 0.2.
    framed = b''.join(w.b(x) for x in rows)
    prefix = b'LAB0'+w.u(count) + w.b(w.Z.compress(framed))
    blob = prefix+w.h(prefix)
    assert blob[-32:] == w.h(blob[:-32]) and blob.startswith(b'LAB0'+w.u(count))
    compressed,pos = read_b(blob,4+len(w.u(count)))
    assert pos == len(blob)-32
    unframed = z.ZstdDecompressor().decompress(compressed)
    pos = 0
    for original in compact:
        row,pos = read_b(unframed,pos)
        assert wrap(b'\0'+row) == original
    assert pos == len(unframed)
    return dict(count=count,independentCompact=len(together),outerZstdCompact=len(zjoined),
                singleCommitLab=len(blob),boundariesRecovered=count)


def edges():
    # Exact 64 KiB payload. One byte larger with an equally valid digest fails.
    raw = next(variants(*one('')[:3]))[1]
    n = CAP-1-len(raw)-2  # U(n) replaces the one-byte U(0)
    data = one('z'*n)
    raw = next(variants(*data[:3]))[1]
    assert len(raw)+1 == CAP
    put('limit-payload',wrap(encode(0,raw)),data[3])
    data = one('z'*(n+1))
    raw = next(variants(*data[:3]))[1]
    assert len(raw) == CAP
    put('limit-body',wrap(encode(2,raw)),data[3])
    put('bad-payload-limit',wrap(encode(0,raw)),error='E_LIMIT')
    data = one('z'*(n+2))
    raw = next(variants(*data[:3]))[1]
    put('bad-body-limit',wrap(encode(2,raw)),error='E_LIMIT')
    raw = next(variants(*one()[:3]))[1]
    ok = wrap(b'\0'+raw)
    put('bad-digest',ok[:-1]+w.byte(ok[-1]^1),error='E_HASH')
    put('bad-short',ok[:-1],error='E_EOF')
    put('bad-trailing',ok+b'\0',error='E_TRAILING')
    put('bad-selector',wrap(b'\4'+raw),error='E_CODEC')
    put('bad-frame',wrap(b'\2'+w.u(len(raw))+w.Z.compress(raw)*2),error='E_CODEC')
    put('bad-raw-length',wrap(b'\2'+w.u(len(raw)+1)+w.Z.compress(raw)),error='E_LENGTH')
    put('bad-row-id',wrap(b'\0'+raw[:-1]+b'\4'),error='E_REF')
    put('bad-row-role',wrap(b'\0'+raw[:-2]+b'\3\3'),error='E_TERM')
    put('bad-row-overrun',wrap(b'\0'+raw+b'\0'),error='E_TRAILING')
    put('bad-empty-body',wrap(b'\0'),error='E_EOF')
    put('bad-nonminimal',wrap(b'\0\x80\0\0\0'),error='E_VARINT')


def run():
    MANIFEST.clear()
    DIR.mkdir(exist_ok=True)
    cases = dict(empty=([],[],[],dict(names=[],quads=[]),b''), one=one(), rdf12=rdf12())
    counts = (1,4,16,64,256,1024)
    for name,unique in [('short',False),('unique',True)]:
        for n in counts:
            cases[f'{name}-{n}'] = readings(n,unique)
    out = dict(zstd=list(z.ZSTD_VERSION),level=6,cases={},aggregateLab={})
    for name,data in cases.items():
        row = measure(name,data,name in ('one','rdf12'))
        out['cases'][name] = row
        print(f'{name:14}',*(row[k] for k in ['nq','nqZstd6','packedStream','optimizedStream',
                        'proposedPackedSingleBatch','compact','selector']))
    for name,unique in [('short',False),('unique',True)]:
        out['aggregateLab'][name] = [grouped(n,unique) for n in counts]
        print(name,out['aggregateLab'][name][-1])
    edges()
    (DIR/'manifest.json').write_text(json.dumps(MANIFEST,ensure_ascii=False,separators=(',',':'))+'\n')
    w.save(DIR/'results.json',out)
    print(len(MANIFEST),'compact lab fixtures including',sum(x['error'] is not None for x in MANIFEST),'refusals')


if __name__ == '__main__':
    run()
