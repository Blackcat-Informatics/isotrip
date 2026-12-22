"""Full GMEOW Logic predicate-1 trial. Run python3 engine.py beside full.json.

The parser here accepts the trusted fixture subset only, including small named-graph controls.
It is independent of the full Node verification performed via whole.verify.
"""
from collections import Counter, defaultdict
import json
import struct
import sys
sys.dont_write_bytecode = True
import whole
from whole import ROOT, w, digest, normalize
from neighbourhood import Cursor

LOGIC='https://blackcatinformatics.ca/logic/'
SUB=LOGIC+'subClassOf'
FAIL=LOGIC+'LogicConformanceFailure'
CATEGORY=LOGIC+'Category'
TYPE=w.RDF+'type'
HEAD=LOGIC+'head'
BODY=LOGIC+'body'
REIFIES=w.RDF+'reifies'
ENTRY=LOGIC+'entryLabel'


def encode(graph):
    # Keep the same ID assignments and vector selection as the encounter-order
    # predicate archive in whole.py. Split its dictionary at the first non-IRI.
    original,index=whole.dictionary(graph,'encounter')
    n=sum(t[0]=='I' for t in index)
    assert all((t[0]=='I')==(i<=n) for t,i in index.items())
    c=Cursor(original)
    assert c.u()==len(index)
    start=c.at
    for _ in range(n):
        tag=c.byte()
        assert tag in (0,5)
        if tag==5:
            c.u()
        c.blob()
    iris=w.u(n)+original[start:c.at]
    other=w.u(len(index)-n)+original[c.at:]
    table=defaultdict(lambda:defaultdict(list))
    for s,p,o in graph:
        table[index[s]][index[p]].append(index[o])
    records=[whole.best(16,0,[iris]),whole.best(16,0,[other]),*whole.chunks(table,'predicate')]
    wire=w.archive(*records)
    return wire,whole.sizes(records,wire),index


def vector(c,n):
    tag=c.byte()
    if tag==1:
        c.at-=1
        return c.vector(n)
    assert tag in (0,2)
    value=0
    out=[]
    for _ in range(n):
        value=(value if tag==2 else 0)+c.u()
        out.append(value)
    return out


class Archive:
    """Read selected extents. The large fixture only uses the default graph."""
    def __init__(self,wire,pin):
        self.wire=wire
        self.reads=[]
        header=self.get(0,8)
        tail=self.get(len(wire)-44,44)
        size,=struct.unpack('<Q',tail[:8])
        start=len(wire)-44-size
        directory=self.get(start,size)
        assert header==w.A and tail[-4:]==b'IEND'
        assert pin==tail[8:40]==w.h(header+directory+tail[:8]+tail[-4:])
        c=Cursor(directory)
        self.index=[]
        offset=8
        for _ in range(c.u()):
            k,key,length=c.byte(),c.u(),c.u()
            self.index.append((k,key,offset,length,c.take(32)))
            offset+=length
        c.end()
        assert offset==start
        assert self.index[0][:2]==self.index[1][:2]==(16,0)
        self.columns=defaultdict(list)
        self.graphs=set()
        first=2
        while first<len(self.index) and self.index[first][:2]==(17,0):
            names=self.read(first)
            self.graphs.update(names.u() for _ in range(names.u()))
            names.end()
            first+=1
        assert (len(self.index)-first)%2==0
        for i in range(first,len(self.index),2):
            assert self.index[i][:2]==(18,(i-first)//2+1)
            tag,p=self.index[i+1][:2]
            assert tag==19
            self.columns[p].append(i)
        c=self.read(0)
        self.terms=[None]
        prev=b''
        for _ in range(c.u()):
            tag=c.byte()
            assert tag in (0,5)
            prefix=c.u() if tag==5 else 0
            assert prefix<=len(prev)
            prev=prev[:prefix]+c.blob()
            self.terms.append(('I',prev.decode()))
        c.end()
        self.iris={t[1]:i for i,t in enumerate(self.terms) if i}
        self.n=len(self.iris)
        if self.n!=len(self.terms)-1:
            raise ValueError('E_LAYOUT')
        assert all(0<p<=self.n for p in self.columns)
        self.triples={}

    def get(self,start,size):
        assert 0<=start<start+size<=len(self.wire)
        self.reads.append((start,size))
        return self.wire[start:start+size]

    def read(self,i):
        k,key,pos,size,expected=self.index[i]
        data=self.get(pos,size)
        assert w.h(data)==expected
        c=Cursor(data)
        assert (c.byte(),c.u())==(k,key)
        codec,total,body=c.byte(),c.u(),c.blob()
        c.end()
        assert codec in (0,1)
        if codec:
            body=w.z.ZstdDecompressor().decompress(body,allow_extra_data=False)
        assert len(body)==total
        return Cursor(body)

    def non_iris(self):
        assert len(self.terms)==self.n+1
        c=self.read(1)
        for _ in range(c.u()):
            tag=c.byte()
            if tag==1:
                t=('B',str(c.u()))
            elif tag==2:
                dt=c.u()
                assert 0<dt<=self.n
                t=('L',c.blob().decode(),self.terms[dt][1])
            elif tag==3:
                lang,flag=c.blob().decode(),c.byte()
                t=('D',c.blob().decode(),lang,flag)
            elif tag==4:
                refs=c.u(),c.u(),c.u()
                assert all(0<i<len(self.terms) for i in refs)
                self.triples[len(self.terms)]=refs
                t=('T',*(self.terms[i] for i in refs))
            elif tag==6:
                z=c.u()
                t=('L',str((z>>1)^-(z&1)),w.XSD+'integer')
            else:
                assert tag==7
                t=('L',c.blob().decode(),w.XSD+'string')
            if t[0]=='L':
                assert t[2] in self.iris
            if t[0]=='D':
                assert w.RDF+'langString' in self.iris and t[3]==0
            self.terms.append(t)
        c.end()
        if len(set(self.terms))!=len(self.terms):
            raise ValueError('E_LAYOUT')

    def scan(self,p,graph=0):
        selected={}
        for pos in self.columns[p]:
            g=self.read(pos)
            name=g.u()
            if name in selected:
                raise ValueError('E_LAYOUT')
            selected[name]=pos,g
            if name:
                self.graphs.add(name)
        i,g=selected[graph]
        count=g.u()
        assert count and g.u()==1
        ss=vector(g,count)
        assert ss==sorted(set(ss)) and vector(g,1)==[p]
        g.end()
        c=self.read(i+1)
        form=c.byte()
        assert form in (0,1)
        degrees=[1+x for x in vector(c,count)] if form else [1]*count
        objects=vector(c,sum(degrees))
        c.end()
        at=0
        result=[]
        for s,degree in zip(ss,degrees):
            oo=objects[at:at+degree]
            assert oo==sorted(set(oo))
            result.extend((s,o) for o in oo)
            at+=degree
        return result

    def price(self):
        # Reads 0..3 are header, trailer, D and first DICT. The optionally
        # required second DICT is fetched last. Report both cache states.
        def amount(ranges):
            return sum(length for _,length in ranges)
        other=self.index[1][2:4]
        return dict(cold=amount(self.reads),cachedDirectoryAndIRIs=amount(self.reads[4:]),
                    cachedDirectoryAndBothDicts=amount(r for r in self.reads[4:] if r!=other),
                    extents=list(self.reads))


def validate(wire,truth,index):
    whole.verify(wire,truth)
    root=wire[-36:-4]
    a=Archive(wire,root)
    a.non_iris()
    assert {t:i for i,t in enumerate(a.terms) if i}==index
    actual={(a.terms[s],a.terms[p],a.terms[o]) for p in a.columns for s,o in a.scan(p)}
    assert actual==truth and not a.graphs and sum(size for _,size in a.reads)==len(wire)
    # Save the already validated triple-term decomposition as a local cache.
    # No new wire tags. The digest below is retained by the same trusted process.
    cache=w.A+root+w.seq([w.us((tid,*refs)) for tid,refs in a.triples.items()])
    return root,cache,w.h(cache)


def reload(cache,digest,pin):
    if w.h(cache)!=digest:
        raise ValueError('changed cache')
    c=Cursor(cache)
    if c.take(8)!=w.A or c.take(32)!=pin:
        raise ValueError('wrong archive root')
    triples={}
    for _ in range(c.u()):
        tid=c.u()
        triples[tid]=(c.u(),c.u(),c.u())
    c.end()
    return triples


def select(wire,pin,baseline):
    a=Archive(wire,pin)
    sub,fail,typ,category=(a.iris[x] for x in (SUB,FAIL,TYPE,CATEGORY))
    edges=a.scan(sub)
    direct={s for s,o in edges if o==fail and s<=a.n}
    first=a.price()
    types=a.scan(typ)
    joined=direct & {s for s,o in types if o==category}
    second=a.price()
    # Only returned IDs are expanded. Compare with independent RDF term sets.
    expected={s for s,o in baseline[SUB] if o==('I',FAIL) and s[0]=='I'}
    expected_joined=expected & {s for s,o in baseline[TYPE] if o==('I',CATEGORY)}
    assert {a.terms[s] for s in direct}==expected
    assert {a.terms[s] for s in joined}==expected_joined
    return dict(subClassOfEdges=len(edges),direct=len(direct),selection=first,typeEdges=len(types),
                joined=len(joined),join=second,joinedIRIs=sorted(a.terms[s][1] for s in joined))


def rules(wire,pin,baseline,cache,cache_digest):
    a=Archive(wire,pin)
    head,body,reifies,entry=(a.iris[x] for x in (HEAD,BODY,REIFIES,ENTRY))
    heads,bodies=a.scan(head),a.scan(body)
    subjects={s for s,_ in heads if s<=a.n} & {s for s,_ in bodies}
    simple=a.price()
    # Join blank-node IDs without requiring a lexical expansion of the blank.
    reifications=a.scan(reifies)
    existing=reload(cache,cache_digest,pin)
    cached_nodes={node for node,t in reifications if t in existing and existing[t][1]==entry}
    cached=subjects & {s for s,o in heads if o in cached_nodes}
    partial=a.price()
    a.non_iris()
    assert existing==a.triples
    entry_nodes={node for node,t in reifications if t in a.triples and a.triples[t][1]==entry}
    result=subjects & {s for s,o in heads if o in entry_nodes}
    assert result==cached
    detailed=a.price()
    expected={s for s,o in baseline[HEAD] if s[0]=='I'} & {s for s,o in baseline[BODY]}
    nodes={s for s,o in baseline[REIFIES] if o[0]=='T' and o[2]==('I',ENTRY)}
    filtered=expected & {s for s,o in baseline[HEAD] if o in nodes}
    assert {a.terms[s] for s in subjects}==expected
    assert {a.terms[s] for s in result}==filtered
    return dict(headEdges=len(heads),bodyEdges=len(bodies),withHeadAndBody=len(subjects),presence=simple,
                reificationEdges=len(reifications),entryLabelHeads=len(result),headPredicate=detailed,
                retainedDecomposition=dict(serializedBytes=len(cache),entries=len(existing),
                    localDigestBytes=len(cache_digest),readWithCache=partial),
                matchingIRIs=sorted(a.terms[s][1] for s in result))


def controls(cache,cache_digest):
    # All three malformed profile samples are valid ordinary 00 02 Archives.
    terms=w.dt([w.iri('urn:s'),w.iri('urn:p'),w.iri('urn:g'),w.iri('urn:empty'),w.iri(w.XSD+'string')])
    other=w.dt([w.string('x')])
    first=[w.group(1,0,[1],[2]),w.col(2,[6])]
    duplicate_iri=w.dt([w.iri('urn:s'),w.front(5,b'')])
    duplicate_literal=w.dt([w.string('x'),w.lit(5,'x')])
    cases={
        'sameIRI':w.archive(duplicate_iri,w.dt([])),
        'sameLiteral':w.archive(terms,duplicate_literal),
        'samePair':w.archive(terms,other,*first,w.group(2,0,[3],[2]),w.col(2,[6]))}
    checked={}
    for key,wire in cases.items():
        whole.bridge.decode(wire)
        try:
            reader=Archive(wire,wire[-36:-4])
            reader.non_iris()
            for p in reader.columns:
                reader.scan(p)
        except ValueError as error:
            assert str(error)=='E_LAYOUT'
            checked[key]=str(error)
        else:
            raise AssertionError(key)
    # Same predicate reused in a different graph is legal. Catalogue includes
    # an empty named graph and a nonempty graph introduced by its GROUP.
    wire=w.archive(terms,other,w.graph([4]),*first,w.group(2,3,[1],[2]),w.col(2,[6]))
    result=whole.bridge.decode(wire)['logical']
    assert sorted(result['names'])==sorted([w.I('urn:empty'),w.I('urn:g')])
    assert len(result['quads'])==2
    reader=Archive(wire,wire[-36:-4])
    reader.non_iris()
    assert reader.scan(2)==reader.scan(2,3)==[(1,6)] and reader.graphs=={3,4}
    checked['twoGraphsOnePredicate']=True
    checked['emptyGraph']=True
    try:
        reload(cache,cache_digest,wire[-36:-4])
    except ValueError as error:
        assert str(error)=='wrong archive root'
        checked['differentRoot']='refused'
    else:
        raise AssertionError('cache reuse across roots')
    return checked


def main():
    raw=(ROOT/'full.json').read_bytes()
    graph=[tuple(map(normalize,row)) for row in json.loads(raw)]
    truth=set(graph)
    assert len(graph)==len(truth)==25171
    baseline=defaultdict(set)
    for s,p,o in graph:
        baseline[p[1]].add((s,o))
    wire,metrics,index=encode(graph)
    pin,cache,cache_digest=validate(wire,truth,index)
    results=dict(fullJsonSHA256=digest(raw),triples=len(truth),root=pin.hex(),archive=metrics,
                 termCounts=dict(sorted(Counter(t[0] for t in index).items())),
                 verifiedByNodeAndPython=True,controls=controls(cache,cache_digest),
                 selection=select(wire,pin,baseline),rules=rules(wire,pin,baseline,cache,cache_digest))
    (ROOT/'engine.itp').write_bytes(wire)
    w.save(ROOT/'engine.json',results)
    print(json.dumps(results,indent=2))


if __name__=='__main__':
    if not __debug__:
        raise RuntimeError('Enable assertions')
    main()
