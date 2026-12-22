"""isotrip GPD-2007-v1 semantic pass for trusted lab fixtures. No host floating point."""
import base64, json, math, re, datetime
from hashlib import sha256
from pathlib import Path
import views

PROFILE = 'gpd-2007-v1'
ATOMS = {'boolean','integer','rational','text','octets','utc','range','scaled','enum'}
ASCII_INT = r'[+-]?[0-9]+'
MAX_DIGITS = 1024
def check(x,code='E_TYPE'):
    if not x: raise ValueError(code)
def digit_budget(component):
    # Called after checking the grammar. A sign and decimal point cost no digits.
    n=len(component)-component.startswith(('+','-'))-('.' in component)
    check(n<=MAX_DIGITS,'E_LIMIT')
def sha(x):return sha256(x).hexdigest()
def enc(x):return json.dumps(x,separators=(',',':'),ensure_ascii=False)
class Num(str): pass # distinguish original JSON number tokens
def pairs(rows):
    check(len(dict(rows))==len(rows))
    return dict(rows)
def read(raw,code='E_TYPE'):
    try:
        x=json.loads(raw.decode('utf-8'),parse_int=Num,parse_float=Num,object_pairs_hook=pairs,
                     parse_constant=lambda _:check(False))
        enc(x).encode('utf-8')
        return x
    except (ValueError,UnicodeError):raise ValueError(code) from None
def digits(x,signed=False):
    check(type(x)==str and re.fullmatch(r'0|-?[1-9][0-9]*' if signed else r'0|[1-9][0-9]*',x),'E_SCHEMA')
    digit_budget(x)
    return int(x)
def declarations(t,depth=1):
    check(depth<=64,'E_LIMIT')
    check(type(t)==list and t and type(t[0])==str,'E_SCHEMA')
    tag,*p=t
    if tag in ('range','scaled'):
        if tag=='scaled':
            check(len(p)==3 and digits(p[0])<=38,'E_SCHEMA')
            p=p[1:]
        check(len(p)==2 and digits(p[0],True)<=digits(p[1],True),'E_SCHEMA')
    elif tag=='enum':
        check(p and all(type(x)==str and x for x in p) and len(set(p))==len(p),'E_SCHEMA')
    elif tag in ATOMS:check(not p,'E_SCHEMA')
    elif tag in ('sequence','nullable'):
        check(len(p)==1,'E_SCHEMA')
        declarations(p[0],depth+1)
        check(tag!='nullable' or p[0][0]!='nullable','E_SCHEMA')
    elif tag in ('record','choice'):
        seen=set()
        check(p,'E_SCHEMA')
        for item in p:
            check(type(item)==list and len(item)==(3 if tag=='record' else 2),'E_SCHEMA')
            name=item[0]
            check(type(name)==str and name and name not in seen,'E_SCHEMA')
            seen.add(name)
            if tag=='record':check(type(item[1])==str and item[1] in ('!','?'),'E_SCHEMA')
            declarations(item[-1],depth+1)
    else: raise ValueError('E_SCHEMA')
def header(raw,key):
    a=read(raw,'E_SCHEMA')
    check(type(a)==list and len(a)==6 and all(type(x)==str for x in a),'E_SCHEMA')
    version,slot,p,digest,pin,s=a
    check(version==PROFILE and p in ('1','2') and 0<digits(slot)<key and re.fullmatch('[0-9a-f]{64}',digest),'E_SCHEMA')
    check(sha(s.encode())==pin,'E_BIND')
    t=read(s.encode(),'E_SCHEMA')
    declarations(t)
    if p=='2':
        check(t[0]=='sequence' and t[1][0]=='record' and
              all(req=='!' and typ[0] in ATOMS for name,req,typ in t[1][1:]),'E_SCHEMA')
    return a,t
def contract(source,p,t,key=1):
    s=enc(t)
    return enc([PROFILE,str(key),str(p),sha(source),sha(s.encode()),s]).encode()

def atom(t,x,csv=False):
    k,*p=t
    if k=='boolean':
        if csv:check(x in ('true','false'));return x=='true'
        check(type(x)==bool);return x
    if k in ('integer','range','scaled'):
        check(type(x)==(str if csv else Num))
        check(re.fullmatch(ASCII_INT+(r'(?:\.[0-9]+)?' if k=='scaled' else ''),x))
        digit_budget(x)
        a,_,b=x.partition('.')
        f=int(p[0]) if k=='scaled' else 0
        check(not b[f:].strip('0'))
        # Scaling can add digits. Count the coefficient in canonical form so
        # padded CSV identifiers and zero do not spuriously exceed the limit.
        magnitude=(a.lstrip('+-')+b[:f].ljust(f,'0')).lstrip('0') or '0'
        digit_budget(magnitude)
        c=-int(magnitude) if a.startswith('-') else int(magnitude)
        if p:check(int(p[-2])<=c<=int(p[-1]))
        return str(c)
    check(type(x)==str)
    if k=='enum':check(x in p)
    if k=='rational':
        check(re.fullmatch(ASCII_INT+r'/[0-9]+',x))
        parts=x.split('/')
        for component in parts:digit_budget(component)
        a,b=map(int,parts);check(b>0)
        g=math.gcd(a,b);return f'{a//g}/{b//g}'
    if k=='octets':
        try: check(base64.b64encode(base64.b64decode(x,validate=True)).decode()==x)
        except ValueError:raise ValueError('E_TYPE') from None
    if k=='utc':
        check(re.fullmatch('[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z',x))
        try:datetime.datetime.fromisoformat(x)
        except ValueError:raise ValueError('E_TYPE') from None
    return x
def project(t,x):
    tag,*p=t
    if tag in ATOMS:return atom(t,x)
    if tag=='sequence':
        check(type(x)==list); return [project(p[0],i) for i in x]
    if tag=='nullable':return None if x is None else project(p[0],x)
    if tag=='choice':
        check(type(x)==list and len(x)==2 and type(x[0])==str and x[0] in dict(p))
        return [x[0],project(dict(p)[x[0]],x[1])]
    check(type(x)==dict and set(x)<={n for n,_,_ in p})
    result=[]
    for name,mode,child in p:
        check(mode=='?' or name in x)
        result.append([project(child,x[name])] if name in x else [])
    return result

def binding(rows,k,pin=None):
    """Rows are (profile integer, media, bytes). k is one-based, targeting an earlier asset."""
    p,media,raw=rows[k-1];check(p==4 and media=='application/json','E_PROFILE')
    (version,slot,src,digest,sd,s),t=header(raw,k)
    target,m,data=rows[int(slot)-1]
    check(target==int(src) and sha(data)==digest and (pin is None or sd==pin),'E_BIND')
    views.expand(int(slot),target,m,data)
    if target==1:value=project(t,read(data))
    else:
        fields=t[1][1:];value=[]
        for row in views.csv_rows(data.decode()):
            check(len(row)==len(fields))
            value.append([[atom(f[-1],v,True)] for f,v in zip(fields,row)])
    return [version,sd,s,value]
def validate(rows,pins=None):
    ans={};pins=pins or {}
    for k,(profile,media,src) in enumerate(rows,1):
        views.expand(k,profile,media,src)
        if profile==4:
            a,_=header(src,k);slot=int(a[1])
            check(slot not in ans,'E_BIND')
            ans[slot]=binding(rows,k,pins.get(slot))
    check(set(pins)<=set(ans),'E_BIND')
    return ans
def from_node(d):
    return [(int(p),m,base64.b64decode(v,validate=True)) for key,p,m,v in d['assetRows']]


def native(t,y):
    """Read a typed tree and construct one JSON representative without binary64."""
    k,*p=t
    if k=='record':
        check(type(y)==list and len(y)==len(p));fields=[]
        for (name,req,child),box in zip(p,y):
            check(type(box)==list and len(box) in ((1,) if req=='!' else (0,1)))
            if box:fields.append(enc(name)+':'+native(child,box[0]))
        return '{'+','.join(fields)+'}'
    if k=='sequence':
        check(type(y)==list)
        return '['+','.join(native(p[0],item) for item in y)+']'
    if k=='choice':
        check(type(y)==list and len(y)==2 and type(y[0])==str and y[0] in dict(p))
        return '['+enc(y[0])+','+native(dict(p)[y[0]],y[1])+']'
    if k=='nullable':return 'null' if y is None else native(p[0],y)
    if k=='boolean':check(type(y)==bool);return enc(y)
    check(type(y)==str)
    if k in ('integer','range','scaled'):
        check(re.fullmatch('0|-?[1-9][0-9]*',y))
        digit_budget(y)
        f=int(p[0]) if k=='scaled' else 0
        d=y.lstrip('-').zfill(f+1)
        return ('-' if y.startswith('-') else '')+(d[:-f]+'.'+d[-f:] if f else d)
    return enc(y)
def inverse(v):
    check(type(v)==list and len(v)==4 and v[0]==PROFILE and type(v[2])==str,'E_SCHEMA')
    check(sha(v[2].encode())==v[1],'E_BIND')
    t=read(v[2].encode(),'E_SCHEMA');declarations(t)
    raw=native(t,v[3]).encode()
    check(enc(project(t,read(raw)))==enc(v[3]))
    # Keep exactly the original schema text even if it included insignificant whitespace.
    desc=enc([PROFILE,'1','1',sha(raw),v[1],v[2]]).encode()
    return [(1,'application/json',raw),(4,'application/json',desc)]

