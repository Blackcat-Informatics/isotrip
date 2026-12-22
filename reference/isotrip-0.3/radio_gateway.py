"""Bounded Radio-1 / Archive / Stream integration demonstration. Uses the pinned wire-kit fixtures.
The transport assertions and the trusted pins in this lab are supplied externally by the test.
"""
from pathlib import Path
import sys, argparse, json, hashlib, tempfile, random, subprocess, ctypes as c, os
sys.dont_write_bytecode=True
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE/'wire-00-02'))
import build as b, gpd, bridge
def ck(ok,code='E_CONTEXT'):
    if not ok:raise ValueError(code)
def rej(fn,code):
    try:fn()
    except ValueError as e:assert str(e)==code,(str(e),code)
    else:raise AssertionError('Expected '+code)
def data(a):return gpd.enc(a).encode()
def digest(raw):return hashlib.sha256(raw).hexdigest()
def code(t):
    k=t[0]
    if k=='boolean':return 0,1
    if k=='enum':return 0,len(t)-2
    ck(k in ('range','scaled') and (k!='scaled' or int(t[1])<=9),'E_SCHEMA')
    l,h=map(int,t[-2:]);ck(-(2**31)<=l<=h<=2**32-1 and h-l<2**32,'E_SCHEMA')
    return l,h-l
def decode_context(raw,trust):
    ck(digest(raw)==trust)
    ver,device,flow,epoch,slot,units,sh,s=gpd.read(raw)
    ck(ver=='radio-1' and all(type(x)==str and x for x in (device,flow,epoch,slot,sh,s)))
    ck(str(int(slot))==slot and 0<=int(slot)<64 and digest(s.encode())==sh)
    t=gpd.read(s.encode());gpd.declarations(t)
    ck(t[0]=='record' and 1<=len(t)-1<=32 and all(i[1]=='!' for i in t[1:]),'E_SCHEMA')
    ck(len(units)==len(t)-1 and all(type(u)==str and u for u in units),'E_SCHEMA')
    return int(slot),[code(i[2]) for i in t[1:]],t
def pack(slot,seq,maxs,offsets):
    ck(0<=slot<=63 and 0<=seq<=255 and len(maxs)==len(offsets))
    word=pos=0
    for m,v in zip(maxs,offsets):
        ck(0<=v<=m<1<<32,'E_TYPE')
        word|=v<<pos;pos+=m.bit_length()
    return bytes([slot,seq])+word.to_bytes((pos+7)//8,'little')
def unpack(pkt,slot,maxs):
    ck(len(pkt)>=2,'E_LENGTH');ck(pkt[0]<64,'E_FLAGS');ck(pkt[0]==slot)
    ck(len(pkt)==2+(sum(m.bit_length() for m in maxs)+7)//8,'E_LENGTH')
    word=int.from_bytes(pkt[2:],'little')
    offsets=[]
    for m in maxs:
        w=m.bit_length()
        v=word&((1<<w)-1)
        ck(v<=m,'E_TYPE')
        offsets.append(v);word>>=w
    ck(word==0,'E_PADDING')
    return pkt[1],offsets
def ingest(pkt,raw,trust,flow,integrity,mtu=130):
    ck(integrity,'E_BEARER')
    sl,params,schema=decode_context(raw,trust)
    d=gpd.read(raw);ck(d[1:4]==flow)
    ck(len(pkt)<=mtu,'E_LIMIT')
    seq,values=unpack(pkt,sl,[m for _,m in params])
    tree=[]
    for v,field,(lo,_) in zip(values,schema[1:],params):
        t=field[2]
        val=bool(v) if t[0]=='boolean' else t[1+v] if t[0]=='enum' else str(lo+v)
        tree.append([val])
    view=['gpd-2007-v1',d[-2],d[-1],tree]
    rows=gpd.inverse(view)
    rows.append((1,'application/json',data(['radio-meta-1',raw.decode(),str(seq)])))
    return rows
def invert(rows,trust):
    ck(len(rows)==3 and rows[2][:2]==(1,'application/json'))
    tag,raw,seq=gpd.read(rows[2][2]);ck(tag=='radio-meta-1' and str(int(seq))==seq)
    slot,params,t=decode_context(raw.encode(),trust)
    d=gpd.read(raw.encode())
    view=gpd.validate(rows,{1:d[-2]})[1];ck(view[2]==d[-1])
    offsets=[]
    for (v,),field,(lo,_) in zip(view[3],t[1:],params):
        a=field[2]
        offsets.append(int(v) if a[0]=='boolean' else a[1:].index(v) if a[0]=='enum' else int(v)-lo)
    return pack(slot,int(seq),[m for l,m in params],offsets)
# Independent fixture policy. Neither an embedded descriptor nor an incoming
# control document supplies the trusted association or permission to transmit.
TRUST='c953f01b4b09a8a73af7a6a52dc556062f97fe7b3f6690ecaa9063a2f1542195'
SCHEMA='fb788de489c0f3461f891a225bd745ee476504a5faa974fda7198014dbedfe91'
FLOW=['urn:device:11','urn:flow:env','7']
EXCLUDED=[dict(feature='source-bytes',count='3',location='assets/1-3'),
          dict(feature='wire',count='1',location='file')]

def inspect_observation(packet,archive,context,emit_sequence=None):
    # Simulate the externally authorized, error-checked seven-byte bearer.
    observed=ingest(packet,context,TRUST,FLOW,True,7)
    ck(archive[:8]==b.A,'E_EVIDENCE')
    decoded=bridge.decode(archive)
    ck(decoded['logical']==dict(names=[],quads=[]),'E_EVIDENCE')
    rows=gpd.from_node(decoded)
    ck([a[:2] for a in rows]==[(1,'application/json'),(4,'application/json'),(1,'application/json')],'E_EVIDENCE')
    typed=gpd.validate(rows,{1:SCHEMA})[1]
    ck(typed==gpd.validate(observed,{1:SCHEMA})[1],'E_EVIDENCE')
    ck(typed[3]==[['334'],['850'],['3310'],['alert'],[True]],'E_EVIDENCE')
    tag,text,sequence=gpd.read(rows[2][2])
    ck(tag=='radio-meta-1' and text.encode()==context and digest(context)==TRUST,'E_CONTEXT')
    ck(type(sequence)==str and sequence.isascii() and sequence.isdecimal() and
       len(sequence)<=3 and str(int(sequence))==sequence and int(sequence)<=255,'E_EVIDENCE')
    witness=bytes([int(sequence)])
    restored=invert(rows,TRUST)
    if emit_sequence is None:
        ck(witness==packet[1:2] and restored==packet,'E_EVIDENCE')
        ck(observed==rows,'E_EVIDENCE') # collection uses the exact representative
    else:
        # External test policy permits this particular sequence on a fresh
        # synthetic bearer. The typed observation does not contain the counter.
        ck(packet==restored[:1]+bytes([emit_sequence])+restored[2:],'E_EVIDENCE')
    binding=dict(asset='1',mapping='https://isotrip.dev/0.2/gpd-2007-v1',
                 schemaHash=SCHEMA,sourceHash=digest(rows[0][2]),pin='external',
                 check='validated',coverage='instance')
    return witness,binding

def evidence(folder,generate=False):
    # This verifier accepts just the two fixture contracts and exact artifacts.
    import exercise as ex
    root=HERE/'radio'/'evidence'
    if generate:root.mkdir(exist_ok=True)
    packet=(folder/'reading.bin').read_bytes()
    archive=(folder/'radio-archive.itp').read_bytes()
    context=(folder/'radio-context.json').read_bytes()
    witness,binding=inspect_observation(packet,archive,context)
    assert witness==bytes([42])
    dependencies=['context:'+TRUST]
    for collect in (True,False):
        route='radio-collect-1' if collect else 'radio-emit-1'
        src,dst,fr,to=(packet,archive,'radio-1','itp-a') if collect else (archive,packet,'itp-a','radio-1')
        recover,method=('wire','residual') if collect else ('typed','intrinsic')
        req=ex.request(route,fr,to,route,'observation','typed',recover,[method],src,pins={'1':SCHEMA})
        req['dependencies']=dependencies
        aux=[('residual','radio-sequence-1',witness)] if collect else []
        report=ex.response(req,dst,method,aux,types=[binding])
        report['dependencies']=dependencies
        if not collect:report['exclusions']=EXCLUDED
        a=root/(route+'.request.json')
        bfile=root/(route+'.report.json')
        if generate:
            a.write_bytes(ex.dump(req))
            bfile.write_bytes(ex.dump(report))
        def verify(request_bytes,report_bytes,source,target):
            q,r=gpd.read(request_bytes,'E_EVIDENCE'),gpd.read(report_bytes,'E_EVIDENCE')
            ck(q==req and r['request']==ex.pin(request_bytes),'E_EVIDENCE')
            ck(q['input']==r['input']==ex.pin(source) and r['commitment']==ex.pin(target),'E_EVIDENCE')
            ck(r['dependencies']==dependencies and q['pins']=={'1':SCHEMA},'E_EVIDENCE')
            ck(r['recovery']==method and r['check']=='inverse' and r['achieved']=='typed','E_EVIDENCE')
            ck(r['exclusions']==([] if collect else EXCLUDED) and not r['losses'],'E_EVIDENCE')
            ck(r==report,'E_EVIDENCE')
            datagram,unit=(source,target) if collect else (target,source)
            octet,decl=inspect_observation(datagram,unit,context,None if collect else 42)
            expected=[dict(role='residual',format='radio-sequence-1',commitment=ex.pin(octet))] if collect else []
            ck(r['witnesses']==expected and r['types']==[decl],'E_EVIDENCE')
        q,r=a.read_bytes(),bfile.read_bytes()
        verify(q,r,src,dst)
        rej(lambda:verify(q+b' ',r,src,dst),'E_EVIDENCE')
        rej(lambda:verify(q,r,src+b' ',dst),'E_EVIDENCE')
        rej(lambda:verify(q,r,src,dst+b' '),'E_EVIDENCE')
        bad_pin=ex.dump(dict(req,pins={'1':'0'*64}))
        rej(lambda:verify(bad_pin,ex.dump(dict(report,request=ex.pin(bad_pin))),src,dst),'E_EVIDENCE')
        mismatches=[dict(dependencies=[]),dict(types=[dict(binding,pin='embedded')]),
                    dict(recovery='intrinsic' if collect else 'residual'),
                    dict(witnesses=[]) if collect else dict(exclusions=[]),
                    dict(witnesses=[dict(role='residual',format='radio-sequence-1',commitment=ex.pin(b'42'))])]
        for change in mismatches:
            rej(lambda:verify(q,ex.dump(dict(report,**change)),src,dst),'E_EVIDENCE')
    # The altered sequence still represents the same typed reading. It cannot
    # discharge the original packet-byte recovery obligation.
    changed=packet[:1]+bytes([43])+packet[2:]
    rej(lambda:inspect_observation(changed,archive,context),'E_EVIDENCE')
    assert inspect_observation(changed,archive,context,43)[1]==binding
    print('Two radio evidence pairs verified. 18 evidence mismatches and a changed sequence refused.')

def c_comparison(d):
    # Independent bit-at-a-time C implementation versus Python whole-word packing.
    lib=d/'test.so'
    subprocess.run([os.environ.get('CC','cc'),'-std=c99','-Os','-shared','-fPIC',str(HERE/'radio'/'isotrip_radio.c'),'-o',str(lib)],check=True)
    obj=c.CDLL(str(lib));B=c.c_uint8;U=c.c_uint32;N=c.c_size_t;P=c.POINTER
    class Schema(c.Structure):
        _fields_=[('slot',B),('count',N),('maxima',P(U))]
    enc=obj.itp_radio_encode;enc.argtypes=[P(Schema),B,P(U),N,P(B),N,P(N)]
    dec=obj.itp_radio_decode;dec.argtypes=[P(Schema),P(B),N,P(B),P(U),N]
    r=random.Random(43)
    for i in range(2048):
        n=r.randrange(1,33);mx=[r.getrandbits(r.randrange(33)) for j in range(n)]
        values=[r.randint(0,m) for m in mx]
        sl,seq=r.randrange(64),r.randrange(256)
        schema=Schema(sl,n,(U*n)(*mx));raw=(B*130)();length=N()
        assert enc(c.byref(schema),seq,(U*n)(*values),n,raw,130,c.byref(length))==0
        wire=pack(sl,seq,mx,values)
        assert bytes(raw[:length.value])==wire
        dest=(U*n)();id_=B()
        assert dec(c.byref(schema),raw,len(wire),c.byref(id_),dest,n)==0
        assert (id_.value,list(dest))==unpack(wire,sl,mx)==(seq,values)
    print('2,048 independent C and Python offset comparisons passed')
def run(out):
    fields=[['temperature','!',['scaled','1','-400','1250']],['humidity','!',['scaled','1','0','1000']],
            ['battery','!',['range','0','6000']],['state','!',['enum','idle','ok','alert','service']],['active','!',['boolean']]]
    s=data(['record',*fields])
    flow=['urn:device:11','urn:flow:env','7']
    context=data(['radio-1',*flow,'5',['Cel','%','mV','1','1'],digest(s),s.decode()])
    trust=digest(context)
    slot,params,t=decode_context(context,trust)
    mx=[m for l,m in params]
    pkt=pack(slot,42,mx,[734,850,3310,2,1])
    assert pkt.hex()=='052ade92da9d19'
    assert pack(0,255,[1,3,255],[1,2,19]).hex()=='00ff9d00'
    assert pack(63,0,[0],[0]).hex()=='3f00'
    rows=ingest(pkt,context,trust,flow,True,7)
    assert json.loads(rows[0][2])==dict(temperature=33.4,humidity=85.0,battery=3310,state='alert',active=True)
    for name,raw in [('radio-context.json',context),('reading.bin',pkt),('reading.json',rows[0][2])]:
        (out/name).write_bytes(raw)
    recs=[b.asset(i,*a,1) for i,a in enumerate(rows,1)]
    results={}
    for name,carrier in [('archive',b.archive),('stream',b.stream)]:
        data_=carrier(*recs)
        (out/('radio-'+name+'.itp')).write_bytes(data_)
        back=gpd.from_node(bridge.decode(data_));assert rows==back and invert(back,trust)==pkt
        results[name]=len(data_)
    for bad,err in [(pkt[:-1],'E_LENGTH'),(pkt+b'\x00','E_LENGTH'),(b'\xc5'+pkt[1:],'E_FLAGS'),
          (b'\x04'+pkt[1:],'E_CONTEXT'),(pkt[:-1]+b'\xf9','E_PADDING'),(pkt[:2]+b'\xff\xff'+pkt[4:],'E_TYPE')]:
        rej(lambda:ingest(bad,context,trust,flow,True),err)
    rej(lambda:ingest(pkt,context,trust,flow,False),'E_BEARER')
    rej(lambda:ingest(pkt,context,trust,flow[:2]+['8'],True),'E_CONTEXT')
    rej(lambda:ingest(pkt,context+b' ',trust,flow,True),'E_CONTEXT')
    rej(lambda:ingest(pkt,context,trust,flow,True,6),'E_LIMIT')
    flipped=pkt[:2]+bytes([pkt[2]^1])+pkt[3:]
    assert ingest(flipped,context,trust,flow,True)[0][2]!=rows[0][2] # deliberately false external assurance
    result=dict(contextSHA256=trust,contextBytes=len(context),schemaSHA256=digest(s),applicationBytes=len(pkt),
          packet=pkt.hex(),payloadBits=37,readingBytes=len(rows[0][2]),**results,refusals=10,
          undetectedChangedValueIfIntegrityIsFalselyReported=True)
    (out/'radio.json').write_text(json.dumps(result,indent=2)+'\n')
    print(result)
if __name__=='__main__':
    arg=argparse.ArgumentParser();arg.add_argument('--generate',action='store_true');arg.add_argument('--no-cc',action='store_true')
    opts=arg.parse_args();assert not sys.flags.optimize
    with tempfile.TemporaryDirectory() as folder:
        out=Path(folder)
        run(out)
        for p in out.iterdir():
            frozen=HERE/'examples'/p.name
            if opts.generate:frozen.write_bytes(p.read_bytes())
            else:assert frozen.read_bytes()==p.read_bytes()
        evidence(out,opts.generate)
        if not opts.no_cc:c_comparison(out)

