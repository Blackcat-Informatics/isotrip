"""0.2 MAP / PART / TABLEPART experiments, inputs bounded by the lab.
Counts actual response-body bytes through a local range function, not HTTP timings.
"""
import bisect, json, struct, sys, csv, io, itertools, statistics
sys.dont_write_bytecode=True
import zstandard as z
import build as w
import columns, views
from columns import Reader, need
OUT=w.HERE/'chunks'
MEDIA=('application/octet-stream','application/json','text/csv','text/markdown')

def csv_spans(data):
    """Use an independent quote-aware scanner. Each row includes its original terminator."""
    quoted=False; start=0
    for i,c in enumerate(data):
        if c==34: quoted=not quoted # an escaped pair toggles twice
        if c==10 and not quoted:
            yield data[start:i+1];start=i+1
    if start<len(data):yield data[start:]

def lines(data):
    pos=0
    while pos<len(data):
        end=data.find(b'\n',pos)+1 or len(data)
        yield data[pos:end];pos=end

def parts(data,layout,target):
    if layout==0:
        return [(data[i:i+target],0) for i in range(0,len(data),target)]
    atoms=csv_spans(data) if layout==1 else lines(data)
    blocks=[];buf=bytearray();n=0
    for row in atoms:
        if buf and len(buf)+len(row)>target:
            blocks.append((bytes(buf),n));buf=bytearray();n=0
        n+=1;buf.extend(row)
    if n: blocks.append((bytes(buf),n))
    return blocks

def cost(r):return len(r[2])+len(w.u(len(r[2])))
def physical(blocks,p,layout,width=0,typed=False,key=1,sourceHash=None):
    data=b''.join(x for x,n in blocks)
    desc=bytes([p])+w.t(MEDIA[p])+bytes([layout])+w.u(len(data))+(sourceHash or w.h(data))+w.u(width)
    desc+=w.seq([w.us([len(x),n]) for x,n in blocks])
    yield w.record(0x31,desc,key)
    for x,n in blocks:
        candidates=[w.record(0x32,x,key,c) for c in [0,1]]
        if layout==1 and typed:
            body=columns.optimize(x)
            candidates.extend(w.record(0x34,body,key,c) for c in [0,1])
        yield min(candidates,key=cost)

class Remote:
    """An instrumented byte store. Only requested bytes are exposed to the reader."""
    def __init__(self,wire):self.wire=wire;self.requests=[]
    def read(self,start,end):
        need(0<=start<=end<=len(self.wire),'E_INDEX')
        self.requests.append((start,end))
        return self.wire[start:end]
    @property
    def bytes(self):return sum(y-x for x,y in self.requests)
    def size(self):return len(self.wire)

class Selected:
    """Selected one-asset archive. A host supplies an independently held root."""
    def __init__(self,remote,trusted):
        self.remote=remote; self.items=[]
        size=remote.size()
        header=remote.read(0,8); tail=remote.read(size-44,size)
        need(header==w.A and tail[-4:]==b'IEND','E_INDEX')
        length=int.from_bytes(tail[:8],'little')
        directory=remote.read(size-44-length,size-44)
        need(w.h(header+directory+tail[:8]+tail[-4:])==tail[8:40]==trusted,'E_ROOT')
        d=Reader(directory);n=d.u();start=8
        for i in range(n):
            kind,key,extent,digest=d.byte(),d.u(),d.u(),d.take(32)
            need(kind in ((49,) if i==0 else (50,52)) and key==1,'E_ORDER')
            self.items.append((kind,start,start+extent,digest))
            start+=extent
        d.done();need(n>=2 and start==size-44-length,'E_INDEX')
        m=Reader(self.record(0));self.p=m.byte();self.media=m.text()
        self.layout=m.byte();self.length=m.u();self.digest=bytes(m.take(32))
        self.width=m.u();count=m.u()
        need(self.p<4 and self.media==MEDIA[self.p] and count==n-1,'E_MAP')
        need(self.layout in (0,1,2) and (not self.layout or self.layout+1==self.p),'E_MAP')
        need(bool(self.width)==(self.layout==1),'E_MAP')
        self.ends=[0];self.rows=[0]
        for _ in range(count):
            size,rows=m.u(),m.u()
            need(size>0 and bool(rows)==bool(self.layout),'E_MAP')
            self.ends.append(self.ends[-1]+size);self.rows.append(self.rows[-1]+rows)
        m.done();need(self.ends[-1]==self.length,'E_MAP')
    def record(self,i):
        kind,start,end,digest=self.items[i]
        payload=self.remote.read(start,end)
        need(w.h(payload)==digest,'E_HASH')
        r=Reader(payload);need(r.byte()==kind and r.u()==1,'E_INDEX')
        codec,plain=r.byte(),r.u()
        need(codec in (0,1) and not (not i and codec),'E_CODEC')
        buf=bytes(r.blob());r.done()
        if codec==1:
            need(z.frame_content_size(buf)==plain and plain<=8<<20,'E_LENGTH')
            buf=z.ZstdDecompressor().decompress(buf,allow_extra_data=False)
        need(len(buf)==plain,'E_LENGTH')
        if kind==0x34:
            need(self.layout==1,'E_MAP');buf=columns.decode(buf)
        if not i:return buf
        need(len(buf)==self.ends[i]-self.ends[i-1],'E_MAP')
        if self.layout:
            need(i==len(self.items)-1 or buf.endswith(b'\n'),'E_MAP')
            if self.layout==1:
                rows=list(views.csv_rows(buf.decode()))
                need(all(len(row)==self.width for row in rows),'E_MAP')
            else:
                buf.decode();rows=list(lines(buf))
            need(len(rows)==self.rows[i]-self.rows[i-1],'E_MAP')
        return buf
    def whole(self):
        src=b''.join(self.record(i) for i in range(1,len(self.items)))
        need(len(src)==self.length and w.h(src)==self.digest,'E_HASH')
        if self.p==1:list(views.json_nodes(src.decode()))
        if self.p==2:columns.matrix(src)
        if self.p==3:src.decode()
        return src
    def span(self,start,stop):
        need(0<=start<stop<=self.length,'E_MAP')
        a=bisect.bisect_right(self.ends,start);b=bisect.bisect_left(self.ends,stop)
        buf=b''.join(self.record(i) for i in range(a,b+1))
        return buf[start-self.ends[a-1]:stop-self.ends[a-1]]
    def row(self,i):
        need(self.layout and 0<=i<self.rows[-1],'E_MAP')
        p=bisect.bisect_right(self.rows,i)
        buf=self.record(p)
        return list((csv_spans if self.layout==1 else lines)(buf))[i-self.rows[p-1]]

def select(wire):return Selected(Remote(wire),wire[-36:-4])
def large_csv():
    f=io.StringIO(newline='')
    wr=csv.writer(f,lineterminator='\r\n')
    for i in range(18000):
        h=w.h(w.u(i))
        wr.writerow((f'{i%1000:05d}',f'{i:06d}',f'{i%21}.{h[0]:03d}',h[1:8].hex(),
                     'review, pending\nsecond line' if i%17==0 else 'read by "station"',
                     'Edmonton · forêt · 🐈'))
    return f.getvalue().encode()
def large_text():
    return ''.join(f'Log {i:05d} · {w.h(w.u(i)).hex()[:26]} · observation repeated 🐈, café …\n' for i in range(18000)).encode()
def summary(xs):
    xs=sorted(xs)
    return {'mean':round(statistics.mean(xs),1),'p50':xs[(len(xs)-1)//2],'p95':xs[(95*len(xs)-1)//100],'max':xs[-1]}
def evaluate(label,src,p,layout):
    rows=list((csv_spans if p==2 else lines)(src))
    assert b''.join(rows)==src and len(rows)==18000
    base=w.archive(w.asset(1,p,MEDIA[p],src,1))
    results=[]
    for k in (4,16,64,256):
        chunks=parts(src,layout,1024*k)
        recs=list(physical(chunks,p,layout,6 if p==2 else 0))
        wire=w.archive(*recs)
        selected=select(wire);meta=selected.remote.bytes
        assert selected.whole()==src
        warm=[];calls=[]
        # The metadata is fetched once. Cold bytes below charge it to each query.
        for i in range(128):
            h=int.from_bytes(w.h(w.u(i))[:8],'big')
            old=selected.remote.bytes;count=len(selected.remote.requests)
            if p==2:
                j=h%len(rows)
                answer=selected.row(j)
                assert answer==rows[j]
                assert next(views.csv_rows(answer.decode()))[0]==f'{j%1000:05d}'
            else:
                start=h%(len(src)-255)
                assert selected.span(start,start+256)==src[start:start+256]
            warm.append(selected.remote.bytes-old);calls.append(len(selected.remote.requests)-count)
        results.append(dict(targetKiB=k,parts=len(chunks),archive=len(wire),metadata=meta,
                       cold=summary([meta+x for x in warm]),warm=summary(warm),coldCalls=summary([4+x for x in calls])))
        if k==16:(OUT/(label+'.itp')).write_bytes(wire)
    return dict(bytes=len(src),sha256=w.h(src).hex(),oneAssetZstd=len(base),probes=128,sizes=results)

def run():
    OUT.mkdir(exist_ok=True)
    data=(w.HERE/'data/seattle-weather.csv').read_bytes();rows=list(csv_spans(data))
    def trial(blocks,typed=True):
        recs=list(physical(blocks,2,1,6,typed))
        wire=w.archive(*recs)
        test=select(wire)
        assert test.whole()==data and test.row(0)==rows[0] and test.row(1461)==rows[-1]
        return wire,[x[0] for x in recs]
    split=[(rows[0],1),(b''.join(rows[1:]),len(rows)-1)]
    full,kinds=trial(split)
    (OUT/'seattle-split.itp').write_bytes(full)
    rs=list(physical(split,2,1,6,True))
    (OUT/'seattle-split-stream.itp').write_bytes(w.stream(*rs))
    srcs=[(1,'{"n":-1.20e+2,"🐈":["a\\\\b","\\u0061",42]}\r\n'.encode()),
          (2,'01,"é,🐈","x\r\ny"\r\n02,"y""z",🦊'.encode()),
          (3,'# heading · 🐈\r\ncafé\n\nfin'.encode())]
    splits=0
    for p,src in srcs:
        for i in range(1,len(src)):
            wire=w.archive(*physical([(src[:i],0),(src[i:],0)],p,0))
            r=select(wire)
            assert r.whole()==src and r.span(i-1,i+1)==src[i-1:i+1]
            splits+=1
        (OUT/f'split-{p}.itp').write_bytes(wire)
    # Check every two-piece record permutation failure using fresh physical digests.
    badmap={}
    def bad(name,wire,error):
        try:select(wire).whole()
        except ValueError as e:assert str(e)==error,(name,e,error)
        else:raise AssertionError(name)
        (OUT/('bad-'+name+'.itp')).write_bytes(wire);badmap[name]=error
    bad('counts',w.archive(*physical([(rows[0],2),split[1]],2,1,6)), 'E_MAP')
    bad('boundary',w.archive(*physical([(b'a,b',1),(b'c,d\n',1)],2,1,2)), 'E_MAP')
    bad('length',w.archive(*physical([(b'abc',0),(b'',0)],0,0)), 'E_MAP')
    bad('digest',w.archive(*physical(split,2,1,6,True,sourceHash=bytes(32))), 'E_HASH')
    bad('displaced',w.archive(rs[0],rs[2],rs[1]),'E_MAP')
    corrupt=bytearray(full);corrupt[select(full).items[-1][1]+8]^=1
    bad('part',bytes(corrupt),'E_HASH')
    assert select(bytes(corrupt)).row(0)==rows[0]  # did not verify second part
    wrong=bytearray(full);wrong[-8]^=1
    bad('root',bytes(wrong),'E_ROOT')
    report={'seattle':dict(splitHeaderBytes=len(full),kinds=kinds,plainParts=len(trial(split,False)[0]),
                  wholeTable=len(w.archive(w.record(0x33,columns.optimize(data),1,1))),
                  wholeAsset=len(w.archive(w.asset(1,2,MEDIA[2],data,1))),
                  sourceHash=w.h(data).hex()),
            'csv':evaluate('cells',large_csv(),2,1),'text':evaluate('text',large_text(),3,2),
            'splitEveryByte':splits,'refusals':badmap}
    w.save(OUT/'results.json',report)
    print(json.dumps(report))
if __name__=='__main__':run()
