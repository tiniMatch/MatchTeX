import { readTable, cellField,cellText, type Grid } from './table.ts'
import { contentsTitle, changedRange, editRange, escapeText, writingFields, type Field, type SourceEdit } from './writing.ts'

import { emptyLibrary, type Library } from './references.ts'

export function projectPaper(source: string, fragment: boolean, library: Library = emptyLibrary) {
  const { fields, bodyEnd, opaqueTail, unclosed, definitions, refs, targets, duplicates } = writingFields(source, fragment, library)
  let text = ''
  const starts: number[] = []
  fields.forEach((f, i) => {
    if (i) text += '\n'
    starts.push(text.length)
    text += isCard(f) ? f.label : f.value
  })
  function locate(pos: number) {
    let i = starts.length - 1
    while (i >= 0 && starts[i] > pos) i--
    return { i, field: fields[i], offset: pos - starts[i] }
  }
  function range(from: number, to: number) {
    const { i, field, offset: a } = locate(from)
    const b = to - starts[i]
    if (!field || isCard(field) || b > field.value.length) return null
    return { field, a, b }
  }
  return { source, library, fields, bodyEnd, opaqueTail, unclosed, definitions, refs, targets, duplicates, text, starts, locate, range }
}
export type Paper = ReturnType<typeof projectPaper>
// The same source offset can appear at a different visual position once
// a label resolves. An IME composition and a selection need the same mapping.
export function remapPosition(before:Paper, after:Paper, pos:number) {
  if (before.source !== after.source) return
  const {field,offset,i} = before.locate(pos)
  const raw = field?.offsets[offset]
  if (raw >= 0) {
    const mapped = after.fields[i]?.offsets.indexOf(raw)
    if (mapped >= 0) return after.starts[i] + mapped
  }
}

export const isCard = (f: Field) => f.kind === 'object' || f.kind === 'include'

// An Agent can replace the file while a local editor is open. Only follow a
// complete, unchanged field that occurs exactly once in both versions.
export function followField(before: Paper, after: Paper, field: Field) {
  const raw = before.source.slice(field.from,field.to)
  if (!raw) return
  const unique = (doc: Paper) => {
    const matches = doc.fields.filter(f => f.kind === field.kind && f.to - f.from === raw.length &&
      doc.source.startsWith(raw, f.from))
    return matches.length === 1 ? matches[0] : undefined
  }
  if (unique(before) === field) return unique(after)
}

// A body field may contain several paragraphs. When an adjacent paragraph
// changed, follow only a unique, intact source line and a real math atom.
export function followInline(source:string, next:Paper, from:number, to:number) {
  const start = source.lastIndexOf('\n',from-1)+1
  const end = source.indexOf('\n',to)
  const line = source.slice(start,end < 0 ? undefined : end)
  if (!line || source.indexOf(line) !== start || source.lastIndexOf(line) !== start) return
  const at = next.source.indexOf(line)
  if (at < 0 || next.source.lastIndexOf(line) !== at ||
      (at && next.source[at-1] !== '\n') || (next.source[at+line.length] ?? '\n') !== '\n') return
  const delta = at-start
  const size = source[from-1] === '(' || source.slice(from-2,from) === '$$' ? 2 : 1
  if (next.fields.some(f => f.atoms.some(t => t.formula && f.offsets[t.start]+size === from+delta &&
      f.offsets[t.end]-size === to+delta))) return delta
}

// Only mirror metadata when it is a literal copy. Custom expressions belong to the template.
export function withMetadata(source: string, f: Field, edit: SourceEdit) {
  const toc=f.heading?.toc
  if (toc) {
    const title=source.slice(f.from,edit.from)+edit.insert+source.slice(edit.to,f.to)
    return [edit,{from:toc.title,to:toc.end-1,insert:contentsTitle(title)}]
  }
  const key = f.kind === 'title' ? 'pdftitle' : f.kind === 'author' ? 'pdfauthor' : ''
  if (!key || f.atoms.length || f.marks.length) return [edit]
  const target = key + '={' + source.slice(f.from, f.to) + '}'
  const match = /^[ \t]*\\hypersetup\{[^%\n]*\}/gm
  for (const line of source.matchAll(match)) {
    const at = line[0].indexOf(target)
    if (at < 0) continue
    const delta = line.index! + at + key.length + 2 - f.from
    return [edit, { from: edit.from + delta, to: edit.to + delta, insert: edit.insert }].sort((a,b) => a.from - b.from)
  }
  return [edit]
}

export function paperChange(paper: Paper, from: number, to: number, text: string, raw?: string) {
  const range = paper.range(from, to)
  if (!range) return null
  const { field, a, b } = range
  const multiline = field.kind === 'body' || field.kind === 'abstract'
  const replacement = multiline ? text : text.replace(/\s*\n\s*/g, ' ')
  const edit = editRange(field, a, b, raw ?? escapeText(replacement))
  if (!edit) return null
  return { edits: withMetadata(paper.source, field, edit), cursor: from + replacement.length }
}

export function applyEdits(source: string, edits: SourceEdit[]) {
  for (const e of edits.slice().reverse()) source = source.slice(0, e.from) + e.insert + source.slice(e.to)
  return source
}

export function toggleMark(paper: Paper, from: number, to: number, style: 'bold' | 'italic') {
  const r = paper.range(from, to)
  if (!r || !['body', 'item', 'abstract'].includes(r.field.kind)) return null
  const { field: f, a, b } = r
  const mark = f.marks.find(m => a >= m.start && b <= m.end && m.style === style)
  if (a === b) return null
  if (mark) {
    const start = f.offsets[mark.start], end = f.offsets[mark.end]
    const open = paper.source.slice(start, mark.inner)
    // Split the original command around the selection, retaining e.g. textit vs emph.
    const left = a === mark.start ? mark.inner : f.offsets[a]
    const right = b === mark.end ? end - 1 : f.offsets[b]
    const before = a === mark.start ? '' : paper.source.slice(start,left) + '}'
    const after = b === mark.end ? '' : open + paper.source.slice(right,end)
    return {from:start,to:end,insert:before + paper.source.slice(left,right) + after}
  }
  const selected = f.value.slice(a, b)
  if (!selected || /[\\{}~^\n]/.test(selected) || f.atoms.concat(f.marks).some(m => a < m.end && b > m.start)) return null
  const range = editRange(f, a, b, (style === 'bold' ? '\\textbf{' : '\\emph{') + escapeText(selected) + '}')
  return range
}

export function textDiff(old: string, text: string) {
  const { a, b, c } = changedRange(old, text)
  return { from: a, to: b, insert: text.slice(a, c) }
}

// Plain text leaves the tab, including when quoted in an external Agent.
// Never send a formula widget's abbreviated accessibility text as its meaning.
export function clipboardText(doc:Paper, from:number, to:number, media?:(from:number,to:number,i:number,grid?:Grid)=>void) {
  let text='', at=from
  function write(start:number,end:number,value:string) {
    if (start<from || end>to) return
    text+=doc.text.slice(at,start)+value
    at=end
  }
  for (let i=doc.locate(from).i; i>=0 && i<doc.fields.length && doc.starts[i]<to; i++) {
    const f=doc.fields[i], pos=doc.starts[i]
    for (const t of f.atoms) {
      if (t.note!==undefined) write(pos+t.start,pos+t.end,'〔注：'+t.note+'〕')
      if (t.formula) write(pos+t.start,pos+t.end,'\\('+t.formula+'\\)')
    }
    if (f.kind==='object' && pos>=from && pos+f.label.length<=to && (f.picture || f.label==='表格')) {
      const grid=f.picture ? undefined : readTable(doc.source,f) || undefined
      const data = grid ? grid.map(row=>row.map(c=>{
        const value=cellField(c,doc.library)
        return c.covered?'':value ? cellText(value)+(c.unit || '') : c.raw
      }).join('\t')).join('\n') :
        f.picture ? '〔插图〕' : '〔表格〕'
      const start=text.length+pos-at
      write(pos,pos+f.label.length,data)
      media?.(start,text.length,i,grid)
    }
    if (f.equations) {
      const rows=f.equations
      const tex=rows.length===1 && !rows[0].aligned ? rows[0].tex :
        '\\begin{aligned}'+rows.map(r=>r.tex).join('\\\\')+'\\end{aligned}'
      write(pos,pos+f.label.length,'\\['+tex+'\\]')
    }
  }
  return text+doc.text.slice(at,to)
}
