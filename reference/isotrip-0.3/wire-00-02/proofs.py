"""Counterfactual PAGE directory study. Run python3 proofs.py with assertions on.

No experimental archive is written or accepted as an isotrip file. Trusted test
inputs only, using the same narrow PAGE parser as neighbourhood.py.
"""
import statistics
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True
import build as b
import neighbourhood as n

OUT = Path(__file__).resolve().with_name("proofs")
MARK = b"TEST"  # intentionally incompatible with the 0.2 archive trailer
EXAMPLE = ("I", "https://example.org/monitor/00042")


def split_directory(wire, width):
    """Keep the real header, PAGE records and directory entries byte-for-byte."""
    length, = struct.unpack("<Q", wire[-44:-36])
    body, flat = wire[:-44-length], wire[-44-length:-44]
    get = lambda offset, size: wire[offset:offset+size]
    index = n.directory(get, len(wire), wire[-36:-4])
    cursor = n.Cursor(flat)
    count = cursor.u()
    assert count == len(index)
    root = bytearray(b.us([count, width]))
    leaves = bytearray()
    for start in range(0, count, width):
        first = cursor.at
        for i in range(start, min(start+width, count)):
            assert cursor.byte() == n.PAGE and cursor.u() == i+1
            assert cursor.u() == index[i][1] and cursor.take(32) == index[i][2]
        leaf = flat[first:cursor.at]
        root.extend(b.us([index[start][0], len(body)+len(leaves), len(leaf)]))
        root.extend(b.h(leaf))
        leaves.extend(leaf)
    cursor.end()
    assert b.u(count)+leaves == flat
    size = struct.pack("<Q", len(root))
    digest = b.h(body[:8]+root+size+MARK)
    return body+leaves+root+size+digest+MARK


def read_index(get, size, expected, i):
    head, tail = get(0, 8), get(size-44, 44)
    assert head == b.A and tail[-4:] == MARK
    length, = struct.unpack("<Q", tail[:8])
    assert 0 < length <= size-52
    start = size-44-length
    root = get(start, length)
    assert b.h(head+root+tail[:8]+MARK) == tail[8:40] == expected, "root"
    c = n.Cursor(root)
    count, width = c.u(), c.u()
    assert 1 <= i <= count and 0 < width <= count
    entries = [(c.u(), c.u(), c.u(), c.take(32)) for _ in range((count+width-1)//width)]
    c.end()
    end_records = entries[0][1]
    assert entries[0][0] == 8
    next_leaf = end_records
    for j, (base, pos, length, _) in enumerate(entries):
        limit = entries[j+1][0] if j+1 < len(entries) else end_records
        assert base < limit and pos == next_leaf < pos+length <= start
        next_leaf += length
    assert next_leaf == start
    j = (i-1)//width
    base, pos, length, digest = entries[j]
    leaf = get(pos, length)
    assert b.h(leaf) == digest, "leaf"
    c = n.Cursor(leaf)
    limit = entries[j+1][0] if j+1 < len(entries) else end_records
    partial = [None]*count  # only populated for the selected leaf
    for k in range(j*width, min(count, (j+1)*width)):
        assert c.byte() == n.PAGE and c.u() == k+1
        length = c.u()
        assert 0 < length <= limit-base
        partial[k] = base, length, c.take(32)
        base += length
    c.end()
    assert base == limit
    return partial


def query(wire, expected, i, tree):
    ranges = []
    def get(start, size):
        assert 0 <= start < start+size <= len(wire)
        ranges.append((start, size))
        return wire[start:start+size]
    if tree:
        index = read_index(get, len(wire), expected, i)
    else:
        index = n.directory(get, len(wire), expected)
    assert len(ranges) == (4 if tree else 3)
    _, quads = n.read_page(get, index, i)
    return ranges, quads


def reject_corruption(wire, i, ranges):
    expected = wire[-36:-4]
    for (start, length), level in zip(ranges[2:], ("root", "leaf", "page")):
        bad = bytearray(wire)
        bad[start+length//2] ^= 1
        try:
            query(bytes(bad), expected, i, True)
        except AssertionError as error:
            # neighbourhood.read_page checks the record hash before parsing.
            assert str(error) == (level if level != "page" else "")
        else:
            raise AssertionError(f"accepted altered {level}")


def trial(wire, width, buckets):
    count = len(buckets)
    example = n.key(EXAMPLE, count)
    cold, cached, leaves = [], [], []
    payload = 0
    expected = wire[-36:-4]
    for i, truth in enumerate(buckets, 1):
        # One actual cold read per distinct PAGE. Subjects in a PAGE share ranges.
        ranges, quads = query(wire, expected, i, bool(width))
        assert quads == truth
        weight = len({q[1] for q in truth})
        cold.extend([sum(length for _, length in ranges)]*weight)
        cached.extend([ranges[-1][1]]*weight)
        payload += ranges[-1][1]
        if width:
            leaves.append(ranges[-2][1])
        if i == example:
            sample = ranges
            assert sum(q[1] == EXAMPLE for q in quads) == 7
            if width:
                reject_corruption(wire, i, ranges)
    assert len(cold) == n.N
    overhead = len(wire)-payload
    root_size = sample[2][1]
    result = dict(pages=count, entries_per_leaf=width, archive=len(wire),
                  total_metadata=overhead, top_directory=root_size,
                  root_hash=expected.hex(), cold_ranges=len(sample),
                  cold_median=statistics.median(cold), cold_p95=sorted(cold)[(95*n.N+99)//100-1],
                  cached_median=statistics.median(cached), example_ranges=sample)
    if width:
        num = (count+width-1)//width
        result.update(leaf_count=num, leaf_min=min(leaves), leaf_max=max(leaves),
                      top_digest_bytes=32*num, top_address_bytes=root_size-32*num-len(b.us([count,width])),
                      rejected_mutations=["root", "leaf", "page"])
        assert overhead == 52+root_size+sum(leaves[::width])
    else:
        assert overhead == 52+root_size
    return result


def main():
    if not __debug__:
        raise RuntimeError("Tests require Python assertions")
    rows = list(n.corpus())
    results = []
    for count in [64, 256]:
        buckets = [[] for _ in range(count)]
        for q in rows:
            buckets[n.key(q[1], count)-1].append(q)
        original = n.pages(rows, count)
        results.append(trial(original, 0, buckets))
        for width in (4, 8, 16, 32, 64):
            results.append(trial(split_directory(original, width), width, buckets))
    OUT.mkdir(exist_ok=True)
    b.save(OUT/"results.json", dict(subjects=n.N, quads=len(rows), tests=results))
    for r in results:
        print(*(r.get(k, "-") for k in ("pages", "entries_per_leaf", "archive", "total_metadata",
              "top_directory", "leaf_min", "leaf_max", "cold_median", "cold_p95", "cached_median")))


if __name__ == "__main__":
    main()
