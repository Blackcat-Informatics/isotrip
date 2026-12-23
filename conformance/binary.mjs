// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Exercise the frozen independent consumer without modifying its manifests.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { decode } from '../reference/isotrip-0.3/wire-00-02/verify.mjs'

const kit = new URL('../reference/isotrip-0.3/wire-00-02/', import.meta.url)
const read = path => readFileSync(new URL(path, kit))
const source = process.argv[2]
if (source === "manifest") {
    for (const path of ['manifest.json', 'compact/manifest.json']) {
        for (const { file, error, expected } of JSON.parse(read(path))) {
            const counts = error ?? [expected.quads, expected.names, expected.assets.length].join(',')
            process.stdout.write(file + '\t' + counts + '\n')
        }
    }
} else if (source.startsWith('vectors/')) {
    // Only blank-free inputs enter this comparison. Row order has no meaning.
    function unit(bytes) {
        const { logical, assets, assetRows } = decode(bytes)
        const sorted = rows => rows.map(row => JSON.stringify(row)).sort()
        return { names: sorted(logical.names), quads: sorted(logical.quads), assets, assetRows }
    }
    assert.deepEqual(unit(readFileSync(0)), unit(read(source)))
}

if (source === 'refusals') {
    for (const series of ['chunks', 'columns', 'gpd']) {
        const { refusals, externalPins } = JSON.parse(read(series + '/results.json'))
        for (const [name, code] of Object.entries(refusals)) {
            const file = series === 'columns' ? name : 'bad-' + name + '.itp'
            process.stdout.write([series + '/' + file, code, externalPins?.[name] ?? ''].join('\t') + '\n')
        }
    }
}
if (source === 'joins') {
    const { selection, rules } = JSON.parse(read('../ontology/engine.json'))
    for (const iris of [selection.joinedIRIs, rules.matchingIRIs]) {
        process.stdout.write(iris.join('\t') + '\n')
    }
}
