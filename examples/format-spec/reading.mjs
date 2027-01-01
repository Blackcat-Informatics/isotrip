// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Assemble the declared inputs for a small, reproducible publication.
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

export function reference(label, destination) {
  return '[' + label + '](' + destination + ')'
}

export function reading(folder) {
  mkdirSync(folder)
  const write = (name, data) => writeFileSync(resolve(folder,name),data)
  write('LICENSE','CC-BY-4.0')
  write('sample.bin',Buffer.from('d8ff000055f8','hex'))
  write('reading.md',`# Reading a sample

**R-1.** A receiver MUST use the selected definition to decide whether temperature may be absent.

## Presence

| Bit | Element | Value |
| --- | --- | --- |
| 32 | First | Present |
| 33 | Second | Absent |

- Read the ${reference('sample','sample.bin')}.
- Compare the result under each definition.

## Scale

The load is measured in tenths of a percent. $-123 × 10^{-1}$ [^unit]

[^unit]: The declared unit applies after scaling.
`)
  const recipe = [
    ['edition','urn:example:guide','1','Reading a sample','Inspect a placed field','local','LICENSE'],
    ['authoring','.md','application/n-quads'],['document','','Normative','*'],
    ['source','reading.md'],['source','sample.bin']
  ]
  for (const name of ['reading','reading-required','wide','stream','forward']) {
    for (const ext of ['pin','cbor']) {
      const file = name + '.' + ext
      copyFileSync(new URL('../definitions/' + file,import.meta.url),resolve(folder,file))
      recipe.push(['source',file])
    }
    recipe.push([name === 'forward' ? 'mapping' : 'definition',name,name+'.pin',name+'.cbor'])
  }
  recipe.push(
    ['walk','optional','reading','sample.bin'],['walk','required','reading-required','sample.bin'],
    ['page','rules','Guide','Obligations and evidence'],
    ['page','machine','Map','Presence and admission'],
    ['node','machine','start','state','Read','Read the physical image.'],
    ['node','machine','admit','state','Admit','The selected definition permits an absent element.'],
    ['node','machine','refuse','state','Refuse','The definition excludes an absent element.'],
    ['node','machine','record','production','Sample','Two temperatures, two presence bits, a level and a load'],
    ['node','machine','flags','production','Presence','One bit for each temperature'],
    ['link','machine#record','contains','machine#flags'],
    ['link','machine#flags','field','reading#field-2'],
    ['link','machine#start','optional','machine#admit'],
    ['link','machine#start','mandatory','machine#refuse'],
    ['link','machine#admit','example','optional#example'],
    ['link','machine#refuse','example','required#example'],
    ['node','rules','role','role','Receiver','Consumes the sample'],
    ['node','rules','reader','implementation','Example receiver','Revision 1'],
    ['node','rules','result','observation','Accepted','Optional element absent'],
    ['link','rules#role','defines','reading.md#R-1'],
    ['link','reading#field-2','governed-by','reading.md#R-1'],
    ['link','reading-required#field-2','governed-by','reading.md#R-1'],
    ['link','reading.md#R-1','positive','optional#example'],
    ['link','reading.md#R-1','negative','required#example'],
    ['link','optional#example','observation','rules#result'],
    ['link','rules#result','implementation','rules#reader'],
    ['link','optional#example','counterpart','required#example'])
  write('format-spec.tsv',recipe.map(row=>row.join('\t')).join('\n')+'\n')
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) reading(process.argv[2])
