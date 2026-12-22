"""Check the two-step station repack under Core 5.2. Fixed ground dataset only."""
import json
import sys
from pathlib import Path
from copy import deepcopy
sys.dont_write_bytecode = True
from exercise import ROOT, WIRE, request, response, proof, pin, dump, check, neg
sys.path.insert(0, str(WIRE))
import bridge, gpd

EX = ROOT / 'examples'
OUT = ROOT / 'chain'
tags = ('to-stream','to-archive')
schema = pin((WIRE / 'gpd/station.schema.json').read_bytes()).split(':')[1]
source = (WIRE / 'query/annotated.itp').read_bytes()
wire = [source] + [(EX / (tag+'.itp')).read_bytes() for tag in tags]
docs = [tuple((EX / (tag+'.'+s+'.json')).read_bytes() for s in ('request','report')) for tag in tags]
def unit(blob):
    parsed = bridge.decode(blob)
    assets = gpd.from_node(parsed)
    types = gpd.validate(assets,{1:schema})
    # The only supported input is a ground graph with one review assertion.
    logic = parsed['logical']
    check(not logic['names'] and len(logic['quads']) == 1)
    g,s,p,o = logic['quads'][0]
    check(g is None and s[0]=='I' and p[0]=='I' and o[0]=='L')
    check(len(assets)==2 and len(types)==1 and assets[0][0]==2 and assets[1][0]==4)
    return logic,assets,types

def references(ds):
    return [dict(request=pin(req), report=pin(rep)) for req,rep in ds]

def planned(ds):
    req = request('station-chain','itp-a','itp-a','itp-repack-1','unit','unit','unit',
                  ['intrinsic'],source,pins={'1':schema})
    req['parameters']={'via':[pin(r) for r,_ in ds]}
    return req

def verify(req,rep,ds,objects):
    check(len(ds)==2 and len(objects)==3,'E_CHAIN')
    check(req==planned(docs) and req['parameters']['via']==[pin(r) for r,_ in ds],'E_CHAIN')
    check(rep['steps']==references(ds),'E_CHAIN')
    check(req['input']==pin(objects[0]) and rep['commitment']==pin(objects[2]),'E_CHAIN')
    for i,(r,s) in enumerate(ds):
        step,report = json.loads(r),json.loads(s)
        check(report['input']==pin(objects[i]) and report['commitment']==pin(objects[i+1]),'E_CHAIN')
        check(step['from']==['itp-a','itp-s'][i] and step['to']==['itp-s','itp-a'][i],'E_CHAIN')
        check(step==request(tags[i],step['from'],step['to'],'itp-repack-1','unit','unit','unit',
              ['intrinsic'],objects[i],pins={'1':schema}),'E_CHAIN')
        check(r==dump(step) and report['request']==pin(r))
        proof(step,report,objects[i],objects[i+1],[])
    check([o[:8] for o in objects]==[b'ISOT\x00\x02'+bytes([mode,0]) for mode in (0,1,0)],'E_CHAIN')
    # The final unit is reconstituted from its own bytes with only the pin.
    final = unit(objects[2])
    middle = unit(objects[1])
    original = unit(objects[0])
    check(original==middle==final and objects[0]!=objects[2],'E_LOSS')
    verified = [dict(asset='1',mapping='https://isotrip.dev/0.2/gpd-2007-v1',
                  schemaHash=schema,sourceHash=pin(final[1][0][2]).split(':')[1],
                  pin='external',check='validated',coverage='instance')]
    for i,(r,s) in enumerate(ds):
        check(json.loads(s)==response(json.loads(r),objects[i+1],'intrinsic',types=verified))
    proof(req,rep,objects[0],objects[2],[])
    check(rep==dict(response(req,objects[2],'intrinsic',types=verified),steps=references(ds)))
    return True

if __name__=='__main__':
    check(not sys.flags.optimize)
    request_path=OUT/'repack.request.json'
    report_path=OUT/'repack.report.json'
    if sys.argv[1:]==['--generate']:
        OUT.mkdir(exist_ok=True)
        req=planned(docs)
        rep=response(req,wire[2],'intrinsic',types=json.loads(docs[-1][1])['types'])
        rep['steps']=references(docs)
        verify(req,rep,docs,wire)
        request_path.write_bytes(dump(req))
        report_path.write_bytes(dump(rep))
    req=json.loads(request_path.read_bytes())
    rep=json.loads(report_path.read_bytes())
    check(rep['request']==pin(request_path.read_bytes()))
    verify(req,rep,docs,wire)
    neg(lambda:verify(req,rep,docs[::-1],wire),'E_CHAIN')
    neg(lambda:verify(req,rep,docs[:1],wire),'E_CHAIN')
    neg(lambda:verify(req,rep,docs,[wire[0],wire[0],wire[2]]),'E_CHAIN')
    neg(lambda:verify(req,rep,[docs[0],(docs[1][0],docs[1][1]+b' ')],wire),'E_CHAIN')
    altered=deepcopy(rep)
    altered['steps'].reverse()
    neg(lambda:verify(req,altered,docs,wire),'E_CHAIN')
    print('Two-step unit repack checked end to end, 5 altered chains rejected')

