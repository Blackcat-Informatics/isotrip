"""Rebuild the 0.3 examples. Trusted, bounded fixtures. Standard library only for --native.
No generic format reader, complete contract engine, network requests or external cache.
"""
import csv, hashlib, io, sys, json, tempfile, argparse
from pathlib import Path
from copy import deepcopy
sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parent
WIRE=ROOT/'wire-00-02'
def pin(x):return 'file-sha256:'+hashlib.sha256(x).hexdigest()
def dump(x):return (json.dumps(x,ensure_ascii=False,indent=2)+'\n').encode()
def write(path,x):path.write_bytes(x if isinstance(x,bytes) else dump(x))
def check(b,err='E_EVIDENCE'):
    if not b:raise ValueError(err)
def neg(call,code):
    try:call()
    except ValueError as e:
        if str(e)==code:return
        raise
    raise AssertionError('Accepted bad example, expected '+code)
def request(name,fr,to,route,scope,want,recover,methods,src,allow=(),pins=None):
    return dict(revision='0.3',id=name,route=route,**{'from':fr},to=to,scope=scope,
        requested=want,recover=recover,methods=methods,allowLoss=list(allow),input=pin(src),dependencies=[],pins=pins or {})
def response(req,out,kind=None,aux=(),lost=(),err=None,types=()):
    ret={k:req[k] for k in ['revision','id','route','from','to','scope','requested','recover','input']}
    ret.update(request=pin(dump(req)),status='refused' if err else 'committed',
        achieved=None if err else req['requested'],recovery=kind,
        commitment=None if err else pin(out),
        witnesses=[dict(role=r,format=f,commitment=pin(data)) for r,f,data in aux],
        losses=[dict(feature=x,count=None,location=None) for x in lost],exclusions=[],
        dependencies=[],types=list(types),check=None if err else ('forward' if kind=='irreversible' else 'inverse'),
        error=dict(code=err,record=None,offset=None) if err else None)
    return ret
def proof(req,res,src,out,aux):
    for k in ['revision','id','route','from','to','scope','requested','recover']:
        check(req[k]==res[k])
    check(res['input']==req['input']==pin(src) and res['request']==pin(dump(req)))
    check(res['status']=='committed' and res['achieved']==req['requested'] and res['error'] is None)
    check(res['commitment']==pin(out) and res['recovery'] in req['methods'])
    check({x['feature'] for x in res['losses']}<=set(req['allowLoss']))
    check(res['witnesses']==[dict(role=r,format=f,commitment=pin(data)) for r,f,data in aux])
def matrix(data):
    return list(csv.reader(io.StringIO(data.decode(),newline=''),strict=True))
def encode(rows,shape=None):
    if shape is None:shape=['csv-shape-1',[['1'*len(r),'crlf'] for r in rows]]
    check(shape[0]=='csv-shape-1' and len(rows)==len(shape[1]))
    output=[]
    for i,(fields,(bits,term)) in enumerate(zip(rows,shape[1])):
        check(len(bits)==len(fields) and set(bits)<=set('01') and (term!='none' or i==len(rows)-1))
        words=[]
        for cell,flag in zip(fields,bits):
            check(flag=='1' or not any(y in cell for y in [',','"','\n','\r']))
            words.append('"'+cell.replace('"','""')+'"' if flag=='1' else cell)
        output.append(','.join(words)+{'lf':'\n','crlf':'\r\n','none':''}[term])
    res=''.join(output).encode()
    check(matrix(res)==rows)
    return res
def restore(primary,kind,aux):
    rows=json.loads(primary)
    if kind=='intrinsic':return encode(rows)
    if kind=='residual':return encode(rows,json.loads(aux[0][2]))
    if kind=='archival':
        check(matrix(aux[0][2])==rows)
        return aux[0][2]
    raise ValueError('E_LOSS')
def native(out):
    original=b'"0011",+01.2\r\n7,"a,b"\n'
    rows=matrix(original)
    target=json.dumps(rows,separators=(',',':')).encode()
    shape=dump(['csv-shape-1',[['10','crlf'],['01','lf']]])
    write(out/'input.csv',original);write(out/'canonical.csv',encode(rows))
    write(out/'matrix.json',target);write(out/'shape.json',shape)
    check(encode(rows)!=original)
    for m in ['intrinsic','residual','archival','irreversible','refuse']:
        src=encode(rows) if m=='intrinsic' else original
        a=[('residual','csv-shape-1',shape)] if m=='residual' else [('archive','csv-rect',src)] if m=='archival' else []
        lost=['csv-syntax'] if m in ('irreversible','refuse') else []
        req=request(m,'csv-rect','json-matrix','csv-matrix-1','document','view','source',
              [m if m!='refuse' else 'intrinsic'],src,[] if m=='refuse' else lost)
        if m=='refuse':
            check(restore(target,'intrinsic',[])!=src and 'irreversible' not in req['methods'])
            res=response(req,None,lost=lost,err='E_LOSS')
            check(all(res[k] is None for k in ['achieved','recovery','commitment','check']))
        else:
            res=response(req,target,m,a,lost)
            proof(req,res,src,target,a)
            check(json.loads(target)==matrix(src))
            if m!='irreversible':check(restore(target,m,a)==src)
            else:neg(lambda:restore(target,m,a),'E_LOSS')
        write(out/(m+'.request.json'),req)
        write(out/(m+'.report.json'),res)
        if m=='residual':
            wrong=[('residual','csv-shape-1',shape.replace(b'crlf',b'lf'))]
            neg(lambda:proof(req,res,src,target,wrong),'E_EVIDENCE')
            neg(lambda:proof(req,res,src,target,[]),'E_EVIDENCE')
            neg(lambda:proof(req,res,src,target+b' ',a),'E_EVIDENCE')
            neg(lambda:proof(dict(req,allowLoss=['csv-syntax']),res,src,target,a),'E_EVIDENCE')
            check(restore(target,m,wrong)!=src)
    print('Native CSV to JSON without .itp: 4 recovery methods, 1 refusal, 4 mismatches rejected.')
def binary(out):
    sys.path.insert(0,str(WIRE))
    import build as b, bridge, gpd
    src=(WIRE/'query/annotated.itp').read_bytes()
    schema=hashlib.sha256((WIRE/'gpd/station.schema.json').read_bytes()).hexdigest()
    def read(blob):
        d=bridge.decode(blob); a=gpd.from_node(d)
        typed=gpd.validate(a,{1:schema})
        return d,a,typed
    d,a,t=read(src)
    # The lab has one ground assertion and two source assets.
    [[g,s,p,o]]=d['logical']['quads']
    assert g is None and s[0]==p[0]=='I' and o[0]=='L' and o[2]==b.XSD+'string'
    terms=[b.iri(s[1]),b.iri(p[1]),b.string(o[1])]
    def assets(rows):return [b.asset(k,*row,1) for k,row in enumerate(rows,1)]
    stream=b.stream(b.reset(),b.batch(terms,[],[[0,1,2,3]]),*assets(a))
    d2,a2,t2=read(stream)
    # Use only the decoded stream to regenerate the return path with fresh IDs.
    [[g2,s2,p2,o2]]=d2['logical']['quads']
    check(g2 is None)
    ret=b.archive(b.dt([b.string(o2[1]),b.iri(p2[1]),b.iri(s2[1])]),
                  b.group(1,0,[3],[2]),b.col(2,[1]),*assets(a2))
    d3,a3,t3=read(ret)
    def equal(d,a,t,dx,ax,tx):
        return d['logical']==dx['logical'] and a==ax and t==tx
    check(equal(d,a,t,d2,a2,t2) and equal(d2,a2,t2,d3,a3,t3) and equal(d,a,t,d3,a3,t3))
    check(ret!=src)
    types=[dict(asset='1',mapping='https://isotrip.dev/0.2/gpd-2007-v1',
                schemaHash=schema,sourceHash=b.h(a[0][2]).hex(),pin='external',check='validated',coverage='instance')]
    def issue(tag,fr,to,source,target):
        req=request(tag,fr,to,'itp-repack-1','unit','unit','unit',['intrinsic'],source,pins={'1':schema})
        res=response(req,target,'intrinsic',types=types)
        proof(req,res,source,target,[])
        write(out/(tag+'.request.json'),req);write(out/(tag+'.report.json'),res)
        return res
    left=issue('to-stream','itp-a','itp-s',src,stream)
    right=issue('to-archive','itp-s','itp-a',stream,ret)
    def adjacent(x,y):check(x['commitment']==y['input'] and x['to']==y['from'] and x['scope']==y['scope'] and x['achieved']==y['requested'],'E_CHAIN')
    adjacent(left,right)
    neg(lambda:adjacent(left,dict(right,input=pin(src))),'E_CHAIN')
    changed=b.archive(*assets(a)) # same bytes for both assets, but the review vanished
    dx,ax,tx=read(changed)
    check(ax==a and tx==t)
    neg(lambda:check(equal(d,a,t,dx,ax,tx),'E_LOSS'),'E_LOSS')
    neg(lambda:check(ret==src,'E_LOSS'),'E_LOSS')
    neg(lambda:check(len(a)==0,'E_LOSS'),'E_LOSS')
    neg(lambda:gpd.validate(a2,{1:'0'*64}),'E_BIND')
    def ledger(data):
        # This is a post-decode byte breakdown for the single checked Archive.
        n=int.from_bytes(data[-44:-36],'little')
        pos=8;items=[]
        def u():
            nonlocal pos
            v=shift=0
            while True:
                bb=data[pos];pos+=1;v|=(bb&127)<<shift
                if bb<128:return v
                shift+=7
        while pos<len(data)-44-n:
            start=pos;kind=u();key=u();codec=u();raw=u();sz=u()
            pos+=sz;items.append(dict(kind=f'{kind:02x}',key=key,codec=codec,raw=raw,stored=sz,extent=pos-start))
        check(pos==len(data)-44-n)
        return dict(header=8,records=items,directory=n,trailer=44)
    write(out/'to-stream.itp',stream);write(out/'to-archive.itp',ret)
    summary=dict(start=len(src),stream=len(stream),returned=len(ret),ledger=ledger(src),
                 equalUnit=True,equalWire=False,quads=len(d['logical']['quads']),assets=len(a),expectedNegativeChecks=5)
    write(out/'trip.json',summary)
    print('Binary Archive to Stream to Archive verified, 5 invalid claims/paths rejected.',summary)
def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--native',action='store_true')
    ap.add_argument('--generate',action='store_true')
    args=ap.parse_args()
    check(not sys.flags.optimize)
    with tempfile.TemporaryDirectory() as folder:
        out=Path(folder)
        native(out)
        if not args.native:binary(out)
        target=ROOT/'examples'
        if args.generate:target.mkdir(exist_ok=True)
        for p in out.iterdir():
            if args.generate:write(target/p.name,p.read_bytes())
            else:check(p.read_bytes()==(target/p.name).read_bytes(),p.name+' differs')
        print('Generated' if args.generate else 'Matched',len(list(out.iterdir())),'files')
if __name__=='__main__':main()

