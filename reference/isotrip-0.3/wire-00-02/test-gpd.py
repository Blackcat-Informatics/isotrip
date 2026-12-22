"""Generate typed bindings and require exact T5 recovery, including original spellings."""
import sys, io, csv, json, base64, copy
sys.dont_write_bytecode=True
import build as b, lifting, views, columns, bridge
from gpd import *
out=b.HERE/'gpd'
out.mkdir(exist_ok=True)
T=['text'];I=['integer'];U64=['range','0','18446744073709551615']
F=['scaled','2','-999999','999999']
station=['sequence',['record',['station','!',T],['utc','!',['utc']],['temperature_c','!',F],
    ['humidity_pct','!',['range','0','100']],['site','!',['enum','north, exposed','south, sheltered']]]]
mixed=['sequence',['record',['id','!',U64],['flag','!',['boolean']],['memo','?',['nullable',T]],
    ['v','!',['choice',['bytes',['octets']],['ratio',['rational']],['series',['sequence',I]]]]]]
raw=b'[{"flag":true,"id":9007199254740993,"v":["bytes","AP8="]},'+ \
    b'{"id":18446744073709551615,"flag":false,"memo":null,"v":["ratio","-12/18"]},'+ \
    b'{"id":0,"flag":true,"memo":"","v":["series",[0,-42,999999999999999999999999999]]}]'
spell=['sequence',['record',['amount','!',F],['code','!',T]]]
spellraw=b'1.20,0011\r\n"+01.2",11\n-0.00,0000\n0,0'
media={1:'application/json',2:'text/csv',4:'application/json'}
metrics={};rejects={}
def assets(data,p,t):
    return [(p,media[p],data),(4,media[4],contract(data,p,t))]
def emit(name,data,p,t):
    rows=assets(data,p,t)
    v=validate(rows)[1]
    (out/(name+'.values.json')).write_bytes(enc(v).encode())
    (out/(name+'.contract.json')).write_bytes(rows[1][2])
    (out/(name+'.schema.json')).write_bytes(v[2].encode())
    (out/(name+'.nq')).write_bytes(views.expand(2,4,media[4],rows[1][2]))
    (out/(name+('.csv' if p==2 else '.json'))).write_bytes(data)
    a=b.asset(1,*rows[0],1)
    physical=b.record(0x33,columns.optimize(data),1,1) if p==2 else a
    binder=b.asset(2,*rows[1],1)
    metrics[name]=dict(schemaSHA256=v[1],source=len(data),rows=len(v[3]),
        sourceOnly=len(b.archive(a)),physicalOnly=len(b.archive(physical)),
        boundSource=len(b.archive(a,binder)),boundPhysical=len(b.archive(physical,binder)),
        typedView=len(enc(v).encode()))
    return rows,b.archive(physical,binder),v
fixtures=[(name,*emit(name,data,p,t)) for name,data,p,t in
    [('station',lifting.sample(),2,station),('mixed',raw,1,mixed),('spelling',spellraw,2,spell)]]
assert fixtures[0][-1][-1][42][0]==['0011']
vals=fixtures[-1][-1][-1]
assert vals[0][0]==vals[1][0]==['120'] and vals[2][0]==vals[3][0]==['0'] and vals[0][1]!=vals[1][1]
assert [r[2] for r in fixtures[1][-1][-1]]==[[],[None],['']]
assert fixtures[1][-1][-1][0][0]==['9007199254740993']
def refuse(label,rows,code,pins=None):
    try:validate(rows,pins)
    except ValueError as e:
        assert str(e)==code,(label,str(e))
        rejects[label]=code
    else:raise AssertionError(label)
    w=b.archive(*(b.asset(i,*a,1) for i,a in enumerate(rows,1)))
    recovered=from_node(bridge.decode(w))
    assert recovered==rows
    try:validate(recovered,pins)
    except ValueError as e:assert str(e)==code
    else:raise AssertionError('Wire admitted '+label)
    (out/('bad-'+label+'.itp')).write_bytes(w)
for name,s,t in [('negative',b'-1',U64),('overflow',b'18446744073709551616',U64),
    ('not-number',b'"1"',I),('exponent',b'1e0',F),('excess-scale',b'1.001',F),
    ('wrong-boolean',b'0',['boolean']),('bad-date',b'"2026-02-29T00:00:00Z"',['utc']),
    ('bad-padding',b'"Yf=="',['octets']),('bad-denominator',b'"5/0"',['rational']),
    ('bad-tag',b'["x",1]',['choice',['y',I]]),('no-member',b'{}',['record',['k','!',I]]),
    ('extra-field',b'{"z":1}',['record',['k','?',I]]),('null',b'null',I),
    ('duplicate-name',b'{"a":1,"\\u0061":2}',['record',['a','!',I]]),
    ('bad-enum',b'"B"',['enum','A'])]:refuse(name,assets(s,1,t),'E_TYPE')
for name,t in [('unknown',['float128']),('bad-scale',['scaled','39','0','1']),
  ('inverted',['range','1','0']),('duplicate-field',['record',['k','!',I],['k','?',I]]),
  ('ambiguous-null',['nullable',['nullable',I]]),('number-param',['scaled',2,'0','1'])]:
    refuse(name,assets(b'0',1,t),'E_SCHEMA')
refuse('csv-shape',assets(b'1\n',2,spell),'E_TYPE')
refuse('csv-optional',assets(b'1\n',2,['sequence',['record',['k','?',I]]]),'E_SCHEMA')
rows=fixtures[-1][1]
def change(i,x):
    a=json.loads(rows[1][2]);a[i]=x
    return rows[:1]+[(4,media[4],enc(a).encode())]
refuse('slot',change(1,'2'),'E_SCHEMA')
refuse('edition',change(0,'gpd-next'),'E_SCHEMA')
refuse('hash',change(4,'0'*64),'E_BIND')
refuse('source-profile',change(2,'1'),'E_BIND')
refuse('stale',[(2,media[2],spellraw+b'\n'),rows[1]],'E_BIND')
refuse('second',rows+rows[1:],'E_BIND')
refuse('caller-pin',rows,'E_BIND',{1:'0'*64})
refuse('removed',rows[:1],'E_BIND',{1:fixtures[-1][-1][1]})
for name,rows,wire,v in fixtures:
    (out/(name+'.itp')).write_bytes(wire)
    recovered=inverse(read(enc(v).encode()))
    assert validate(recovered)=={1:v}
    (out/(name+'.representative.json')).write_bytes(recovered[0][2])
    decoded=bridge.decode(wire)
    assert from_node(decoded)==rows
    a=bridge.t5(decoded)
    for ext,payload,back in [('csv',bridge.csv_bytes(a),lambda x:list(csv.reader(io.StringIO(x.decode(),newline=''),strict=True))),
                 ('json',enc(a).encode(),json.loads)]:
        (out/(name+'.t5.'+ext)).write_bytes(payload)
        readback=from_node(bridge.decode(bridge.from_rows(back(payload))))
        assert readback==rows and validate(readback,{1:v[1]})=={1:v}
b.save(out/'results.json',dict(positive=metrics,roundtrips=6,typedInverses=3,refusals=rejects,
    externalPins={'caller-pin':'0'*64,'removed':fixtures[-1][-1][1]}))
print('GPD:',metrics,'6 round trips, expected refusals',len(rejects))

