"""Run real FSST and ALP encoders on fixed isolated columns. No new wire codes."""
import csv, hashlib, json, os, struct, subprocess, sys, tempfile
from pathlib import Path
import zstandard
here=Path(__file__).resolve().parent
z=zstandard.ZstdCompressor(level=6)
def u32(x):return struct.pack('<I',x)
def U(x):return bytes([x]) if x<128 else bytes([128+(x&127)])+U(x>>7)
def noise(n):return hashlib.sha256(str(n).encode()).digest()
def study(exe):
    wx=list(csv.reader((here.parent/'data/seattle-weather.csv').read_text().splitlines()))[1:]
    strings={'Seattle conditions':[x[-1] for x in wx],
             'IRIs':[f'https://example.org/station/{i%400:04d}/channel/{i%7}/sample/{i}' for i in range(8192)],
             'labels':[f'Pressure monitor {i} on station {i%400:04d}, sector {noise(i)[0]}' for i in range(8192)],
             'random hex':[noise(i)[:16].hex() for i in range(8192)]}
    floats={'Seattle max first 1024':[float(x[2]) for x in wx[:1024]],
            'centi-units':[(int.from_bytes(noise(i)[:2],"little")-28000)/100 for i in range(8192)],
            'periodic':[(i%97)*0.25 for i in range(8192)],
            'high precision':[1.+int.from_bytes(noise(i)[:8],"little")/2**64 for i in range(8192)]}
    results=[]
    for kind,work in [('string',strings),('double',floats)]:
        for name,values in work.items():
            if kind=='string':
                s=[x.encode() for x in values]
                data=u32(len(s))+b''.join(u32(len(x))+x for x in s)
                raw=U(len(s))+b''.join(U(len(x))+x for x in s)
            else:
                data=struct.pack('<%dd'%len(values),*values)
                raw=u32(len(values))+data
            run=subprocess.run([str(exe),kind],input=data,capture_output=True)
            if run.returncode: raise RuntimeError((name,run.stderr))
            compressed=run.stdout
            row={'column':name,'entries':len(values),'raw':len(raw),'zstd6':len(z.compress(raw)),
                 'engine':run.stderr.decode(),'engine_bytes':len(compressed),'engine_then_zstd6':len(z.compress(compressed))}
            if kind=='string':
                header=int.from_bytes(compressed[4:8],'little')
                n=len(values)
                idx=struct.unpack_from('<%dI'%(n+1),compressed,8+header)
                codes=compressed[8+header+4*(n+1):]
                assert len(codes)==idx[-1]
                sequential=U(n)+U(header)+compressed[8:8+header]+b''.join(U(y-x)+codes[x:y] for x,y in zip(idx,idx[1:]))
                row.update(sequential_bytes=len(sequential),sequential_then_zstd6=len(z.compress(sequential)),
                           indexed_input_bytes=len(data)+4,table_bytes=header,index_bytes=(len(values)+1)*4,
                           codes_bytes=len(compressed)-8-header-4*(len(values)+1))
            assert zstandard.ZstdDecompressor().decompress(z.compress(compressed))==compressed
            results.append(row)
            print(row,flush=True)
    return results
if __name__=='__main__':
    with tempfile.TemporaryDirectory() as d:
        exe=Path(d)/'lab'
        if len(sys.argv)>1:exe=Path(sys.argv[1]).resolve()
        else:
            subprocess.run([os.environ.get('CXX','g++'),'-std=c++20','-O2','-fno-strict-aliasing','-ffp-contract=off','-Wno-pragmas',
               '-Ivendor/fsst','-Ivendor/ALP/include','native.cpp','vendor/fsst/libfsst.cpp','-o',str(exe)],cwd=here,check=True)
        rows=study(exe)
        (here/'results.json').write_text(json.dumps(rows,indent=2)+'\n')

