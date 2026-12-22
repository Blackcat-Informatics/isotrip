"""Fixture-specific bridge for one pinned GMEOW Logic Turtle module. libraptor2 is required for refresh only."""
from pathlib import Path
import re,json,hashlib,ctypes as c,ctypes.util,tempfile
folder=Path(__file__).resolve().parent
raw=(folder/'module.ttl').read_bytes()
assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\x00'+raw).hexdigest()=='f86acb2513a73b8504275d7b4b52c9a64f295f37'
text=raw.decode()
ns='urn:isotrip-lab:temporary:'
assert ns not in text
# Only actual rdf:reifies statements at the start of a line. Retain examples in comments and string literals.
def expand(m):
    return 'rdf:reifies [ '+' ; '.join(f'<{ns}{k}> {term}' for k,term in zip('spo',m.groups()))+' ]'
text,n=re.subn(r'(?m)^[ \t]+rdf:reifies <<\( (\S+) (\S+) (\S+) \)>>',expand,text)
assert n==221,n
def raptor(data):
    lib=c.CDLL(ctypes.util.find_library('raptor2') or 'libraptor2.so.0')
    P,T,I=c.c_void_p,c.c_char_p,c.c_int
    def fn(name,res,*args):
        f=getattr(lib,'raptor_'+name);f.argtypes=args;f.restype=res;return f
    w=fn('new_world_internal',P,I)(I.in_dll(lib,'raptor_version_decimal').value)
    assert w and fn('world_open',I,P)(w)==0
    p=fn('new_parser',P,P,T)(w,b'turtle')
    s=fn('new_serializer',P,P,T)(w,b'ntriples')
    uri=fn('new_uri',P,P,T)(w,b'https://blackcatinformatics.ca/gmeow/slices/logic')
    assert s and p and uri
    emit=fn('serializer_serialize_statement',I,P,P)
    callback=c.CFUNCTYPE(None,P,P)
    issues=[]
    @callback
    def add(_,st):
        if emit(s,st):issues.append('serialization error')
    fn('parser_set_statement_handler',None,P,P,callback)(p,None,add)
    with tempfile.TemporaryDirectory() as temp:
        dest=Path(temp)/'triples.nt'
        assert fn('serializer_start_to_filename',I,P,T)(s,str(dest).encode())==0
        assert fn('parser_parse_start',I,P,P)(p,uri)==0
        result=fn('parser_parse_chunk',I,P,T,c.c_size_t,I)(p,data,len(data),1)
        assert fn('serializer_serialize_end',I,P)(s)==0
        for kind,obj in [('serializer',s),('parser',p),('uri',uri),('world',w)]:fn('free_'+kind,None,P)(obj)
        assert result==0 and not issues
        return dest.read_text().split('\n')
def compact(x):return json.dumps(x,separators=(',',':'),ensure_ascii=False)
def save(p,records):
    (folder/p).write_text('[\n'+',\n'.join(map(compact,records))+'\n]\n')
nodes={}
def term(t):
    if t.startswith('<') and t.endswith('>'):
        assert '\\' not in t
        return t[1:-1]
    if t.startswith('_:'):return ['B',nodes.setdefault(t,str(len(nodes)+1))]
    assert t.startswith('"'),t[:50]
    t=re.sub(r'(?<!\\)\\U([A-Fa-f0-9]{8})',lambda m:chr(int(m[1],16)),t)
    val,i=json.JSONDecoder().raw_decode(t)
    suf=t[i:]
    if suf.startswith('@'):return ['D',val,suf[1:].lower(),0]
    assert not suf or suf.startswith('^^<')
    return ['L',val,suf[3:-1] if suf else 'http://www.w3.org/2001/XMLSchema#string']
stats=[];aux={}
for l in raptor(text.encode()):
    if not l:continue
    assert l.endswith(' .'),l[:100]
    s,p,o=map(term,l[:-2].split(' ',2))
    if p.startswith(ns):
        assert s[0]=='B'
        aux.setdefault(s[1],{})[p[-1]]=o
    else:stats.append([s,p,o])
assert len(aux)==n and all(len(v)==3 for v in aux.values())
used=set();full={}
for s,p,o in stats:
    if isinstance(o,list) and o[0]=='B' and o[1] in aux:
        assert p.endswith('#reifies') and o[1] not in used
        used.add(o[1])
        o=['T',*(aux[o[1]][k] for k in 'spo')]
    full[compact([s,p,o])]=[s,p,o]
assert len(used)==n
ground=[q for q in full.values() if isinstance(q[0],str) and (isinstance(q[2],str) or q[2][0] in ('L','D'))]
save('input.json',ground);save('full.json',list(full.values()))
print('module',len(raw),'bytes. Parsed',len(stats),'statements,',len(full),'unique triples,',n,'triple term positions,',len(ground),'without blank nodes or triple terms.')

