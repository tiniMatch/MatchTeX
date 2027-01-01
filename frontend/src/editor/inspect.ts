import { writingFields } from './writing.ts'

// Local to the browser. No workspace, authorization or PDF is needed.
export function inspect(source: string) {
  const { fields, bodyEnd, opaqueTail, unclosed } = writingFields(source)
  const lines = source.split('\n')
  const at = (offset: number) => source.slice(0, offset).split('\n').length
  const line = at(bodyEnd)
  return {
    appendBefore: opaqueTail || unclosed ? null : { line, text: lines[line-1] },
    fields: fields.filter(f => f.kind !== 'body' || f.label !== '正文' || !f.value)
      .map(f => ({ line: at(f.from), kind: f.kind, label: f.label, text: f.value.slice(0, 60) })),
  }
}
