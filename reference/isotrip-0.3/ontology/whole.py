"""Full GMEOW Logic graph trial, using the pinned full.json prepared by extract.py.
Run python3 whole.py. Python writes wire 00 02, Node independently reads each
candidate. Only the bounded local fixtures are admitted by this lab.
"""
from pathlib import Path
from collections import defaultdict, Counter
from itertools import product
import json, sys, os, base64, re
sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent
sys.path.insert(0,str(ROOT.parent/'wire-00-02'))
import build as w, bridge

def normalize(t):
    if isinstance(t,str): return ('I',t)
    if t[0]=='T': return ('T',*(normalize(y) for y in t[1:]))
    return tuple(t)

def freeze(t):
    return tuple(map(freeze,t)) if isinstance(t,list) else t

def digest(raw): return w.h(raw).hex()

def verify(wire, expected, source=None):
    result=bridge.decode(wire)
    data=result['logical']
    assert data['names']==[] and len(data['quads'])==len(expected)
    actual=set()
    for g,s,p,o in data['quads']:
        assert g is None
        actual.add((freeze(s),freeze(p),freeze(o)))
    assert actual==expected
    if source is None:
        assert result['assetRows']==[] and result['assets']==[]
    else:
        assert result['assets']==[digest(source)] and len(result['assetRows'])==1
        k,p,m,b=result['assetRows'][0]
        assert (k,p,m)==('1','0','text/turtle') and base64.b64decode(b,validate=True)==source

def dictionary(triples,ordering):
    terms={}
    def gather(t):
        if t in terms:return
        kind=t[0]
        if kind=='T':
            for sub in t[1:]:gather(sub)
        if kind=='L' and t[2]!=w.XSD+'string':gather(('I',t[2]))
        terms[t]=None
    for row in triples:
        for t in row:gather(t)
    iris=sorted(t for t in terms if t[0]=='I')
    blanks=sorted((t for t in terms if t[0]=='B'),key=lambda t:int(t[1]))
    literals=[t for t in terms if t[0] in ('L','D')]
    if ordering=='lexical':
        literals.sort(key=lambda t:(t[0],t[2],t[1]))
    elif ordering=='column':
        # Put recurring predicates first, then remaining IRIs in lexical order.
        predicates={p for _,p,_ in triples}
        iris.sort(key=lambda t:t not in predicates)
        refs={t:i for i,t in enumerate(iris+blanks)}
        visits={}
        for s,p,o in sorted(triples,key=lambda q:(refs[q[1]],refs[q[0]])):
            visits.setdefault(o,len(visits))
        literals.sort(key=lambda t:visits.get(t,len(visits)))
    else:assert ordering=='encounter'
    order=iris+blanks+literals+[t for t in terms if t[0]=='T']
    index={}; entries=[]; last=b''
    for t in order:
        k=t[0]
        if k=='I':
            data=t[1].encode()
            n=len(os.path.commonprefix([last,data]))
            code=min([w.iri(t[1]),w.front(n,data[n:])],key=len)
            last=data
        elif k=='B': code=w.blank(int(t[1]))
        elif k=='T': code=w.triple(*(index[sub] for sub in t[1:]))
        elif k=='D':code=w.lang(t[2],t[3],t[1])
        elif k=='L':
            v,d=t[1:]
            if d==w.XSD+'string':code=w.string(v)
            elif d==w.XSD+'integer' and re.fullmatch(r'0|-?[1-9][0-9]*',v) and -(1<<63)<=int(v)<1<<63:
                code=w.integer(int(v))
            else:code=w.lit(index[('I',d)],v)
        else:raise ValueError(k)
        entries.append(code);index[t]=len(entries)
    assert len(index)==len(terms)
    return w.seq(entries),index

def cost(r):
    kind,key,raw=r
    return len(raw)+1+len(w.u(key))+len(w.u(len(raw)))+32

def best(k,key,bodies):
    # At fixed grouping, each choice changes just the record and its directory entry.
    return min((w.record(k,body,key,codec) for body in bodies for codec in [0,1]),key=cost)

def vec(values):
    yield w.vec(values)
    yield w.pack(values)
    if all(x<=y for x,y in zip(values,values[1:])):yield w.gaps(values)

def chunks(by_subject,layout):
    groups=defaultdict(list)
    for s,cols in sorted(by_subject.items()):
        if layout=='predicate':
            for p in cols:groups[(p,)].append(s)
        elif layout=='signature':groups[tuple(sorted(cols))].append(s)
        else:raise ValueError(layout)
    for n,(ps,ss) in enumerate(sorted(groups.items()),1):
        ps=list(ps)
        prefix=w.us([0,len(ss),len(ps)])
        yield best(0x12,n,(prefix+a+b for a,b in product(vec(ss),vec(ps))))
        for p in ps:
            rows=[sorted(by_subject[s][p]) for s in ss]
            extra=[len(r)-1 for r in rows]
            values=[x for row in rows for x in row]
            if any(extra):
                bodies=(b'\1'+a+b for a,b in product(vec(extra),vec(values)))
            else:
                bodies=(b'\0'+a for a in vec(values))
            yield best(0x13,p,bodies)

def sizes(records,wire):
    pieces={name:sum(len(r[2]) for r in records if r[0]==tag) for name,tag in
            [('dictionary',16),('groups',18),('columns',19),('asset',48)]}
    metadata=len(wire)-sum(pieces.values())
    assert len(wire)==8+44+len(w.u(len(records)))+sum(map(cost,records))
    return dict(bytes=len(wire),records=len(records),groups=sum(r[0]==18 for r in records),
                recordBytes=pieces,headerDirectoryTrailerBytes=metadata,sha256=digest(wire))

def run():
    raw=(ROOT/'module.ttl').read_bytes()
    frozen=(ROOT/'full.json').read_bytes()
    graph=[tuple(map(normalize,row)) for row in json.loads(frozen)]
    truth=set(graph)
    assert len(truth)==len(graph)==25171 and sum(o[0]=='T' for s,p,o in graph)==221
    result=dict(moduleBytes=len(raw),moduleSHA256=digest(raw),fullJsonSHA256=digest(frozen),
      triples=len(truth),tripleTermObjects=221,subjects=len({s for s,_,_ in graph}),
      predicates=len({p for _,p,_ in graph}),zstdVersion=list(w.z.ZSTD_VERSION),level=6,
      moduleZstd6Bytes=len(w.Z.compress(raw)),candidates=[])
    winner=None
    for ordering in ('encounter','lexical','column'):
        d,ids=dictionary(graph,ordering)
        result['termCounts']=dict(sorted(Counter(t[0] for t in ids).items()))
        table=defaultdict(lambda:defaultdict(list))
        for s,p,o in graph:table[ids[s]][ids[p]].append(ids[o])
        for layout in ('predicate','signature'):
            records=[best(16,0,[d]),*chunks(table,layout)]
            wire=w.archive(*records)
            verify(wire,truth)
            stats=dict(order=ordering,layout=layout,verified=True,**sizes(records,wire))
            result['candidates'].append(stats)
            print(ordering,layout,len(wire),flush=True)
            if winner is None or len(wire)<len(winner[0]):winner=(wire,records,stats)
    wire,records,stats=winner
    result['selected']=stats
    asset=w.asset(1,0,'text/turtle',raw,codec=1)
    only=w.archive(asset)
    verify(only,set(),raw)
    both=w.archive(*records,asset)
    verify(both,truth,raw)
    result['sourceOnly']=dict(verified=True,**sizes([asset],only))
    result['graphAndSource']=dict(verified=True,**sizes(records+[asset],both))
    result['sourceOnly']['explicitTriples']=0
    result['graphAndSource']['explicitTriples']=len(truth)
    (ROOT/'whole.itp').write_bytes(wire)
    w.save(ROOT/'whole-results.json',result)
    print('Node checked six explicit graphs, one opaque source and the combined unit.',flush=True)
    print(result['moduleBytes'],result['moduleZstd6Bytes'],len(wire),len(only),len(both))
if __name__=='__main__':run()
