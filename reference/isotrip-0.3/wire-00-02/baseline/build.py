"""Rebuild the isotrip 0.1 examples and synthetic size experiment.

A fixture writer, not a validator. Mutations deliberately bypass invariants.
Run from any directory with Python 3.11+ and zstandard 0.25.0.
"""
from pathlib import Path
from hashlib import sha256
import struct, json, zstandard as z

HERE = Path(__file__).resolve().parent
H = b'ISOT\x00\x01'
A, S = H+b'\0\0', H+b'\1\0'
RDF='http://www.w3.org/1999/02/22-rdf-syntax-ns#'
XSD='http://www.w3.org/2001/XMLSchema#'
Z = z.ZstdCompressor(level=6,write_content_size=True)
def h(b): return sha256(b).digest()
def u(x):
    assert 0 <= x < 2**64
    return bytes([x]) if x<128 else bytes([128+(x&127)])+u(x>>7)
def b(data): return u(len(data))+data
def t(text): return b(text.encode())
def us(seq): return b''.join(map(u,seq))
def byte(x): return bytes([x])
def seq(xs): return u(len(xs))+b''.join(xs)
def ids(xs): return u(len(xs))+us(xs)
def record(k,body=b'',key=0,codec=0,dictionary=None):
    stored=body
    if codec==1: stored=Z.compress(body)
    if codec==2:
        d=z.ZstdCompressionDict(dictionary,dict_type=z.DICT_TYPE_RAWCONTENT)
        stored=z.ZstdCompressor(level=6,dict_data=d,write_dict_id=False).compress(body)
        assert z.ZstdDecompressor(dict_data=d).decompress(stored)==body
    return (k,key,byte(k)+u(key)+byte(codec)+u(len(body))+b(stored))
def archive(*records):
    directory=seq([byte(k)+u(key)+u(len(r))+h(r) for k,key,r in records])
    size=struct.pack('<Q',len(directory))
    return A+b''.join(r for _,_,r in records)+directory+size+h(A+directory+size+b'IEND')+b'IEND'
def stream(*records,end=True):
    out=[S]; prev=h(S)
    for _,_,r in (*records,*([record(127)] if end else [])):
        prev=h(prev+r); out.extend([r,prev])
    return b''.join(out)
def vec(xs): return b'\0'+us(xs)
def gaps(xs): return b'\2'+us([x-y for x,y in zip(xs,[0]+xs)])
def pack(xs):
    base=min(xs,default=0); w=(max(xs,default=0)-base).bit_length()
    out=bytearray(b'\1'+u(base)+byte(w)); bits=nbits=0
    for x in xs:
        bits|=(x-base)<<nbits; nbits+=w
        while nbits>=8:
            out.append(bits&255); bits>>=8; nbits-=8
    if nbits: out.append(bits)
    return bytes(out)
def iri(s): return b'\0'+t(s)
def blank(n): return b'\1'+u(n)
def lit(dt,s): return b'\2'+u(dt)+t(s)
def lang(tag,d,s): return b'\3'+t(tag)+byte(d)+t(s)
def triple(*x): return b'\4'+us(x)
def front(n,s): return b'\5'+u(n)+b(s)
def integer(i): return b'\6'+u((i<<1)^(i>>63))
def string(s): return b'\7'+t(s)
def dt(terms,codec=0): return record(16,seq(terms),codec=codec)
def graph(names): return record(17,ids(names))
def group(key,g,ss,ps,codec=0):
    return record(18,us([g,len(ss),len(ps)])+gaps(ss)+gaps(ps),key,codec)
def col(p,os,codec=0): return record(19,b'\0'+pack(os),p,codec)
def multi(p,rows): return record(19,b'\1'+pack([len(r)-1 for r in rows])+vec(sum(rows,[])),p)
def reset(i=1): return record(32,key=i)
def batch(terms,names,qs,codec=0):
    return record(33,seq(terms)+ids(names)+u(len(qs))+b''.join(pack([q[j] for q in qs]) for j in range(4)),codec=codec)
def asset(i,profile,media,data,codec=0,dictionary=None):
    return record(48,byte(profile)+t(media)+b(data),i,codec,dictionary)
def I(s): return ['I',s]
def L(s,d='string'): return ['L',s,XSD+d]
def node(index): return ['B',str(index)]
def T(s,p,o): return ['T',s,p,o]
def save(path,x): path.write_text(json.dumps(x,ensure_ascii=False,indent=2)+'\n')
manifest=[]
def fixture(stem,wire,qs=(),names=(),assets=(),error=None,counts=None):
    path=HERE/'vectors'/(stem+'.itp')
    path.write_bytes(wire)
    m={'file':'vectors/'+path.name,'bytes':len(wire),'sha256':h(wire).hex(),'error':error}
    if not error:
        m['expected']={'quads':len(qs) if counts is None else counts,'names':len(names),'assets':[h(d).hex() for d in assets]}
        if counts is None: m['expected']['logical']={'quads':qs,'names':names}
    manifest.append(m)
def examples():
    (HERE/'vectors').mkdir(exist_ok=True)
    fixture('a-empty',archive()); fixture('s-empty',stream())
    simple=[iri('urn:s'),front(4,b'p'),string('cat')]
    one=[[None,I('urn:s'),I('urn:p'),L('cat')]]
    r=[dt(simple),group(1,0,[1],[2]),col(2,[3])]
    first=archive(*r)
    fixture('a-one',first,one)
    fixture('s-one',stream(reset(),batch(simple,[],[[0,1,2,3]])),one)
    fixture('s-carry',stream(reset(),batch(simple,[1],[]),batch([],[],[[0,1,2,3]])),one,[I('urn:s')])
    # One blank shared by an empty graph, the default graph and a nested term.
    terms=[blank(7),iri('urn:p'),iri('urn:g'),iri(RDF+'reifies'),iri(XSD+'integer'),
           lit(5,'01'),integer(1),lang('ar',2,'قطة'),triple(1,2,8),triple(3,2,9),iri('urn:r'),iri('urn:r2')]
    a,p,g,f,v,w,d,r1,r2=node(7),I('urn:p'),I('urn:g'),I(RDF+'reifies'),L('01','integer'),L('1','integer'),['D','قطة','ar',2],I('urn:r'),I('urn:r2')
    inner=T(a,p,d); outer=T(g,p,inner)
    q=[[None,a,p,v],[None,a,p,w],[g,r1,f,outer],[g,r2,f,outer],[g,a,p,d]]
    fixture('a-rdf12',archive(dt(terms,1),graph([1]),group(1,0,[1],[2]),multi(2,[[6,7]]),
          group(2,3,[11,12],[4]),col(4,[10,10]),group(3,3,[1],[2]),col(2,[8])),q,[a,g])
    fixture('s-rdf12',stream(reset(),batch(terms[:7],[1],[[0,1,2,6],[0,1,2,7]]),reset(2),
          batch(terms,[],[[3,11,4,10],[3,12,4,10],[3,1,2,8],[3,1,2,8]],1)),q,[a,g])
    t1=[iri('urn:s'),iri('urn:p'),iri('urn:q'),iri(XSD+'integer'),lit(4,'abc'),
        integer(-2**63),integer(2**63-1),lang('fr-ca',0,'été'),lang('en',1,'cat'),string('e\u0301'),string('é')]
    q1=[[None,I('urn:s'),I('urn:p'),o] for o in [L('abc','integer'),L(str(-2**63),'integer'),L(str(2**63-1),'integer')]]
    q1+=[[None,I('urn:s'),I('urn:q'),o] for o in [['D','été','fr-ca',0],['D','cat','en',1],L('e\u0301'),L('é')]]
    fixture('a-lexical',archive(dt(t1),group(1,0,[1],[2,3]),multi(2,[[5,6,7]]),multi(3,[[8,9,10,11]])),q1)
    src=[(0,'application/octet-stream',b'\0\xff'),(1,'application/json',b'{"k":1,"k":1.0,"v":"\\u0061"}\n'),
         (2,'text/csv',b'id,word\r\n01,"two, words"\r\n'),(3,'text/markdown','# Café\r\n\n🐈'.encode())]
    assets=[asset(i+1,*x,i%2) for i,x in enumerate(src)]
    fixture('a-assets',archive(*assets),assets=[x[2] for x in src])
    fixture('s-assets',stream(*assets),assets=[x[2] for x in src])
    data=src[2][2]
    cell='https://isotrip.dev/0.1/a/1/'+h(data).hex()+'/r/1/c/0'
    overlay=[iri(cell),iri('urn:review'),string('preserve leading zero')]
    fixture('a-overlay',archive(dt(overlay),group(1,0,[1],[2]),col(2,[3]),asset(1,*src[2])),
            [[None,I(cell),I('urn:review'),L('preserve leading zero')]],assets=[data])
    prior=record(15,b'\0'+b(b'')+seq(simple[:2]))
    fixture('a-prior',archive(prior,dt([simple[2]]),*r[1:]),one)
    fixture('s-prior',stream(reset(),prior,batch([simple[2]],[],[[0,1,2,3]])),one)
    raw=b'This is the shared dictionary for the text/markdown corpus.\n'*20
    pkg=b(raw)+seq([]); source=raw[-125:]+b'new text\n'
    pr=record(15,b'\0'+pkg)
    ext=record(15,b'\1'+h(b'ISOT-P1'+pkg))
    pd=HERE/'priors'; pd.mkdir(exist_ok=True)
    (pd/'sample.pkg').write_bytes(pkg)
    for tag,seed in [('inline',pr),('external',ext)]:
        (pd/(tag+'.itp')).write_bytes(archive(seed,asset(1,3,'text/markdown',source,2,raw)))
    (pd/'source.md').write_bytes(source)
    save(pd/'expected.json',dict(id=h(b'ISOT-P1'+pkg).hex(),sourceSha256=h(source).hex(),missing='E_PRIOR'))
    def bad(name,w,err): fixture('bad-'+name,w,error='E_'+err)
    def flip(w,i):
        x=bytearray(w); x[i]^=1; return bytes(x)
    bad('magic',flip(first,0),'MAGIC'); bad('version',flip(first,5),'VERSION')
    bad('flags',flip(first,7),'FLAGS'); bad('mode',first[:6]+b'\2'+first[7:],'MODE')
    bad('root',flip(first,-5),'ROOT'); bad('leaf',flip(first,16),'HASH')
    bad('index',archive((17,0,r[0][2])),'INDEX')
    bad('no-end',stream(reset(),batch([],[],[]),end=False),'END')
    bad('after-end',stream()+b'\0','TRAILING')
    bad('chain',flip(stream(),-1),'HASH')
    bad('batch-first',stream(batch([],[],[])),'ORDER')
    bad('stale-id',stream(reset(),batch(simple,[],[]),reset(2),batch([],[],[[0,1,2,3]])),'REF')
    bad('nonminimal',archive(record(16,b'\x80\0')),'VARINT')
    bad('overflow',archive(record(16,b'\xff'*9+b'\2')),'VARINT')
    bad('utf8',archive(dt([b'\7\1\xff'])),'UTF8')
    bad('direction',archive(dt([lang('fr',3,'test')])),'TERM')
    bad('predicate',archive(dt(simple),group(1,0,[1],[3]),col(3,[3])),'TERM')
    bad('forward',archive(dt([triple(1,2,3)])),'REF')
    bad('dangling',archive(*r[:2],col(2,[4])),'REF')
    bad('order',archive(dt(simple),group(1,0,[1,1],[2]),col(2,[3,3])),'ORDER')
    bad('padding',archive(*r[:2],record(19,bytes([0,1,2,1,129]),2)),'VECTOR')
    bad('width',archive(*r[:2],record(19,bytes([0,1,0,65])+bytes(9),2)),'VECTOR')
    bad('codec',archive(record(16,b'\0',codec=9)),'CODEC')
    bad('length',archive((16,0,bytes([16,0,0,2,1,0]))),'LENGTH')
    bad('extra-byte',archive(record(16,b'\0\0')),'TRAILING')
def sizes():
    results=[]
    for case in ['repeated','unique']:
        n=4096; k=4
        subjects=['https://example.org/station/%05d'%i for i in range(n)]
        pred=['https://example.org/channel/%d'%j for j in range(k)]
        data=[[str((i//(3+j)+j)%8) if case=='repeated' else h(f'{j}.{i}'.encode()).hex()[:32] for i in range(n)] for j in range(k)]
        text=''.join(f'<{s}> <{p}> "{data[j][i]}" .\n' for i,s in enumerate(subjects) for j,p in enumerate(pred)).encode()
        literals=list(dict.fromkeys(x for column in data for x in column))
        lookup={x:i+1+n+k for i,x in enumerate(literals)}
        tables=[]; prev=''
        for x in subjects+pred:
            prefix=0
            while prefix<min(len(prev),len(x)) and prev[prefix]==x[prefix]: prefix+=1
            tables.append(front(prefix,x[prefix:].encode())); prev=x
        tables.extend(map(string,literals))
        pids=list(range(n+1,n+k+1)); sids=list(range(1,n+1))
        def encode(c):
            tab=dt(tables,c)
            groups=[group(1,0,sids,pids,c)]+[col(pids[j],[lookup[x] for x in data[j]],c) for j in range(k)]
            return archive(tab,*groups),sum(len(x[2]) for x in groups)
        hot,top=encode(0); cold,ctop=encode(1)
        # Cross-check both outputs with the independent Node decoder when rebuilt.
        fixture('size-'+case+'-hot',hot,counts=n*k)
        fixture('size-'+case+'-cold',cold,counts=n*k)
        # 256 rows per independent epoch, 1024 quads. Emit in subject order.
        frames=[]
        for start in range(0,n,256):
            terms=[iri(p) for p in pred]
            value_ids={}; qs=[]
            last=''
            for i in range(start,start+256):
                x=subjects[i]; prefix=0
                while prefix<min(len(last),len(x)) and last[prefix]==x[prefix]: prefix+=1
                terms.append(front(prefix,x[prefix:].encode())); last=x; subj=len(terms)
                for j in range(k):
                    value=data[j][i]
                    if value not in value_ids:
                        terms.append(string(value)); value_ids[value]=len(terms)
                    qs.append([0,subj,1+j,value_ids[value]])
            frames.extend([reset(1+start//256),batch(terms,[],qs,1)])
        live=stream(*frames)
        fixture('size-'+case+'-stream',live,counts=n*k)
        nq_lines=text.splitlines(keepends=True)
        framed=sum(len(Z.compress(b''.join(nq_lines[i:i+1024]))) for i in range(0,n*k,1024))
        results.append(dict(case=case,quads=n*k,stream_zstd6=len(live),nq_reset1024_zstd6=framed,nq=len(text),nq_zstd6=len(Z.compress(text)),archive_raw=len(hot),
          archive_zstd6=len(cold),group_and_column_record_bytes_raw=top,group_and_column_record_bytes_zstd6=ctop))
    tiny=b'<urn:s> <urn:p> "cat" .\n'
    results.append(dict(case='tiny',quads=1,nq=len(tiny),nq_zstd6=len(Z.compress(tiny)),
        archive_raw=(HERE/'vectors/a-one.itp').stat().st_size,stream_raw=(HERE/'vectors/s-one.itp').stat().st_size))
    save(HERE/'sizes.json',dict(zstd=list(z.ZSTD_VERSION),cases=results))
if __name__=='__main__':
    examples(); sizes(); save(HERE/'manifest.json',manifest)
    print(len(manifest),'fixtures,',sum(not e['error'] for e in manifest),'positive')
