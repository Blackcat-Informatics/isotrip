"""Run python3 query.py after lifting.py and test-gpd.py. Trusted station fixture only."""
import csv, io, json, sys
from decimal import Decimal
sys.dont_write_bytecode = True
import build as b, bridge, columns, gpd, lifting, views

OUT = b.HERE / 'query'
SOURCE = b.HERE / 'gpd'
STATION = '0011'


def select(cells, reviews):
    # Equality on text, then an inner join on the exact cell IRI.
    matches = [iri for iri, value in cells if value == STATION]
    return sorted(matches), [(iri, reviews[iri]) for iri in sorted(matches) if iri in reviews]


def run():
    raw = lifting.sample()
    contract = (SOURCE / 'station.contract.json').read_bytes()
    src = (SOURCE / 'station.itp').read_bytes()
    assets = [(2, 'text/csv', raw), (4, 'application/json', contract)]
    assert gpd.from_node(bridge.decode(src)) == assets
    data = b.record(0x33, columns.optimize(raw), 1, 1)
    binder = b.asset(2, *assets[1], 1)
    assert b.archive(data, binder) == src
    lift = bridge.decode((b.HERE / 'lifting/example.itp').read_bytes())
    assert gpd.from_node(lift) == assets[:1]
    [[graph, subject, predicate, note]] = lift['logical']['quads']
    base = views.BASE + 'a/1/' + gpd.sha(raw)
    cell = lambda i, j: f'{base}/r/{i}/c/{j}'
    assert graph is None and subject == b.I(cell(42, 0)) and predicate == b.I('urn:review')
    assert note == b.L('Keep leading zeros in station ID')
    wire = b.archive(b.dt([b.iri(subject[1]), b.iri(predicate[1]), b.string(note[1])]),
                     b.group(1, 0, [1], [2]), b.col(2, [3]), data, binder)
    decoded = bridge.decode(wire)
    assert decoded['logical'] == lift['logical'] and gpd.from_node(decoded) == assets
    reviews = {s[1]:o[1] for g,s,p,o in decoded['logical']['quads']
               if g is None and p == b.I('urn:review')}
    # Direct route scans the decoded CSV. Only station cell addresses are needed.
    csv_rows = list(views.csv_rows(gpd.from_node(decoded)[0][2].decode()))
    direct = select(((cell(i, 0), row[0]) for i, row in enumerate(csv_rows)), reviews)

    # Separately check the full view and GPD projection, including every value.
    pin = gpd.sha((SOURCE / 'station.schema.json').read_bytes())
    typed = gpd.validate(assets, {1:pin})[1]
    assert typed == json.loads((SOURCE / 'station.values.json').read_bytes())
    lines = views.expand(1, *assets[0]).splitlines()
    values = {}
    for line in lines:
        s,p,rest = line.decode().split(' ', 2)
        if p == f'<{views.BASE}v#value>':
            literal, suffix = json.JSONDecoder().raw_decode(rest)
            assert rest[suffix:] == f' <{base}/view> .' and s not in values
            values[s] = literal
    assert len(values) == 2560 and len(csv_rows) == len(typed[3]) == 512
    for i, row in enumerate(typed[3]):
        fields = [values[f'<{cell(i,j)}>'] for j in range(5)]
        assert fields == csv_rows[i]
        station, utc, temp, humidity, site = fields
        coefficient = Decimal(temp)*100
        assert coefficient == int(coefficient)
        assert row == [[station], [utc], [str(int(coefficient))], [str(int(humidity))], [site]]
    expanded = select(((s[1:-1], v) for s,v in values.items() if s.endswith('/c/0>')), reviews)
    projected = select(((cell(i,0), row[0][0]) for i,row in enumerate(typed[3])), reviews)
    assert direct == expanded == projected and len(direct[0]) == 32
    assert direct[1] == [(cell(42,0), note[1])]

    rows = bridge.t5(decoded)
    assert [r[0] for r in rows] == ['Q','A','A']
    document, table = bridge.compact(rows).encode(), bridge.csv_bytes(rows)
    for restored in (json.loads(document), list(csv.reader(io.StringIO(table.decode(), newline=''), strict=True))):
        back = bridge.decode(bridge.from_rows(restored))
        assert bridge.t5(back) == rows and back['logical'] == decoded['logical']
        assert gpd.from_node(back) == assets
        assert gpd.validate(gpd.from_node(back), {1:pin}) == {1:typed}
    OUT.mkdir(exist_ok=True)
    (OUT / 'annotated.itp').write_bytes(wire)
    result = dict(rows=len(csv_rows), cells_checked=len(values), station=STATION,
                  matching_rows=len(direct[0]), reviewed=direct[1], reviewed_row_zero_based=42,
                  typed_row=typed[3][42], equal_routes=['CSV scan','CSV virtual RDF','GPD projection'],
                  source_virtual_quads=len(lines), contract_virtual_quads=len(views.expand(2,*assets[1]).splitlines()),
                  explicit_quads=1, t5_rows=len(rows), round_trips=['T5 JSON','T5 CSV'],
                  bytes=dict(bound=len(src), annotated=len(wire), t5_json=len(document), t5_csv=len(table)),
                  annotated_sha256=gpd.sha(wire))
    b.save(OUT/'results.json', result)
    print(json.dumps(result))


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Enable assertions')
    run()
