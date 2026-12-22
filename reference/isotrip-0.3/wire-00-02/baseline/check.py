"""Execute reference tests and compare rebuilt files to the frozen release in a temporary folder."""
from pathlib import Path
import sys, shutil, tempfile, subprocess, re, hashlib, json
root = Path(__file__).resolve().parent

def need(test, what):
    if not test:
        raise RuntimeError(what)

def run(*args, cwd=root, quiet=False):
    x = subprocess.run(args,cwd=cwd,check=True,stdout=subprocess.PIPE if quiet else None)
    return x.stdout

if __name__ == '__main__':
    need(sys.version_info >= (3,11), 'Use Python 3.11+')
    need(not sys.flags.optimize, 'Run without -O to keep fixture assertions enabled.')
    import zstandard as z
    print(f'Python {sys.version.split()[0]}, zstandard {z.__version__}, libzstd {z.ZSTD_VERSION}',flush=True)
    run('node','--version')
    digest_list = root/'SHA256SUMS'
    if digest_list.exists():
        for entry in digest_list.read_text(encoding='utf-8').splitlines():
            digest, name = entry.split('  ',1)
            need(hashlib.sha256((root/name).read_bytes()).hexdigest()==digest,name+' changed')
        print('Release checksums verified',flush=True)
    spec=(root/'isotrip-specification-0.1.md').read_text(encoding='utf-8')
    examples=re.findall(r'```text\n(.+?)\n```',spec.split('## 15. Worked')[1],re.S)
    need(len(examples)==3,'Expected three complete hex examples')
    for name, text in zip(('a-empty','s-empty','s-one'),examples):
        need((root/'vectors'/(name+'.itp')).read_bytes()==bytes.fromhex(text),name)
    print('All three specification examples match frozen bytes',flush=True)
    run('node','verify.mjs')
    run('node','test-sizes.mjs')
    run('node','test-packed.mjs')
    run('node','--check','web/page.mjs')
    run('node','web/test-web.mjs')
    run(sys.executable,'views.py','--test')
    run(sys.executable,'bridge.py','--test')
    with tempfile.TemporaryDirectory() as folder:
        work=Path(folder)
        for name in ('build.py','views.py','verify.mjs','lifting.py'):
            shutil.copy2(root/name,work/name)
        run(sys.executable,'build.py',cwd=work)
        run(sys.executable,'lifting.py',cwd=work,quiet=True)
        run('node','verify.mjs',cwd=work,quiet=True)
        identical=z.ZSTD_VERSION==(1,5,7) and z.__version__=='0.25.0'
        if identical:
            files=[p for p in work.rglob('*') if p.is_file() and '__pycache__' not in p.parts]
            for p in files:
                name=p.relative_to(work)
                need((root/name).read_bytes()==p.read_bytes(),str(name)+' did not reproduce')
            print('Rebuilt wire, prior and size examples and CSV experiment match the kit byte for byte')
        else:
            print('Different compressor version. Rebuilt semantic checks passed. Exact compressed-byte comparison skipped.')
        results=json.loads((work/'lifting/results.json').read_bytes())
        need(results['extraction_and_overlay_verified'], 'CSV/annotation disagreement')
        print('CSV extraction and overlay verified. Generated quads:',results['virtual_quads'])
