"""isotrip 0.2 anchor-v1 experiment. Run python3 identity.py with Node 24+.

The hidden lineage label exists only in the scenario generator and scoring
oracle. Matching sees the two serialized assets and an authority decision.
This in-memory experiment uses fixed field conventions and fixture IRIs.
"""
from collections import Counter, defaultdict
from dataclasses import dataclass, replace
import base64, csv, io, json, subprocess, sys
sys.dont_write_bytecode = True
import build as b
import views

OUT = b.HERE / "identity"
DOC = 'urn:example:field-notebook'
BASE = views.BASE
MEDIA = {1: 'application/json', 2: 'text/csv'}
V = BASE + 'v#'
N = 128

def check(ok):
    if not ok:
        raise ValueError("E_ANCHOR")

@dataclass(frozen=True)
class Row:
    key: str
    generation: str
    target: str
    value: tuple
    witness: tuple
    issue: str = ''
    claimed_keys: tuple = ()

def rows(p, source, slot):
    check(p in MEDIA)
    # Confirm strict profile admission and graph construction on each side.
    nq = views.expand(slot, p, MEDIA[p], source)
    a = BASE + 'a/' + str(slot) + '/' + b.h(source).hex()
    text = source.decode('utf-8')
    result = []
    if p == 2:
        for i, cells in enumerate(views.csv_rows(text)):
            check(len(cells) >= 3)
            result.append(Row(cells[0], cells[1], f'{a}/r/{i}/c/2',
                              ('string',cells[2]), tuple(cells),
                              '' if cells[0] and cells[1] else 'unresolved'))
    else:
        events = list(views.json_nodes(text))
        check(events[0][3] == 'array')
        objects = {}
        for i,(parent,_,name,kind,val) in enumerate(events[1:], 1):
            if parent == 0:
                check(kind == 'object')
                objects[i] = []
            else:
                check(parent in objects and kind not in ('array','object'))
                objects[parent].append((name,kind,val,i))
        for fields in objects.values():
            idx = defaultdict(list)
            for key,kind,value,i in fields:
                idx[key].append((kind,value,i))
            def identifier(name):
                return idx[name][0][1] if idx[name] and idx[name][0][0]=='string' else ''
            key, generation = identifier('id'), identifier('generation')
            issue = 'ambiguous' if any(len(x)>1 for x in idx.values()) else ''
            if not issue and (not key or not generation or 'value' not in idx):
                issue = 'unresolved'
            kind, val, i = idx['value'][0] if idx['value'] else ('',None,0)
            result.append(Row(key,generation,f'{a}/j/{i}',(kind,val),
                              tuple(x[:3] for x in fields),issue,
                              tuple(v for kind,v,_ in idx['id'] if kind=='string' and v)))
    # The sample matrix uses profile-owned occurrence IRIs, not byte positions.
    nodes = set(x.split(b'>',1)[0][1:] for x in nq.split(b'\n') if x)
    check(all(r.target.encode() in nodes for r in result if not r.issue))
    return a, result

def anchor(doc,p,r):
    return BASE + 'anchor/' + b.h(b'ISOT-A1' + b.t(doc) + b.byte(p)
                                  + b.t(r.key) + b.t(r.generation)).hex()

def index(rs):
    table = defaultdict(list)
    for i,r in enumerate(rs):
        # Consider every ID in a malformed object, including non-first keys.
        for key in set(r.claimed_keys or (r.key,)):
            if key: table[key].append(i)
    return table

def compare(old, new, *, trusted):
    check(trusted)
    previous, following = index(old), index(new)
    unknown = any(not r.key for r in new)
    for i,x in enumerate(old):
        options = following.get(x.key, [])
        if x.issue or len(previous[x.key]) != 1:
            yield 'ineligible', None
        elif len(options)>1:
            yield 'ambiguous', None
        elif not options:
            yield 'unresolved' if unknown else 'absent', None
        else:
            j = options[0]
            y = new[j]
            if y.issue:
                yield y.issue, None
            elif x.generation != y.generation:
                yield 'replaced', None
            elif x.witness != y.witness:
                yield 'changed', None
            else:
                yield 'unchanged', j

def overlay(doc,p,prior,next_,*,trusted):
    # Inputs are validated prior/new (asset IRI, rows) pairs from rows().
    a,old = prior
    c,new = next_
    check(a != c)
    w = BASE+'comparison/'+b.h(b'ISOT-C1'+b.t(doc)+b.byte(p)+b.t(a)+b.t(c)).hex()
    result = []
    def add(s,pred,o,literal=False):
        result.append([b.I(w),b.I(s),b.I(V+pred),b.L(o) if literal else b.I(o)])
    add(w,'document',doc)
    add(w,'priorAsset',a)
    add(w,'nextAsset',c)
    for x,(status,j) in zip(old,compare(old,new,trusted=trusted)):
        if status == 'ineligible': continue
        subject = anchor(doc,p,x)
        add(subject,'priorOccurrence',x.target)
        add(subject,'outcome',status,True)
        if j is not None: add(subject,'nextOccurrence',new[j].target)
    return result

def validate(actual, expected):
    canon=lambda qs:{json.dumps(q,separators=(',',':')) for q in qs}
    check(canon(actual)==canon(expected))

@dataclass(frozen=True)
class Item:
    # uid is never serialized.
    uid: str
    key: str
    gen: str
    value: str
    context: str

def original(n=N):
    return [Item(str(i), f'{i:05}', '1', f'v{i%4}' if i<n//2 else f'V{i}',
                 'été, field' if i%2 else 'line\n2') for i in range(n)]

def raw(p, data, reformatted=False):
    if p==2:
        out=io.StringIO(newline='')
        writer=csv.writer(out,lineterminator='\n' if reformatted else '\r\n',
                          quoting=csv.QUOTE_ALL if reformatted else csv.QUOTE_MINIMAL)
        writer.writerows((x.key,x.gen,x.value,x.context) for x in data)
        return out.getvalue().encode()
    obj=[{'id':x.key,'generation':x.gen,'value':x.value,'context':x.context} for x in data]
    return json.dumps(obj,ensure_ascii=reformatted,indent=2 if reformatted else None,
                      separators=(',',':')).encode()

def scenarios(base):
    # Deliberately independent transitions. Each starts with the same old rows.
    x = list(base)
    yield 'reformat', x, True
    yield 'reverse', x[::-1], False
    yield 'rotate', x[23:]+x[:23], False
    yield 'insert', [Item('extra','X','1','v0','edit')]+x, False
    yield 'remove', [r for i,r in enumerate(x) if i%4], False
    yield 'edit-value', [replace(r,value=r.value+'!') if i%4==0 else r for i,r in enumerate(x)], False
    yield 'edit-context', [replace(r,context='new') if i%4==0 else r for i,r in enumerate(x)], False
    yield 'twin', [u for i,r in enumerate(x) for u in ([r,replace(r,uid='twin'+r.uid)] if i%4==0 else [r])], False
    yield 'duplicate-key', x+[replace(r,uid='conflict'+r.uid,value='different') for r in x[::4]], False
    yield 'missing-id', [replace(r,key='') if i%4==0 else r for i,r in enumerate(x)], False
    yield 'missing-generation', [replace(r,gen='') if i%4==0 else r for i,r in enumerate(x)], False
    yield 'recycle-key', [replace(r,uid='new'+r.uid,gen='2') if i%4==0 else r for i,r in enumerate(x)], False

def truth(xs,ys):
    # Did the same actual entity survive with the same reviewed value AND context?
    # Treat missing identifiers and twins as real possible matches in the oracle.
    dest = {r.uid:(i,r.value,r.context) for i,r in enumerate(ys)}
    check(len(dest)==len(ys))
    labels=[]
    for r in xs:
        j,v,c=dest.get(r.uid,(None,None,None))
        labels.append(j if (r.value,r.context)==(v,c) else None)
    return labels

def digest_match(before,after,attribute):
    def key(r):
        return b.h(json.dumps(getattr(r,attribute),separators=(',',':')).encode())
    old=Counter(map(key,before)); new=defaultdict(list)
    for j,r in enumerate(after): new[key(r)].append(j)
    return [new[k][0] if old[k]==1 and len(new[k])==1 else None for k in map(key,before)]

def scores(expected, actual):
    ok=sum(a==e and e is not None for e,a in zip(expected,actual,strict=True))
    attempts=sum(a is not None for a in actual)
    positives=sum(e is not None for e in expected)
    return Counter(opportunities=len(actual),eligible=positives,proposed=attempts,
                   correct=ok,unsafe=attempts-ok,missed=positives-ok,
                   abstentions=len(actual)-attempts)

def report(counts):
    return dict(counts, precision=round(counts['correct']/counts['proposed'],6) if counts['proposed'] else None,
                recall=round(counts['correct']/counts['eligible'],6) if counts['eligible'] else None)

def bench():
    base=original()
    totals=defaultdict(Counter)
    by_case={}
    outcomes=Counter()
    for p in (1,2):
        _,old=rows(p,raw(p,base),1)
        for name,items,formatted in scenarios(base):
            _,new=rows(p,raw(p,items,formatted),2)
            expected=truth(base,items)
            matches=list(compare(old,new,trusted=True))
            outcomes.update(status for status,_ in matches)
            results={
                'position':[i if i<len(new) else None for i in range(len(old))],
                'unique_value_hash':digest_match(old,new,'value'),
                'unique_whole_row_hash':digest_match(old,new,'witness'),
                'anchor_v1':[j for _,j in matches]
            }
            key=f'{p}/{name}'; by_case[key]={}
            for method,predictions in results.items():
                counts=scores(expected,predictions)
                totals[method].update(counts)
                by_case[key][method]=report(counts)
    check(totals['anchor_v1']['unsafe']==0)
    return {'rows_per_source':N,'transitions':len(by_case),
            'totals':{m:report(c) for m,c in totals.items()},
            'outcomes':dict(outcomes),'cases':by_case}

def wire_example(p):
    items=original(6)
    new=[items[3],replace(items[0],gen='2',uid='other'),replace(items[1],value='edited'),
         items[2],replace(items[2],uid='duplicate'),replace(items[4],gen='')]
    left, right = raw(p,items),raw(p,new)
    a,c=rows(p,left,1),rows(p,right,2)
    expected=overlay(DOC,p,a,c,trusted=True)
    # The review remains exactly on old row 3 despite its unambiguous successor.
    claim=[None,b.I(a[1][3].target),b.I('urn:review'),b.L('Checked in revision one')]
    quads=expected+[claim]
    terms=[]; ids={}
    def intern(term):
        if term is None: return 0
        t=tuple(term)
        if t not in ids:
            terms.append(b.iri(t[1]) if t[0]=='I' else b.string(t[1]))
            ids[t]=len(terms)
        return ids[t]
    refs=[[intern(t) for t in q] for q in quads]
    wire=b.stream(b.reset(),b.batch(terms,[],refs,1),
                  b.asset(1,p,MEDIA[p],left,1),b.asset(2,p,MEDIA[p],right,1))
    js="""import {decode} from './verify.mjs'; import {readFileSync} from 'node:fs';
          console.log(JSON.stringify(decode(readFileSync(0))))"""
    got=json.loads(subprocess.check_output(['node','--input-type=module','-e',js],input=wire,cwd=b.HERE))
    check(got['assetRows']==[[str(i),str(p),MEDIA[p],base64.b64encode(payload).decode()]
                             for i,payload in enumerate([left,right],1)])
    actual=got['logical']['quads']
    validate(actual,quads)
    check([x for x in actual if not x[0]]==[claim])
    check(set(x[3][1] for x in expected if x[2]==b.I(V+'outcome'))==
          {'unchanged','changed','replaced','absent','unresolved','ambiguous'})
    name='csv' if p==2 else 'json'
    (OUT/(name+'.itp')).write_bytes(wire)
    b.save(OUT/(name+'-overlay.json'),quads)
    return dict(wire_bytes=len(wire),wire_sha256=b.h(wire).hex(),comparison_graph=expected[0][0][1],
                explicit_quads=len(quads),matched_key=items[3].key,matched_anchor=anchor(DOC,p,a[1][3]),
                old_target=a[1][3].target,new_target=c[1][0].target)

def controls():
    base=original(2)
    old=rows(1,raw(1,base),1)
    def outcome(src):
        return list(compare(old[1],rows(1,src,2)[1],trusted=True))[0][0]
    check(outcome(b'[{"id":"00000","generation":"1","value":0,"value":1}]')=='ambiguous')
    check(outcome(b'[{"id":"00000","generation":"1","value":0,"id":"other"}]')=='ambiguous')
    check(outcome(b'[{"id":"00000","generation":"1"}]')=='unresolved')
    check(outcome(b'[{"id":"00000","generation":"1","value":1},{"id":"other","id":"00000"}]')=='ambiguous')
    check(outcome(b'[{"generation":"1","value":"v0"}]')=='unresolved')
    check(outcome(b'[{"id":"00000","generation":"1","value":null}]')=='changed')
    check(outcome(b'[]')=='absent')
    def numeric(token):
        return rows(1,('[{"id":"i","generation":"a","value":'+token+'}]').encode(),1)[1]
    check(list(compare(numeric('1'),numeric('1.0'),trusted=True))==[('changed',None)])
    check(list(compare(numeric('1'),numeric('"1"'),trusted=True))==[('changed',None)])
    def refuses(f):
        try: f()
        except ValueError as e:
            check(str(e)=='E_ANCHOR')
            return
        raise AssertionError("Expected E_ANCHOR")
    new=rows(1,raw(1,base[::-1]),2)
    expected=overlay(DOC,1,old,new,trusted=True)
    refuses(lambda:overlay(DOC,1,old,new,trusted=False))
    refuses(lambda:validate(expected[:-1],expected))
    refuses(lambda:validate(expected,overlay('urn:other',1,old,new,trusted=True)))
    refuses(lambda:rows(3,b'same\nsame\n',1))
    refuses(lambda:rows(1,b'[{"id":"k","generation":"1","value":[1]}]',1))
    check(anchor(DOC,1,old[1][0])!=anchor(DOC,2,old[1][0]))
    check(anchor(DOC,1,old[1][0])==anchor(DOC,1,new[1][1]))
    check(list(compare(old[1]+old[1],new[1],trusted=True))==[('ineligible',None)]*4)
    # Deliberately violate the issuer promise. No content-only method can see it.
    forged=[replace(r,uid='foreign'+r.uid) for r in base]
    falsely_trusted=rows(1,raw(1,forged),2)
    observed=[j for _,j in compare(old[1],falsely_trusted[1],trusted=True)]
    fault=scores(truth(base,forged),observed)
    check(fault['unsafe']==2)
    return {'violated_issuer_contract_excluded_from_totals':report(fault)}

if __name__=='__main__':
    OUT.mkdir(exist_ok=True)
    result=bench()
    result.update(controls())
    result['wire_examples']={str(p):wire_example(p) for p in (1,2)}
    b.save(OUT/'results.json',result)
    print(json.dumps({k:v for k,v in result.items() if k!='cases'},indent=2))
