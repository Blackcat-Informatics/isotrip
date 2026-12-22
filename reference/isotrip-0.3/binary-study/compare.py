"""Compare complete, self-contained deliveries of the annotated station sample.

Run python3 compare.py [PATH_TO_WIRE_KIT]. Trusted lab fixtures only.
Only the local results.json file is written. All packages are built in memory.
"""
import argparse
import io
import json
import struct
import sys
import tarfile
import zipfile
import zlib
from hashlib import sha256
from pathlib import Path

sys.dont_write_bytecode = True
import zstandard as z

HERE = Path(__file__).resolve().parent
FILES = ('data.csv', 'contract.json', 'review.nq')
SUMS = 'SHA256SUMS'
Z = z.ZstdCompressor(level=6, write_content_size=True)


def digest(blob):
    return sha256(blob).digest()


def sums(files):
    return b''.join(digest(files[n]).hex().encode()+b'  '+n.encode()+b'\n' for n in FILES)


def recover(parts, manifest=True):
    assert tuple(parts) == FILES + ((SUMS,) if manifest else ())
    if manifest:
        assert parts.pop(SUMS) == sums(parts)
    return parts


def package(files, manifest=True):
    return dict(files, **{SUMS:sums(files)}) if manifest else dict(files)


def transfer(wire):
    # Simulate a separate trusted channel for a 32-byte whole-delivery pin.
    pin = digest(wire)
    def receive(data):
        if digest(data) != pin:
            raise ValueError('delivery digest mismatch')
        return data
    changed = bytearray(wire)
    changed[len(wire)//2] ^= 1
    try:
        receive(changed)
    except ValueError:
        pass
    else:
        raise AssertionError('corrupt delivery accepted')
    return receive(wire)


def measure(wire, **details):
    return dict(bytes=len(wire), sha256=digest(wire).hex(), **details)


def zipped(files, manifest):
    f = io.BytesIO()
    with zipfile.ZipFile(f, 'w', compression=zipfile.ZIP_DEFLATED) as out:
        for name, payload in package(files, manifest).items():
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            out.writestr(info, payload, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    wire = transfer(f.getvalue())
    with zipfile.ZipFile(io.BytesIO(wire)) as archive:
        assert archive.testzip() is None
        assert archive.namelist() == list(package(files, manifest))
        spent = {m.filename:m.compress_size for m in archive.infolist()}
        got = recover({n:archive.read(n) for n in archive.namelist()}, manifest)
    return measure(wire, deflate_bytes=spent, framing_bytes=len(wire)-sum(spent.values())), got


def tar_zstd(files):
    # Deterministic USTAR, zero timestamps, Python's normal record padding.
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode='w', format=tarfile.USTAR_FORMAT) as archive:
        for name, payload in package(files).items():
            info = tarfile.TarInfo(name)
            info.size = len(payload)
            archive.addfile(info, io.BytesIO(payload))
    raw = out.getvalue()
    wire = transfer(Z.compress(raw))
    source = z.ZstdDecompressor().decompress(wire, allow_extra_data=False)
    with tarfile.open(fileobj=io.BytesIO(source), mode='r:') as archive:
        assert archive.getnames() == list(package(files))
        got = recover({name:archive.extractfile(name).read() for name in archive.getnames()})
    return measure(wire, uncompressed_tar_bytes=len(raw),
                   tar_framing_before_zstd=len(raw)-sum(map(len, package(files).values()))), got


def compact(files):
    # Aggressive control. Both parties know the three roles and order in advance.
    raw = b''.join(struct.pack('<I', len(data))+digest(data)+data for data in files.values())
    wire = transfer(Z.compress(raw))
    stream = io.BytesIO(z.ZstdDecompressor().decompress(wire, allow_extra_data=False))
    got = {}
    for name in FILES:
        length, = struct.unpack('<I', stream.read(4))
        expected = stream.read(32)
        data = stream.read(length)
        assert len(data) == length and digest(data) == expected
        got[name] = data
    assert not stream.read()
    return measure(wire, framing_before_zstd=3*(4+32)), got


def review_line(quads):
    # Exactly one supported default-graph string claim. No general N-Quads parser required.
    [[graph, s, p, o]] = quads
    assert graph is None and s[0] == p[0] == 'I' and p[1] == 'urn:review'
    assert o == b.L('Keep leading zeros in station ID')
    return f'<{s[1]}> <{p[1]}> {json.dumps(o[1])} .\n'.encode()


def itp(files, claim, table, original=None):
    raw, contract, _ = files.values()
    _, s, p, o = claim
    explicit = [b.dt([b.iri(s[1]), b.iri(p[1]), b.string(o[1])]),
                b.group(1, 0, [1], [2]), b.col(2, [3])]
    # Match the ground-truth archive. Change only the physical source record.
    if table:
        asset = b.record(0x33, columns.optimize(raw), 1, 1)
    else:
        asset = min((b.asset(1, 2, 'text/csv', raw, c) for c in (0, 1)), key=lambda a:len(a[2]))
    binding = b.asset(2, 4, 'application/json', contract, 1)
    records = [*explicit, asset, binding]
    wire = b.archive(*records)
    if original is not None:
        assert original == wire
        wire = original
    wire = transfer(wire)
    result = bridge.decode(wire)  # Node verify.mjs checks record hashes, directory and root
    assert result['logical'] == dict(names=[], quads=[claim])
    (p1,m1,csv),(p2,m2,descriptor) = gpd.from_node(result)
    assert (p1,m1,p2,m2) == (2,'text/csv',4,'application/json')
    got = dict(zip(FILES, [csv, descriptor, review_line(result['logical']['quads'])]))
    directory, = struct.unpack('<Q', wire[-44:-36])
    costs = dict(zip(('dictionary','group','column','source','contract'), (len(r[2]) for r in records)))
    assert sum(costs.values())+directory+8+44 == len(wire)
    return measure(wire, record_bytes=costs, directory_bytes=directory, header_trailer_bytes=52,
                   root_sha256=wire[-36:-4].hex()), got


def check(files, expected, row, schema, typed):
    assert files == expected
    raw, contract, review = files.values()
    assets = [(2,'text/csv',raw), (4,'application/json',contract)]
    assert gpd.validate(assets, {1:gpd.sha(schema)})[1] == typed
    subject = f'{views.BASE}a/1/{gpd.sha(raw)}/r/{row}/c/0'
    assert review == f'<{subject}> <urn:review> "Keep leading zeros in station ID" .\n'.encode()
    assert typed[3][row][0] == ['0011']
    assert f'<{subject}> <{views.BASE}v#value> "0011" '.encode() in views.expand(1,*assets[0])


def case(raw, contract, schema, typed, claim, row, original=None):
    files = dict(zip(FILES, [raw, contract, review_line([claim])]))
    tests = {
        'isotrip_table':itp(files, claim, True, original),
        'isotrip_asset':itp(files, claim, False),
        'zip_deflate_manifest':zipped(files, True),
        'zip_deflate_external_pin_only':zipped(files, False),
        'tar_zstd_manifest':tar_zstd(files),
        'fixed_order_zstd':compact(files)
    }
    for stats, got in tests.values():
        check(got, files, row, schema, typed)
    return dict(rows=len(typed[3]), reviewed_zero_based_row=row, source_sha256=gpd.sha(raw),
                contract_sha256=gpd.sha(contract), schema_sha256=gpd.sha(schema),
                logical_bytes={n:len(v) for n,v in files.items()}, manifest_bytes=len(sums(files)),
                verified_round_trips=len(tests), rejected_delivery_mutations=len(tests),
                formats={k:v[0] for k,v in tests.items()})


def run(root):
    original = (root/'query/annotated.itp').read_bytes()
    assert gpd.sha(original) == 'e0da01724e782dcb3080f545b18e405e2d98dd5ab6cf1a07116ea3ed64f8a73a'
    decoded = bridge.decode(original)
    raw = (root/'gpd/station.csv').read_bytes()
    contract = (root/'gpd/station.contract.json').read_bytes()
    schema = (root/'gpd/station.schema.json').read_bytes()
    typed = json.loads((root/'gpd/station.values.json').read_bytes())
    [claim] = decoded['logical']['quads']
    full = case(raw, contract, schema, typed, claim, 42, original)
    # Station fixture has one physical line per logical record. Keep its CRLF.
    one = raw.splitlines(keepends=True)[42]
    desc = gpd.contract(one, 2, json.loads(schema))
    where = b.I(f'{views.BASE}a/1/{gpd.sha(one)}/r/0/c/0')
    small = case(one, desc, schema, [*typed[:3],[typed[3][42]]], [None,where,*claim[2:]], 0)
    results = dict(zlib=zlib.ZLIB_RUNTIME_VERSION, zstd=list(z.ZSTD_VERSION),
                   compression_level=6, excluded_common_external_pin_bytes=32, station=full, one_row=small)
    for k in full['formats']:
        print(f"{k:34} {full['formats'][k]['bytes']:5} {small['formats'][k]['bytes']:5}")
    (HERE/'results.json').write_text(json.dumps(results,indent=2)+'\n', encoding='utf-8')


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run without -O to enable all checks')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', nargs='?', type=Path, default=HERE.parent/'wire-00-02')
    root = parser.parse_args().root.resolve()
    if not (root/'verify.mjs').is_file():
        parser.error('Pass the wire kit directory containing verify.mjs')
    sys.path.insert(0,str(root))
    import build as b, bridge, columns, gpd, views
    run(root)
