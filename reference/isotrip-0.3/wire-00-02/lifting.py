"""Run python3 lifting.py with Python 3.11+, zstandard 0.25.0 and Node 24.24+.

Synthetic size example. Rebuilds lifting/ and checks extraction using verify.mjs.
All compressed measurements use the same Zstandard level 6, no dictionary.
"""
import base64, csv, io, json, subprocess, sys

sys.dont_write_bytecode = True
import build as b
import views


def sample():
    # 32 five-minute readings per station, 16 stations. No header. All strings.
    buf = io.StringIO(newline='')
    out = csv.writer(buf, lineterminator='\r\n')
    for tick in range(32):
        hour, minute = divmod(tick * 5, 60)
        for station in range(1, 17):
            noise = b.h(bytes([tick, station]))
            tenths = 125 + tick + station + noise[0] % 7
            out.writerow([f'{station:04}', f'2026-06-01T{hour:02}:{minute:02}:00Z',
                          f'{tenths // 10}.{tenths % 10}', str(78 - tick // 3 + noise[1] % 8),
                          'north, exposed' if station % 2 else 'south, sheltered'])
    return buf.getvalue().encode()


def run():
    out = b.HERE / 'lifting'
    out.mkdir(exist_ok=True)
    raw = sample()
    (out / 'input.csv').write_bytes(raw)
    digest = b.h(raw).hex()
    asset = f'{views.BASE}a/1/{digest}'
    cell = asset + '/r/42/c/0'
    predicate, note = 'urn:review', 'Keep leading zeros in station ID'
    claim = f'<{cell}> <{predicate}> "{note}" .\n'.encode()
    wire = b.archive(b.dt([b.iri(cell), b.iri(predicate), b.string(note)]),
                     b.group(1, 0, [1], [2]), b.col(2, [3]),
                     b.asset(1, 2, 'text/csv', raw, codec=1))
    (out / 'example.itp').write_bytes(wire)

    js = """import {decode} from './verify.mjs'
            import {readFileSync} from 'node:fs'
            console.log(JSON.stringify(decode(readFileSync('lifting/example.itp'))))"""
    got = json.loads(subprocess.check_output(['node', '--input-type=module', '-e', js], cwd=b.HERE))
    ((key, profile, media, payload),) = got['assetRows']
    recovered = base64.b64decode(payload, validate=True)
    assert (key, profile, media) == ('1', '2', 'text/csv')
    assert recovered == raw == (out / 'input.csv').read_bytes()
    assert got['assets'] == [digest]
    assert got['logical'] == dict(names=[], quads=[[None, b.I(cell), b.I(predicate), b.L(note)]])

    view = views.expand(int(key), int(profile), media, recovered).splitlines(keepends=True)
    assert len(set(view)) == len(view) == 6 + 512 * (1 + 3 * 5)
    assert f'<{cell}> <{views.BASE}v#value> "0011" <{asset}/view> .\n'.encode() in view
    materialized = b''.join(sorted(view + [claim]))
    size = lambda data: len(b.Z.compress(data))
    result = dict(
        rows=512, fields=['station', 'utc', 'temperature_c', 'relative_humidity_pct', 'site'],
        reviewed_cell=cell, reviewed_value='0011', virtual_quads=len(view), explicit_quads=1,
        csv_sha256=digest, archive_sha256=b.h(wire).hex(), extraction_and_overlay_verified=True,
        zstd=list(b.z.ZSTD_VERSION),
        bytes=dict(csv=len(raw), csv_zstd6=size(raw), archive_with_overlay=len(wire),
                   overhead_over_csv_zstd6=len(wire)-size(raw),
                   csv_and_overlay_separate_zstd6_frames=size(raw)+size(claim),
                   materialized_nq_with_overlay=len(materialized),
                   materialized_nq_with_overlay_zstd6=size(materialized)),
        comparison=[
            'CSV alone omits the review. Two compressed frames carry both files without packaging.',
            'Archive includes the compressed source, explicit review, directory and integrity fields.',
            'Byte-sorted N-Quads with the review has lower fidelity. It omits the exact CSV source.'])
    b.save(out / 'results.json', result)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    run()
