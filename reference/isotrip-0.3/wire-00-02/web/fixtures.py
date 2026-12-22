"""Rebuild the two local browser fixtures used by the 0.2 inspector."""
import sys
from pathlib import Path
sys.dont_write_bytecode = True
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
import build as b

# Same term order, object and default graph as vectors/s-one.itp.
terms=[b.iri('urn:s'), b.front(4,b'p'), b.string('cat')]
payload=b'\0'+b.seq(terms)+b.ids([])+b.u(1)+b.us([0,1,2,3])
prefix=b'ISOT\0\2\2\0'+b.b(payload)
(HERE/'compact.itp').write_bytes(prefix+b.h(prefix))
terms=[b.iri('urn:weather'),b.iri('urn:station:01'),b.front(13,b'2'),
       b.front(13,b'3'),b.iri('urn:sky'),b.string('clear'),b.string('cloudy'),b.string('snow')]
data=b.stream(b.reset(),b.batch(terms,[],[[1,2+i,5,6+i] for i in range(3)]))
(HERE/'weather.itp').write_bytes(data)
