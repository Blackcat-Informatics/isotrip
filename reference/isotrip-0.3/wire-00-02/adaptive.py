"""isotrip 0.2 adaptive lab. Run python3 adaptive.py to regenerate and verify.
Exercise existing wire options only. rANS is an isolated comparison, never a tag.
Trusted, generated laboratory inputs only. Python 3.11+, zstandard, Node.js 24+.
"""
import collections
import ctypes
import ctypes.util
import itertools
import json
import subprocess
import sys
from base64 import b64encode
from pathlib import Path

sys.dont_write_bytecode = True
import zstandard as z
import build as b

OUT = Path(__file__).resolve().with_name('adaptive')
N = 4096
STATION = 'https://example.org/station/'
PRED = 'https://example.org/channel/'


def compact(x):
    return json.dumps(x, separators=(',', ':'), ensure_ascii=False).encode()


def generate(case):
    """Ordered S list, P list and subject -> {predicate: [objects]}.

    Objects in the regular profiles are strings. All objects in the community
    profile are IRIs. Same periodic and unique lexical terms as sizes.json.
    """
    subjects = [f'{STATION}{i:05}' for i in range(N)]
    predicates = [PRED+str(j) for j in range(4)]
    graph = {}
    if case in ('community','hubs'):
        # Permute node names. Logical nodes in close proximity are frequently linked.
        order = sorted(subjects, key=lambda s: b.h(s.encode()))
        for i,s in enumerate(order):
            start = i//64*64
            noise = b.h(str(i).encode())
            row = {
                predicates[0]: [order[start+((i+k)%64)] for k in range(1,3+noise[0]%3)],
                predicates[1]: [order[start]],
            }
            if case == 'hubs':
                # All 64 members link to the same eight hub resources per community.
                row[predicates[0]] = order[start:start+8]
                graph[s] = row
                continue
            if noise[1] & 1:
                row[predicates[2]] = [order[(i+64)%N]]
            if noise[2] < 32:
                row[predicates[3]] = [order[int.from_bytes(noise[3:5],'little')%N]]
            graph[s] = row
    else:
        for i,s in enumerate(subjects):
            graph[s] = {p:[str((i//(3+j)+j)%8) if case=='repeated'
                            else b.h(f'{j}.{i}'.encode()).hex()[:32]]
                        for j,p in enumerate(predicates)}
    return subjects,predicates,graph


def bfs(nodes, graph, p):
    """Order subjects by breadth-first traversal of one relation, sorted seeds."""
    seen = set()
    for seed in nodes:
        if seed in seen:
            continue
        queue = collections.deque([seed])
        seen.add(seed)
        while queue:
            s = queue.popleft()
            yield s
            for dest in sorted(graph[s][p]):
                if dest not in seen:
                    queue.append(dest)
                    seen.add(dest)


def variants(xs):
    yield 'pack', b.pack(xs)
    yield 'u', b.vec(xs)
    if all(a <= c for a,c in zip(xs,xs[1:])):
        yield 'gaps', b.gaps(xs)


def cost(r):
    # Record plus its complete D entry including extent U and digest.
    k,key,data = r
    return len(data)+1+len(b.u(key))+len(b.u(len(data)))+32


def choose(kind, key, prefix, vectors, fixed, adaptive):
    """Pick complete records, so a shorter raw vector can still lose after Zstd."""
    if not adaptive:
        coding = {'pack':b.pack,'gaps':b.gaps,'u':b.vec}
        return b.record(kind,prefix+b''.join(coding[m](x) for m,x in zip(fixed,vectors)),key,1), ''
    candidates = []
    for terms in itertools.product(*(variants(xs) for xs in vectors)):
        body = prefix+b''.join(v for _,v in terms)
        for codec in [0,1]:
            rec = b.record(kind,body,key,codec)
            name = ('zstd' if codec else 'raw')+'-'+('/'.join(m for m,_ in terms) or 'dictionary')
            candidates.append((rec,name))
    return min(candidates,key=lambda t:cost(t[0]))


def encode(case,order,data,adaptive=True):
    subjects,ps,graph = data
    if order == 'bfs':
        subjects = list(bfs(subjects,graph,ps[0]))
    elif order == 'shape':
        subjects = sorted(subjects,key=lambda s:tuple(sorted(graph[s])))
    elif order == 'values':
        subjects = sorted(subjects,key=lambda s:tuple(graph[s][p][0] for p in ps))
    elif order == 'cluster':
        subjects = sorted(subjects,key=lambda s:graph[s][ps[1]][0])
    lits = []
    if case not in ('community','hubs'):
        lits = list(dict.fromkeys(graph[s][p][0] for p in ps for s in subjects))
        if order == 'lexical':
            lits.sort()
        elif order == 'reverse':
            lits.reverse()
    terms = []
    iris = subjects+ps
    prev = ''
    for x in iris:
        n = 0
        while n < min(len(prev), len(x)) and prev[n] == x[n]:
            n += 1
        terms.append(b.front(n,x[n:].encode()))
        prev = x
    terms += list(map(b.string,lits))
    ids = {v:j+1 for j,v in enumerate(iris+lits)}
    assert len(ids) == len(terms)
    groups = collections.defaultdict(list)
    for s in subjects:
        groups[tuple(sorted(graph[s]))].append(s)
    records = [choose(16,0,b.seq(terms),[],[],adaptive)]
    for number,(preds,members) in enumerate(groups.items(),start=1):
        records.append(choose(18,number,b.us([0,len(members),len(preds)]),
                              [[ids[x] for x in xs] for xs in (members,preds)],
                              ['gaps','gaps'],adaptive))
        for p in preds:
            rows = [sorted(ids[o] for o in graph[s][p]) for s in members]
            many = any(len(row) > 1 for row in rows)
            fields = [[len(row)-1 for row in rows]] if many else []
            fields.append(list(itertools.chain.from_iterable(rows)))
            records.append(choose(19,ids[p],b.byte(int(many)),fields,['pack']*len(fields),adaptive))
    encoded = b.archive(*(r for r,_ in records))
    return encoded, dict(collections.Counter(label for _,label in records))


def graph_lab(case):
    data = generate(case)
    subjects,ps,graph = data
    expected = []
    for s in subjects:
        for p,objects in graph[s].items():
            for o in objects:
                expected.append([None,b.I(s),b.I(p),b.I(o) if case in ('community','hubs') else b.L(o)])
    # Compare full sets under an independent wire reader. All samples here are ground.
    target = b.h(b'\n'.join(sorted(compact(row) for row in expected))).hex()
    orders = ['natural','shape','cluster','bfs'] if case in ('community','hubs') else ['natural','lexical','reverse','values']
    trials = {'fixed':encode(case,'natural',data,False)}
    for order in orders:
        trials[order] = encode(case,order,data)
    winner = min(orders,key=lambda name:len(trials[name][0]))
    frames = [b64encode(wire).decode() for wire,_ in trials.values()]
    js = """
    import {decode} from './verify.mjs'
    import {readFileSync} from 'node:fs'
    import {createHash} from 'node:crypto'
    import {strict as assert} from 'node:assert'
    const [target,frames]=JSON.parse(readFileSync(0))
    for (const wire of frames) {
      const value=decode(Buffer.from(wire,'base64'))
      assert.equal(value.names,0)
      assert.deepEqual(value.assets,[])
      const rows=value.logical.quads.map(q=>JSON.stringify(q)).sort()
      assert.equal(createHash('sha256').update(rows.join('\\n')).digest('hex'),target)
    }"""
    subprocess.run(['node','--input-type=module','-e',js],input=compact([target,frames]),
                   cwd=OUT.parent,check=True)
    encoded,choices = trials[winner]
    if case != 'unique':
        (OUT/(case+'.itp')).write_bytes(encoded)
    lengths = {name:len(wire) for name,(wire,_) in trials.items()}
    assert len(encoded) <= lengths['natural'] <= lengths['fixed']
    return dict(case=case,quads=len(expected),bytes=lengths,winner=winner,
                selected=len(encoded),histogram=choices,quad_set_sha256=target)


def log_record(i,shift=False):
    """Individual JSON documents, holding messages from 16 stations or unrelated data."""
    h = b.h(str(i).encode())
    if shift:
        return compact({'id':i,'random':[b.h(f'{i}:{j}'.encode()).hex() for j in range(5)]})
    return compact({
        'source':STATION+f'{i%16:05}',
        'observation':{'sequence':i,'site':('north','south','east','west')[i%4],
                       'temperature_c': (100+h[0])/10, 'relative_humidity_pct':40+h[1]%60,
                       'reliability':('uncertain','confirmed')[i%2]},
        'provenance':{'generatedBy':'https://example.org/pipeline/conversion',
                      'license':'https://example.org/rights/field-research',
                      'observer':f'https://example.org/operator/{i%9:03}'}})


def asset_body(source):
    return b.byte(1)+b.t('application/json')+b.b(source)


def trained_content():
    samples = [asset_body(log_record(i)) for i in range(256)]
    dictionary = z.train_dictionary(4096,samples,k=64,d=8,threads=1,level=6,dict_id=123456).as_bytes()
    # 0.2 expects raw content rather than the trained entropy tables.
    try:
        library = ctypes.util.find_library('zstd')
        if not library:
            raise OSError()
        size = ctypes.CDLL(library).ZDICT_getDictHeaderSize
        size.restype=ctypes.c_size_t
        size.argtypes=[ctypes.c_char_p,ctypes.c_size_t]
        cut = size(dictionary,len(dictionary))
    except (OSError,AttributeError):
        # The training output is deterministic for the pinned build.
        known = (OUT/'training-content.bin').read_bytes()
        assert dictionary.endswith(known)
        cut = len(dictionary)-len(known)
    assert 8 < cut < len(dictionary)-8
    raw = dictionary[cut:]
    assert raw[:4] != bytes.fromhex('37a430ec')
    (OUT/'training-content.bin').write_bytes(raw)
    return raw


def priors_lab():
    raw = trained_content()
    package = b.b(raw)+b.seq([])
    digest = b.h(b'ISOT-P1'+package)
    inline = b.record(15,b'\x00'+package)
    external = b.record(15,b'\x01'+digest)
    results = {}
    checks = []
    for shift in (False,True):
        costs = []
        for i in range(256,320):
            source = log_record(i,shift)
            ordinary = min((b.archive(b.asset(1,1,'application/json',source,c)) for c in [0,1]),key=len)
            record = b.asset(1,1,'application/json',source,2,raw)
            encodings = [ordinary,b.archive(inline,record),b.archive(external,record)]
            if not shift and i==256:
                (OUT/'held-out.itp').write_bytes(encodings[2])
                (OUT/'held-out.pkg').write_bytes(package)
            costs.append([len(w) for w in encodings])
            checks.append([b.h(source).hex(),*[b64encode(w).decode() for w in encodings]])
        no,embedded,warm = map(sum,zip(*costs))
        cold = [costs[0][1]]+[x[2] for x in costs[1:]]
        # First strict cumulative saving when a package received inline can be reused by ID.
        savings = list(itertools.accumulate(row[0]-new for row,new in zip(costs,cold)))
        breakeven = next((i+1 for i,gain in enumerate(savings) if gain>0),None)
        results['shifted' if shift else 'matched'] = dict(no_prior=no,inline_every_time=embedded,
            warm=warm,inline_once_then_warm=sum(cold),first_cold_win=breakeven,
            warm_wins=sum(row[2]<row[0] for row in costs),first_unit_bytes=costs[0])
    js = """
    import {decode} from './verify.mjs'
    import {readFileSync} from 'node:fs'
    import {strict as assert} from 'node:assert'
    const [id,pack,cases]=JSON.parse(readFileSync(0))
    const priors=new Map([[id, Buffer.from(pack,'base64')]])
    for (const [hash,...wires] of cases) {
      for (const wire of wires) {
        const value=decode(Buffer.from(wire,'base64'),{priors})
        assert.deepEqual(value.assets,[hash])
        assert.deepEqual(value.assetRows[0].slice(0,3),['1','1','application/json'])
      }
    }"""
    subprocess.run(['node','--input-type=module','-e',js],
                   input=compact([digest.hex(),b64encode(package).decode(),checks]),cwd=OUT.parent,check=True)
    return dict(training=256,test_per_family=64,raw_dictionary=len(raw),package=len(package),
                id=digest.hex(),**results)


# Experimental single-state order-0 range asymmetric numeral systems (rANS).
# This is neither a new codec number nor a proposal to mandate an entropy coder.
BITS = 12
M = 1 << BITS
LOW = 1 << 23


def rans(data):
    counts = collections.Counter(data)
    room = M-len(counts)
    freq = {s:1+counts[s]*room//len(data) for s in sorted(counts)}
    ranking = sorted(freq,key=lambda s: (-(counts[s]*room % len(data)), s))
    for s in ranking[:M-sum(freq.values())]:
        freq[s] += 1
    head = b.u(len(data))+b.u(len(freq))
    offsets = {}
    offset = 0
    for s,f in freq.items():
        head += b.byte(s)+b.u(f)
        offsets[s] = offset
        offset += f
    state = LOW
    tail = bytearray()
    for s in reversed(data):
        f = freq[s]
        while state >= ((LOW>>BITS)<<8)*f:
            tail.append(state&255)
            state >>= 8
        q,r = divmod(state,f)
        state = (q<<BITS)+r+offsets[s]
    return head+state.to_bytes(4,'little')+tail[::-1],len(head)


def unrans(wire):
    data = iter(wire)
    def unsigned():
        total = 0
        for k in range(10):
            part = next(data)
            total |= (part&127)<<(7*k)
            if part < 128:
                return total
        raise ValueError('overflow')
    length,count = unsigned(),unsigned()
    table = []
    for _ in range(count):
        symbol,freq = next(data),unsigned()
        table.extend([(symbol,freq,len(table))]*freq)
    assert len(table) == (M if length else 0)
    state = int.from_bytes(bytes(next(data) for _ in range(4)),'little')
    out = bytearray()
    for _ in range(length):
        low = state & (M-1)
        symbol,freq,offset = table[low]
        out.append(symbol)
        state = freq*(state>>BITS)+low-offset
        while state < LOW:
            state = (state<<8) + next(data)
    assert state==LOW and next(data,None) is None
    return bytes(out)


def rans_lab():
    noise = b''.join(b.h(f'noise{i}'.encode()) for i in range(512))
    cases = {
        'periodic':bytes((i//(3+j)+j)%8 for j in range(4) for i in range(N)),
        'skewed':bytes(0 if x<230 else (x%7)+1 for x in noise),
        'uniform':noise,
        'tiny':b'cat',
    }
    results = {}
    for name,source in cases.items():
        encoded,model = rans(source)
        assert unrans(encoded)==source
        packed = b.pack(source)
        # Same U(count) on the raw, packed and Zstd variants as on the rANS packet.
        overhead = len(b.u(len(source)))
        results[name] = dict(n=len(source),raw=overhead+len(source),zstd=overhead+len(b.Z.compress(source)),
            packed=overhead+len(packed),packed_zstd=overhead+len(b.Z.compress(packed)),
            rans=len(encoded),rans_header=model)
    for source in (b'',b'a'*5000,bytes(range(256)),noise[:1],noise[:129],noise[:3001]):
        assert unrans(rans(source)[0])==source
    return results


def main():
    OUT.mkdir(exist_ok=True)
    graphs = [graph_lab(case) for case in ('repeated','unique','community','hubs')]
    results = dict(zstd=list(z.ZSTD_VERSION),graphs=graphs,priors=priors_lab(),rans=rans_lab())
    b.save(OUT/'results.json',results)
    print('Adaptive: 20 archives checked against the source quad sets, 384 held-out asset checks, 10 rANS round trips.')


if __name__ == '__main__':
    main()
