"""isotrip 0.2 subject bucket experiment. Run python3 neighbourhood.py.
Trusted test corpus only. The Python parser handles only the emitted wire subset.
"""
import collections
import json
import statistics
import struct
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

sys.dont_write_bytecode = True
import zstandard as z
import build as b

OUT = Path(__file__).resolve().with_name('neighbourhood')
N = 8192
EMPTY = ('I','urn:empty')
AUDIT = ('I','urn:audit')
NETWORK = ('B',9)
PAGE = 0x14


def key(s,count):
    assert s[0] == 'I'
    return 1+int.from_bytes(sha256(s[1].encode()).digest()[:8],'big')%count


def corpus():
    nodes = [('I',f'https://example.org/monitor/{i:05}') for i in range(N)]
    labels = [( 'I','urn:'+s) for s in ('kind','label','neighbour','temp','observer','review')]
    for i,s in enumerate(nodes):
        noise = sha256(str(i).encode()).digest()
        yield None,s,labels[0],('I','urn:monitor')
        yield None,s,labels[1],('L',f'North {i:05}')
        yield None,s,labels[3],('L',f'{noise[0]//10}.{noise[0]%10}')
        for j in range(1,2+noise[1]%3):
            # Point to nearby nodes and a deterministic nonlocal one.
            yield NETWORK,s,labels[2],nodes[(i+j if j<3 else i+200+noise[2])%N]
        yield AUDIT,s,labels[4],NETWORK
        if noise[3] < 64:
            yield AUDIT,s,labels[5],('L','inspect')


def local(rows,empty):
    terms = set(empty)
    for q in rows:
        terms.update(q)
    terms.discard(None)
    order = sorted(terms)
    table = {term:i for i,term in enumerate(order,1)}
    table[None] = 0
    prev = b''
    encoded = []
    for tag,value in order:
        if tag == 'I':
            v = value.encode()
            keep = 0
            while keep<min(len(v),len(prev)) and v[keep]==prev[keep]:
                keep += 1
            encoded.append(b.front(keep,v[keep:]))
            prev = v
        elif tag == 'B':
            encoded.append(b.blank(value))
        else:
            encoded.append(b.string(value))
    return b.seq(encoded),b.ids([table[x] for x in empty]),[tuple(table[x] for x in q) for q in rows]


def record(kind,body,number=0):
    return min((b.record(kind,body,number,c) for c in (0,1)),key=lambda r:len(r[2]))


def packed(rows):
    dictionary,declared,quads = local(rows,[EMPTY])
    out = [record(16,dictionary),record(17,declared)]
    facts = collections.defaultdict(lambda:collections.defaultdict(list))
    for g,s,p,o in quads:
        facts[g,s][p].append(o)
    groups = collections.defaultdict(list)
    for (g,s),fields in facts.items():
        groups[g,tuple(sorted(fields))].append(s)
    # One exact range strategy for a validated GROUP archive: fetch dictionary,
    # declarations, every group header and the columns of groups containing S.
    selected = collections.Counter()
    for i,((g,preds),members) in enumerate(groups.items(),1):
        ss = sorted(members)
        out.append(record(18,b.us([g,len(ss),len(preds)])+b.gaps(ss)+b.gaps(list(preds)),i))
        group_cost = 0
        for p in preds:
            os = [sorted(facts[g,s][p]) for s in ss]
            extras = [len(r)-1 for r in os]
            prefix = b'\1'+b.pack(extras) if any(extras) else b'\0'
            out.append(record(19,prefix+b.pack([o for r in os for o in r]),p))
            group_cost += len(out[-1][2])
        for subject in ss:
            selected[subject] += group_cost
    wire=b.archive(*out)
    common = len(wire)-sum(len(r[2]) for r in out if r[0]==19)
    assert len(selected)==N
    prices = sorted(common+cost for cost in selected.values())
    return wire,dict(common_bytes=common,median_cold=statistics.median(prices),
                     p95_cold=prices[(len(prices)*95+99)//100-1])


def page(i,rows):
    terms,names,ids = local(rows,[EMPTY] if i==1 else [])
    vectors = b''.join(b.pack([q[j] for q in ids]) for j in range(4))
    return record(PAGE,terms+names+b.u(len(ids))+vectors,i)


def pages(rows,count):
    groups = [[] for i in range(count)]
    for q in rows:
        groups[key(q[1],count)-1].append(q)
    return b.archive(*(page(i,part) for i,part in enumerate(groups,1)))


class Cursor:
    def __init__(self,data):
        self.data=data
        self.at=0
    def take(self,n):
        answer = self.data[self.at:self.at+n]
        assert len(answer) == n
        self.at += n
        return answer
    def byte(self):
        return self.take(1)[0]
    def u(self):
        start=self.at
        v=0
        for shift in range(0,70,7):
            unit=self.byte()
            v |= (unit&127)<<shift
            if unit<128:
                assert v<2**64 and self.data[start:self.at]==b.u(v)
                return v
        raise ValueError('varint')
    def blob(self):
        return self.take(self.u())
    def end(self):
        assert self.at==len(self.data)
    def vector(self,n):
        assert self.byte()==1
        base,width=self.u(),self.byte()
        assert width<=64
        acc=bits=0
        values=[]
        for _ in range(n):
            while bits<width:
                acc |= self.byte()<<bits
                bits+=8
            values.append(base+(acc & ((1<<width)-1)))
            acc >>= width
            bits-=width
        assert acc==0
        return values


def directory(get,total,expected_root):
    header=get(0,8)
    tail=get(total-44,44)
    assert header==b'ISOT\x00\x02\x00\x00' and tail[-4:]==b'IEND'
    length=struct.unpack('<Q',tail[:8])[0]
    assert length<=total-52
    start=total-44-length
    d=get(start,length)
    assert sha256(header+d+tail[:8]+tail[-4:]).digest()==tail[8:40]==expected_root
    c=Cursor(d)
    rows=[]
    pos=8
    for i in range(1,1+c.u()):
        assert c.byte()==PAGE and c.u()==i
        size=c.u()
        assert 0<size<=start-pos
        rows.append((pos,size,c.take(32)))
        pos+=size
    assert rows and pos==start
    c.end()
    return rows


def read_page(get,index,i):
    start,size,digest=index[i-1]
    wire=get(start,size)
    assert sha256(wire).digest()==digest
    r=Cursor(wire)
    assert r.byte()==PAGE and r.u()==i
    codec,n,stored=r.byte(),r.u(),r.blob()
    r.end()
    assert codec in (0,1)
    if codec:
        assert z.frame_content_size(stored)==n
        stored=z.ZstdDecompressor().decompress(stored,allow_extra_data=False)
    assert len(stored)==n
    c=Cursor(stored)
    table=[None]
    prev=b''
    for _ in range(c.u()):
        tag=c.byte()
        if tag==5:
            k=c.u()
            assert k<=len(prev)
            prev=prev[:k]+c.blob()
            table.append(('I',prev.decode()))
        elif tag==1:
            x=c.u()
            assert x!=0
            table.append(('B',x))
        else:
            assert tag==7
            table.append(('L',c.blob().decode()))
    names={table[c.u()] for _ in range(c.u())}
    assert all(x and x[0] in ('I','B') for x in names)
    n=c.u()
    fields=[c.vector(n) for _ in range(4)]
    c.end()
    result=[]
    for ids in zip(*fields):
        g,s,p,o=q=tuple(table[k] for k in ids)
        assert p[0]=='I' and o is not None and (g is None or g[0] in ('I','B'))
        if key(s,len(index))!=i:
            raise ValueError('E_PAGE')
        if g is not None:
            names.add(g)
        result.append(q)
    return names,result


def compare(wire,truth):
    root=wire[-36:-4]
    # The range adapter counts actual disjoint wire octets. F is known.
    read=[]
    def get(start,size):
        assert 0<=start<=start+size<=len(wire)
        read.append((start,size))
        return wire[start:start+size]
    index=directory(get,len(wire),root)
    overhead=sum(size for _,size in read)
    assert len(read)==3
    names=set()
    mapping=collections.defaultdict(set)
    for i in range(1,len(index)+1):
        gs,qs=read_page(get,index,i)
        names.update(gs)
        for q in qs:
            mapping[q[1]].add(q)
    assert names=={AUDIT,NETWORK,EMPTY} and mapping==truth
    assert sum(size for _,size in read)==len(wire)
    cold=[overhead+index[key(s,len(index))-1][1] for s in truth]
    subject=('I','https://example.org/monitor/00042')
    read.clear()
    idx=directory(get,len(wire),root)
    selected=key(subject,len(idx))
    _,part=read_page(get,idx,selected)
    assert {q for q in part if q[1]==subject}==truth[subject] and len(read)==4
    return dict(pages=len(index),archive=len(wire),header_directory_trailer=overhead,
                median_cold=statistics.median(cold),p95_cold=sorted(cold)[(len(cold)*95+99)//100-1],
                median_cached=statistics.median(cold)-overhead,
                example_page=selected,example_ranges=read,example_cold=sum(size for _,size in read),
                example_quads=len(truth[subject]))


def packed_check(rows,wire):
    def term(t):
        if t is None: return None
        return b.L(t[1]) if t[0]=='L' else b.node(t[1]) if t[0]=='B' else b.I(t[1])
    expected=sorted(json.dumps(list(map(term,q)),separators=(',',':')).encode() for q in rows)
    digest=b.h(b'\n'.join(expected)).hex()
    command="""
      import {decode} from './verify.mjs'
      import {readFileSync} from 'node:fs'
      import {createHash} from 'node:crypto'
      import {strict as assert} from 'node:assert'
      const result=decode(readFileSync(0))
      assert.equal(result.names,3)
      assert(result.logical.names.some(g=>g[1]==='urn:empty'))
      const rows=result.logical.quads.map(q=>JSON.stringify(q)).sort()
      assert.equal(createHash('sha256').update(rows.join('\\n')).digest('hex'),process.argv[1])
    """
    subprocess.run(['node','--input-type=module','-e',command,digest],input=wire,cwd=OUT.parent,check=True)
    return digest


def main():
    OUT.mkdir(exist_ok=True)
    rows=list(corpus())
    truth=collections.defaultdict(set)
    for q in rows:
        truth[q[1]].add(q)
    assert sum(map(len,truth.values()))==len(rows)
    ordinary,strategy=packed(rows)
    target=packed_check(rows,ordinary)
    results=dict(subjects=N,quads=len(rows),named_graphs=3,empty_graphs=1,
                 packed_archive=len(ordinary),packed_strategy=strategy,quad_set_sha256=target,tests=[])
    for n in (1,4,16,64,256):
        wire=pages(rows,n)
        summary=compare(wire,truth)
        results['tests'].append(summary)
        if n==64:
            (OUT/'field.itp').write_bytes(wire)
    one=[rows[0]]
    right=key(one[0][1],2)
    for ok in [True,False]:
        target=right if ok else 3-right
        wire=b.archive(*(page(i,one if i==target else []) for i in (1,2)))
        (OUT/('sparse.itp' if ok else 'misplaced.itp')).write_bytes(wire)
        get=lambda start,n:wire[start:start+n]
        idx=directory(get,len(wire),wire[-36:-4])
        try:
            recovered=[q for i in (1,2) for q in read_page(get,idx,i)[1]]
            assert ok and recovered==one
        except ValueError as error:
            assert not ok and str(error)=='E_PAGE'
    b.save(OUT/'results.json',results)
    print('Validated five PAGE archives, sparse buckets, a misplaced row and the packed reference.')


if __name__=='__main__':
    main()
