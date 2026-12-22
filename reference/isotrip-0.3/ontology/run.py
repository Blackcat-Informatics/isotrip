"""Measure the supplied GMEOW projection. Local trusted inputs only.

Run python3 run.py [path-to-wire-kit]. Writes measured examples beside the input.
"""
from collections import Counter, defaultdict
from pathlib import Path
import argparse
import json
import struct
import sys

sys.dont_write_bytecode = True
import zstandard as z

HERE = Path(__file__).resolve().parent
LOGIC = 'https://blackcatinformatics.ca/logic/'


def term(x):
    if isinstance(x,str):
        return ('I',x)
    assert x[0] in ('I','D','L')
    if x[0]=='D':
        assert x[3]==0
    return tuple(x)


def nt(t):
    tag,x,*rest=t
    if tag=='I':
        return '<'+x+'>'
    v=json.dumps(x,ensure_ascii=False)
    if tag=='D':
        return v+'@'+rest[0]
    return v if rest[0]==b.XSD+'string' else v+'^^<'+rest[0]+'>'


def text(rows):
    return ''.join(sorted(' '.join(map(nt,row))+' .\n' for row in rows)).encode()


def dictionary(rows):
    # Put all IRIs first, including datatype dependencies. Keep tags and lexemes.
    terms={t for row in rows for t in row}
    iris={t for t in terms if t[0]=='I'}
    iris.update(('I',t[2]) for t in terms if t[0]=='L' and t[2]!=b.XSD+'string')
    order=sorted(iris)+sorted(terms-iris)
    ids={t:i for i,t in enumerate(order,1)}
    prev=b''
    entries=[]
    for k,x,*extra in order:
        if k=='I':
            raw=x.encode()
            n=0
            while n<min(len(prev),len(raw)) and prev[n]==raw[n]:
                n+=1
            entries.append(b.front(n,raw[n:]))
            prev=raw
        elif k=='D':
            entries.append(b.lang(extra[0],extra[1],x))
        elif extra[0]==b.XSD+'string':
            entries.append(b.string(x))
        else:
            entries.append(b.lit(ids['I',extra[0]],x))
    return order,entries,len(iris),sorted(tuple(ids[t] for t in row) for row in rows)


def grouped(table,triples,by_signature):
    yield 16,0,table
    records=defaultdict(lambda:defaultdict(list))
    for s,p,o in triples:
        records[s][p].append(o)
    groups=defaultdict(list)
    for s,cols in records.items():
        if by_signature:
            groups[tuple(sorted(cols))].append(s)
        else:
            for p in cols:
                groups[(p,)].append(s)
    for i,(preds,subjects) in enumerate(sorted(groups.items()),1):
        yield 18,i,b.us([0,len(subjects),len(preds)])+b.gaps(subjects)+b.gaps(list(preds))
        for p in preds:
            rows=[records[s][p] for s in subjects]
            extras=[len(row)-1 for row in rows]
            header=b'\1'+b.pack(extras) if any(extras) else b'\0'
            yield 19,p,header+b.pack([o for row in rows for o in row])


def layouts(entries,iri_count,triples):
    table=b.seq(entries)
    # One PAGE can hold every IRI subject in this projection. Order by P, S, O.
    ordered=sorted(triples,key=lambda row:(row[1],row[0],row[2]))
    vectors=b.pack([0]*len(triples))+b''.join(b.pack(list(v)) for v in zip(*ordered))
    yield 'page', [(20,1,table+b.ids([])+b.u(len(triples))+vectors)]
    predicate=list(grouped(table,triples,False))
    yield 'predicate', predicate
    yield 'split', [(16,0,b.seq(entries[:iri_count])),(16,0,b.seq(entries[iri_count:]))]+predicate[1:]
    yield 'signature', list(grouped(table,triples,True))


def encode(parts,compress):
    recs=[]
    ncompressed=0
    for kind,key,body in parts:
        rec=b.record(kind,body,key)
        if compress:
            packed=b.record(kind,body,key,1)
            if len(packed[2])<len(rec[2]):
                ncompressed+=1
                rec=packed
        recs.append(rec)
    wire=b.archive(*recs)
    meta=sum(len(rec[2]) for rec in recs)
    directory,=struct.unpack('<Q',wire[-44:-36])
    assert len(wire)==52+meta+directory
    costs=Counter()
    for k,_,data in recs:
        costs[{16:'dictionary',18:'groups',19:'columns',20:'page'}[k]]+=len(data)
    return wire, dict(bytes=len(wire),sha256=b.h(wire).hex(),records=len(recs),
        zstd_records=ncompressed,record_bytes=dict(costs),directory_bytes=directory,header_trailer=52)


def parse_dictionary(c):
    # Build an endpoint dictionary once. Return ID-addressable term descriptors.
    entries=[None]
    prev=b''
    for _ in range(c.u()):
        tag=c.byte()
        if tag==5:
            n=c.u()
            assert n<=len(prev)
            prev=prev[:n]+c.blob()
            t=('I',prev.decode())
        elif tag==2:
            dt=entries[c.u()]
            assert dt[0]=='I'
            t=('L',c.blob().decode(),dt[1])
        elif tag==3:
            lang,flag=c.blob().decode(),c.byte()
            t=('D',c.blob().decode(),lang,flag)
        else:
            assert tag==7
            t=('L',c.blob().decode(),b.XSD+'string')
        entries.append(t)
    c.end()
    return entries


def query(wire,root,order,rows,start):
    # Only for our validated, unique-term, one-group-per-predicate archive.
    # The range adapter accounts for the exact extents read from the byte string.
    reads=[]
    def get(start,size):
        assert 0<=start<start+size<=len(wire)
        reads.append((start,size))
        return wire[start:start+size]
    header=get(0,8)
    tail=get(len(wire)-44,44)
    length,=struct.unpack('<Q',tail[:8])
    d=get(len(wire)-44-length,length)
    assert header==b.A and tail[-4:]==b'IEND'
    assert b.h(header+d+tail[:8]+tail[-4:])==tail[8:40]==root
    c=n.Cursor(d)
    index=[]
    pos=8
    for _ in range(c.u()):
        kind,key,size=c.byte(),c.u(),c.u()
        index.append((kind,key,pos,size,c.take(32)))
        pos+=size
    c.end()
    assert pos==len(wire)-44-length
    assert all(row[:2]==(16,0) for row in index[:start])
    assert all(row[0]==(19 if i%2 else 18) for i,row in enumerate(index[start:]))
    def read(i):
        kind,key,start,size,digest=index[i]
        data=get(start,size)
        assert b.h(data)==digest
        r=n.Cursor(data)
        assert (r.byte(),r.u())==(kind,key)
        codec,expected,body=r.byte(),r.u(),r.blob()
        r.end()
        assert codec in (0,1)
        if codec:
            body=z.ZstdDecompressor().decompress(body,allow_extra_data=False)
        assert len(body)==expected
        return n.Cursor(body)
    dictionary=parse_dictionary(read(0))
    assert dictionary==[None,*order]
    ids={term:i for i,term in enumerate(dictionary)}
    # The constants were chosen from the reference projection. No entailment.
    p,target=('I',LOGIC+'subClassOf'),('I',LOGIC+'LogicConformanceFailure')
    p2,target2=('I',b.RDF+'type'),('I',LOGIC+'Category')
    pid,oid,pid2,oid2=(ids[t] for t in (p,target,p2,target2))

    def scan(pid):
        [i]=[i for i,(kind,key,*_) in enumerate(index) if kind==19 and key==pid]
        g=read(i-1)
        assert g.u()==0
        count=g.u()
        assert g.u()==1 and g.byte()==2
        subjects=[]
        value=0
        for _ in range(count):
            value+=g.u()
            subjects.append(value)
        assert g.byte()==2 and g.u()==pid
        g.end()
        col=read(i)
        form=col.byte()
        assert form in (0,1)
        counts=[1+x for x in col.vector(count)] if form else [1]*count
        objects=iter(col.vector(sum(counts)))
        col.end()
        return [(s,next(objects)) for s,num in zip(subjects,counts) for _ in range(num)]

    # The selection and join use numeric IDs from the verified records.
    edges=scan(pid)
    direct={s for s,o in edges if o==oid}
    types=scan(pid2)
    joined=direct & {s for s,o in types if o==oid2}
    # Endpoint expansion. Check both relations and answers against original terms.
    expected={(s,o) for s,pred,o in rows if pred==p}
    expected_types={(s,o) for s,pred,o in rows if pred==p2}
    for numeric,baseline in [(edges,expected),(types,expected_types)]:
        assert len(numeric)==len(baseline)
        assert set(numeric)=={(ids[s],ids[o]) for s,o in baseline}
    answers={dictionary[s] for s in direct}
    filtered={dictionary[s] for s in joined}
    assert answers=={s for s,o in expected if o==target}
    assert filtered==answers & {s for s,o in expected_types if o==target2}
    return dict(predicate=p[1],object=target[1],predicate_id=pid,object_id=oid,
                predicate_edges=len(edges),direct_subjects=len(direct),
                join_predicate=p2[1],join_object=target2[1],join_predicate_id=pid2,join_object_id=oid2,
                join_predicate_edges=len(types),joined_subjects=len(joined),
                joined_iris=sorted(x[1] for x in filtered),
                direct_cold_bytes=sum(size for _,size in reads[:6]),
                direct_warm_bytes=sum(size for _,size in reads[4:6]),
                join_cold_bytes=sum(size for _,size in reads),
                join_warm_bytes=sum(size for _,size in reads[4:]),
                ranges=reads,root=root.hex())


def main():
    input_bytes=(HERE/'input.json').read_bytes()
    source=json.loads(input_bytes)
    rows={tuple(map(term,row)) for row in source}
    assert rows and all(s[0]==p[0]=='I' for s,p,o in rows)
    raw=text(rows)
    packed=b.Z.compress(raw)
    assert z.ZstdDecompressor().decompress(packed)==raw
    order,entries,iri_count,triples=dictionary(rows)
    summary=dict(input_sha256=b.h(input_bytes).hex(),input_rows=len(source),triples=len(rows),
                 subjects=len({s for s,p,o in rows}),predicates=len({p for s,p,o in rows}),
                 dictionary_entries=len(order),dictionary_bytes=len(b.seq(entries)),
                 dictionary_types=dict(Counter(t[0] for t in order)),
                 ntriples=len(raw),ntriples_sha256=b.h(raw).hex(),ntriples_zstd6=len(packed),
                 zstd=list(z.ZSTD_VERSION),archives={},id_query={})
    (HERE/'projection.nt').write_bytes(raw)
    (HERE/'projection.nt.zst').write_bytes(packed)
    for name,parts in layouts(entries,iri_count,triples):
        for compress in (False,True):
            label=name+('-zstd' if compress else '-raw')
            wire,metrics=encode(parts,compress)
            result=bridge.decode(wire)
            assert not result['logical']['names'] and not result['assets']
            quads=result['logical']['quads']
            assert len(quads)==len(rows) and all(g is None for g,*_ in quads)
            assert {(tuple(s),tuple(p),tuple(o)) for _,s,p,o in quads}==rows
            summary['archives'][label]=metrics
            (HERE/(label+'.itp')).write_bytes(wire)
            if name in ('predicate','split') and compress:
                split=name=='split'
                summary['id_query'][label]=query(wire,wire[-36:-4],order[:iri_count] if split else order,
                                                 rows,2 if split else 1)
    b.save(HERE/'results.json',summary)
    print(json.dumps(summary,indent=2))


if __name__=='__main__':
    if not __debug__:
        raise RuntimeError('Enable assertions')
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root',nargs='?',type=Path,default=HERE.parent/'wire-00-02')
    sys.path.insert(0,str(parser.parse_args().root.resolve()))
    import build as b, bridge, neighbourhood as n
    main()
