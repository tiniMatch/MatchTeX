import { visibleSource, declaredPackages } from './structure.ts'
import { mathEnd } from './math.ts'
import { groupEnd } from './tex.ts'
import { editRange, escapeText, inlineField, type SourceEdit, type Field } from './writing.ts'
import { emptyLibrary, englishPaper, type Library } from './references.ts'
import { mixedMath } from './paste.ts'

// The editable slice is always inside structural commands. Keep their braces,
// delimiters and units in the source even when the entire value is replaced.
export type Cell = {
  from:number; to:number; raw:string; original:string; style?:string
  colspan?:number; rowspan?:number; covered?:boolean
  repeat?:{from:number; to:number}
  numeric?:boolean; unit?:string; before?:string; after?:string
}
export type Grid = Cell[][]
const number=/^[+-]?(?:\d+\.?\d*|\.\d+)$/
export function validCell(c:Cell) { return !c.numeric || !c.raw || number.test(c.raw) }
export function emptyCell(raw=''):Cell { return {from:0,to:0,raw,original:''} }

function cell(raw:string,pos:number):Cell {
  const body=raw.trim(), from=pos+raw.indexOf(body)
  let value=body, inner=0
  const styles:string[]=[]
  while (value) {
    const m=/^\\(textbf|textit|emph|texttt|makecell|shortstack|mbox)(?:\[[lcrtb]+\])?\{/.exec(value)
    if (!m || groupEnd(value,m[0].length-1)!==value.length) break
    if (m[1]==='textbf') styles.push('bold')
    if (m[1]==='textit' || m[1]==='emph') styles.push('italic')
    if (m[1]==='texttt') styles.push('mono')
    inner+=m[0].length
    value=value.slice(m[0].length,-1)
  }
  // A plain measurement is editable as a number without opening a formula.
  const numeric=/^(\$|\\\()([+-]?(?:\d+\.?\d*|\.\d+))((?:\\(?:text|mathrm)\{[^{}]*\}|\\mu\b|\\%|\\,|\s)*)(\$|\\\))$/.exec(value)
  let unit=''
  if (numeric) {
    inner+=numeric[1].length
    value=numeric[2]
    unit=numeric[3].replace(/\\mu\b/g,'μ').replace(/\\(?:text|mathrm)\{([^{}]*)\}/g,'$1').replace(/\\%/g,'%').replace(/\\,/g,' ')
  }
  return {from,to:from+body.length,raw:value,original:value,style:styles.join(' '),numeric:!!numeric,unit,
    before:body.slice(0,inner),after:body.slice(inner+value.length)}
}

export function cellField(c:Cell,library:Library=emptyLibrary) {
  return inlineField(c.raw,0,c.raw.length,library)
}

export function cellText(f:Field,from=0,to=f.value.length) {
  let result='', at=from
  for (const a of f.atoms) {
    if (!a.formula || a.start<from || a.end>to) continue
    result+=f.value.slice(at,a.start)+'\\('+a.formula+'\\)'
    at=a.end
  }
  return (result+f.value.slice(at,to)).replace(/\u200b/g,'')
}

// Map the selection through the original LaTeX exactly once. Never re-encode
// the rest of a sentence, or remove a reference when replacing adjacent prose.
export function changeCell(c:Cell,f:Field,a:number,b:number,insert:string) {
  if (c.covered || c.numeric && !/^[+\d.-]*$/.test(insert) || f.atoms.some(t=>!t.formula && a<t.end && b>t.start)) return
  const edit=editRange(f,a,b,insert)
  if (!edit) return
  if (a===b && insert) {
    // Appending to a styled line in a multi-line header should not put
    // the last character outside the formatting command.
    const line=f.marks.find(m=>(a===m.start || a===m.end) &&
      (!m.start || f.value[m.start-1]==='\n') && (m.end===f.value.length || f.value[m.end]==='\n'))
    if (line) edit.from=edit.to=a===line.start ? line.inner : f.offsets[line.end]-1
  }
  return c.raw.slice(0,edit.from)+edit.insert+c.raw.slice(edit.to)
}

export function withoutUnit(text:string,c:Cell) {
  return c.unit && text.endsWith(c.unit) ? text.slice(0,-c.unit.length) : text
}

export function cellPaste(text:string,notify?:(message:string)=>void) {
  const mix=mixedMath(text)
  if (mix.notice) notify?.(mix.notice)
  return mix.raw?.replace(/\n\\\[/g,'\\(').replace(/\\\]\n/g,'\\)') ?? escapeText(text)
}

// Preserve the shape of merged headings. Hidden continuations must be empty.
function header(raw:string,pos:number): Cell | null {
  // A zero-width strut changes row height, not the contents of this cell.
  const spacer=/^\s*\\rule(?:\[[^\]]*\])?\{0(?:pt|mm|cm|em|ex|in|bp)\}\{[^{}]*\}\s*/.exec(raw)
  if (spacer) {raw=raw.slice(spacer[0].length);pos+=spacer[0].length}
  const span=/^\s*\\multi(column|row)\{([1-9]\d*)\}\{[^{}]+\}\{/.exec(raw)
  if (!span) return /\\multi(?:column|row)\b/.test(raw) ? null : cell(raw,pos)
  const a=span[0].length, b=groupEnd(raw,a-1)
  if (b<0 || raw.slice(b).trim()) return null
  const c=cell(raw.slice(a,b-1),pos+a)
  if (span[1]==='column') c.colspan=Number(span[2])
  else c.rowspan=Number(span[2])
  return c
}

// Split at top-level separators only. A multiline heading can still sit above editable data.
export function readTable(source: string, field: Field): Grid | null {
  if (field.label !== '表格') return null
  const block = source.slice(field.from, field.to)
  const table = /\\begin\{(tabular[x*]?|longtable\*?)\}\s*/g
  const match = table.exec(block)
  if (!match) return null
  const end = block.indexOf('\\end{'+match[1]+'}',table.lastIndex)
  let offset = table.lastIndex
  if (end < 0 || table.test(block)) return null
  for (let i = /^tabular[x*]$/.test(match[1]) ? 2 : 1; i > 0; i--) {
    offset += /^(?:\[[tbclr]\]\s*)?/.exec(block.slice(offset))![0].length
    if (block[offset] !== '{') return null
    offset = groupEnd(block,offset)
    if (offset < 0) return null
    offset += /^\s*/.exec(block.slice(offset))![0].length
  }
  const paged=match[1].startsWith('longtable')
  if (paged && /\\end(?:last)?foot\b/.test(block)) return null
  let firstHead=0
  const rows: Grid = []
  const width=(row:Cell[])=>row.reduce((n,c)=>n+(c.colspan||1),0)
  const rule = /(?:\s+|%[^\n]*(?:\n|$)|\\(?:hline|toprule|bottomrule|midrule|addlinespace)\b(?:\[[^\]]*\])?|\\(?:cmidrule|cline)(?:\([lr]+\))?\{\d+-\d+\})*/y
  let row: Cell[] = []
  let depth = 0
  // TeX ends a row with \\ (or the end of the table), not a source newline.
  for (let i=offset; i<=end; i++) {
    if (i===offset && !row.length) {
      rule.lastIndex=i
      rule.exec(block)
      i=offset=rule.lastIndex
      if (i>=end) break
      if (paged && block.startsWith('\\endfirsthead',i)) {
        firstHead=rows.length
        offset=i+'\\endfirsthead'.length
        i=offset-1
        continue
      }
      if (paged && block.startsWith('\\endhead',i)) {
        // Only collapse genuinely identical continuation headers.
        if (firstHead) {
          const repeated=rows.splice(firstHead)
          if (repeated.length!==rows.length) return null
          for (const [r,line] of repeated.entries()) {
            if (line.length!==rows[r].length) return null
            for (const [j,c] of line.entries()) {
              const main=rows[r][j]
              if (source.slice(main.from,main.to)!==source.slice(c.from,c.to) ||
                  main.colspan!==c.colspan || main.rowspan!==c.rowspan) return null
              main.repeat={from:c.from,to:c.to}
            }
          }
          firstHead=0
        }
        offset=i+'\\endhead'.length
        i=offset-1
        continue
      }
    }
    const ch = block[i]
    const finish = i===end || block.startsWith('\\\\',i)
    if (!depth && (finish || ch === '&')) {
      if (paged && !row.length && finish && /^\\caption\b/.test(block.slice(offset,i))) {
        if (rows.length && !firstHead) return null
        i++
        offset=i+1
        continue
      }
      const c=header(block.slice(offset,i),field.from+offset)
      if (!c) return null
      row.push(c)
      if (!finish) { offset=i+1; continue }
      if (width(row)<2 || (rows.length && width(row)!==width(rows[0]))) return null
      rows.push(row)
      row=[]
      if (i===end) break
      i+=1+(/^\*?(?:\[[^\]]*\])?/.exec(block.slice(i+2))![0].length)
      offset=i+1
    } else if (ch === '$' || block.startsWith('\\(',i)) {
      const close=ch==='$' ? '$' : '\\)'
      const stop=mathEnd(block,i+close.length,close)
      if (stop<0 || stop>=end) return null
      i=stop+close.length-1
    } else if (ch === '\\') {
      if (/^\\(?:begin|end|verb|tabularnewline)\b/.test(block.slice(i))) return null
      i++
    } else if (ch === '%') return null
    else if (ch === '{') depth++
    else if (ch === '}' && --depth<0) return null
  }
  if (depth || row.length || firstHead) return null
  for (const [i,row] of rows.entries()) {
    let column=0
    for (const c of row) {
      if (c.rowspan) {
        if (i+c.rowspan>rows.length) return null
        for (let j=i+1;j<i+c.rowspan;j++) {
          const hole=rows[j][column]
          if (!hole || hole.raw || hole.colspan || hole.rowspan || rows[j].slice(0,column).some(v=>v.colspan)) return null
          hole.covered=true
        }
      }
      column+=c.colspan||1
    }
  }
  return rows.length ? rows : null
}

function cellSource(c:Cell) {
  if (c.numeric && !c.raw) return ''
  return (c.before || '')+c.raw+(c.after || '')
}

export function tableEdits(rows:Grid):SourceEdit[] {
  return rows.flat().filter(c=>!c.covered && c.original!==c.raw)
    .flatMap(c=>[c,...(c.repeat?[c.repeat]:[])].map(({from,to})=>({from,to,insert:cellSource(c)})))
    .sort((a,b)=>a.from-b.from)
}

export function tableSource(data:string|Grid, caption:string|Cell, label:string, paged=false, source='') {
  const rows = typeof data==='string' ? data.replace(/\r/g,'').replace(/\n+$/,'').split('\n').map(line=>line.split('\t').map(v=>emptyCell(escapeText(v)))) : data
  const columns=rows[0].length
  if (columns<2 || rows.length<2 || rows.some(row=>row.length!==columns)) return null
  const raw=typeof caption==='string' ? escapeText(caption.trim()) : caption.raw.trim()
  const title=raw ? ['\\caption{' + raw + '}\\label{tab:' + label + '}'] : []
  if (paged) return '\n\n'+renderPages(rows,title[0],source)+'\n\n'
  return ['','','\\begin{table}[htbp]','\\centering',...title,renderGrid(rows),'\\end{table}','',''].join('\n')
}

const row=(values:Cell[])=>values.map(c=>cellSource(c).trim()).join(' & ')+' \\\\'

export function renderPages(rows:Grid, title='', source='') {
  // longtable owns the counter. An empty optional argument omits a second
  // list entry. The template can override both the mark and caption style.
  const zh=!englishPaper(source) && /\\(?:documentclass|usepackage)(?:\[[^\]]*\])?\{[^}]*ctex/.test(source)
  const mark=zh ? '（续）' : '(continued)'
  const continued=title ? '\\caption[]{\\ifdefined\\tablecontinuedname\\tablecontinuedname\\else '+mark+'\\fi}\\\\' : ''
  return pageGrid(rows,title,continued)
}

// Older native tables have explicit spacing and sometimes a font command.
// Never infer either from the column count.
type OldLayout = {kind:'aligned'|'natural'|'legacy'; compact:boolean}
function pageGrid(rows:Grid, title:string, continued:string, old?:OldLayout) {
  const columns=rows[0].length
  const env=title ? 'longtable' : 'longtable*'
  const spacing=old && (old.compact ? 4 : 9)
  const gap=spacing ? spacing+'pt' : '\\tabcolsep'
  const total=spacing ? (columns-1)*spacing+'pt' : (columns-1)+'\\tabcolsep'
  const width='\\dimexpr(\\linewidth-'+total+')/'+columns+'\\relax'
  const spec=rows[0].map((heading,i)=>{
    // Classify the emitted cell, not an editable inner value: a reopened
    // formula may expose only its digits and keep the units separately.
    const data=rows.slice(1).map(r=>cellSource(r[i]).trim()).filter(Boolean)
    const style=old?.compact ? '>{\\scriptsize}' : ''
    // Only for exact recognition of previously generated tables.
    if (old?.kind==='legacy') return style+(data.some(x=>number.test(x)) ? 'r' : 'p{'+(.88/columns).toFixed(4)+'\\linewidth}')
    // Estimate a single line conservatively at 30 full-width characters.
    const short=Array.from(cellSource(heading).trim()).length*columns<=30
    const fixed='p{'+width+'}'
    if (old?.kind==='natural') return style+(short && data.length && data.every(x=>number.test(x)) ? 'r' : fixed)
    const numbers=data.length && data.every(x=>number.test(x.replace(/\\%$/,'')))
    if (!numbers) return style+fixed
    // Long unbreakable numbers need their natural width.
    if (short && data.some(x=>x.length*columns>48)) return style+'r'
    return style+'>{\\centering\\arraybackslash}'+fixed
  }).join('@{\\hspace{'+gap+'}}')
  const head=['\\hline',row(rows[0]),'\\hline']
  return ['\\begin{'+env+'}{@{}'+spec+'@{}}',...(title ? [title+'\\\\'] : []),
    ...head,'\\endfirsthead',...(continued ? [continued] : []),...head,'\\endhead',...rows.slice(1).map(row),'\\hline','\\end{'+env+'}'].join('\n')
}

// A chapter fragment cannot install packages into a separate main file.
export function tablePreamble(source:string) {
  const code=visibleSource(source).replace(/(?<!\\)%.*/g,s=>' '.repeat(s.length))
  const from=code.search(/^[ \t]*\\begin\{document\}/m)
  if (from<0 || /\btwocolumn\b|\\begin\{multicols\*?\}/.test(code)) return
  const loaded=declaredPackages(code.slice(0,from))
  return (caption:boolean):SourceEdit[]=>{
    const add=['longtable','array',...(caption?[]:['ltcaption'])].filter(x=>!loaded.has(x))
    let insert=add.length ? '\\usepackage{'+add.join(',')+'}\n' : ''
    // Modern longtable steps its own counter, bypassing ltcaption's
    // refstepcounter wrapper. An empty LTcaptype suppresses that step.
    const unnumbered='\\AddToHook{env/longtable*/begin}{\\def\\LTcaptype{}}'
    if (!caption && !code.slice(0,from).includes(unnumbered)) insert+=unnumbered+'\n'
    return insert ? [{from,to:from,insert}] : []
  }
}

// Conversion is opt-in and offered only for an unmodified native float
// created by this editor. Preserve its literal caption and reference key.
export function pagedReplacement(source:string,from:number,rows:Grid) {
  const start='\\begin{table}[htbp]\n\\centering\n'
  if (!source.startsWith(start,from)) return
  const title=source.slice(from+start.length,source.indexOf('\n',from+start.length))
  const caption=title.startsWith('\\caption{') ? title : ''
  const original=start+(caption ? caption+'\n' : '')+renderGrid(rows)+'\n\\end{table}'
  if (!source.startsWith(original,from)) return
  return {from,to:from+original.length,insert:renderPages(rows,caption,source)}
}

function renderGrid(rows:Grid) {
  const columns=rows[0].length
  const col='p{'+(.94 / columns).toFixed(4)+'\\linewidth}'
  return ['\\begin{tabular*}{\\linewidth}{@{\\extracolsep{\\fill}}'+Array(columns).fill(col).join('@{}')+'@{}}',
    '\\hline',row(rows[0]),'\\hline',...rows.slice(1).map(row),'\\hline','\\end{tabular*}'].join('\n')
}

export function nativePages(source:string,rows:Grid) {
  const first=rows[0][0]
  if (!first.repeat) return
  const from=source.lastIndexOf('\\begin{longtable',first.from)
  if (from<0) return
  const prefix=source.slice(from,first.repeat.from)
  const title=prefix.split('\n')[1]
  const caption=title?.startsWith('\\caption{') ? title.slice(0,-2) : ''
  const continued=/\\endfirsthead\n(\\caption\[\]\{.*\}\\\\)\n/.exec(prefix)?.[1] ?? ''
  const compact=prefix.includes('>{\\scriptsize}')
  const layouts=prefix.includes('\\tabcolsep') ? [undefined] : ['aligned','natural','legacy'] as const
  for (const kind of layouts) {
    const old=kind && {kind,compact}
    const original=pageGrid(rows,caption,continued,old)
    const to=from+original.length
    if (first.from<to && source.startsWith(original,from)) return {from,to,caption,continued,old}
  }
}

// Only rebuild the column layout when it is exactly reproducible.
export function resizableGrid(source:string, rows:Grid) {
  if (rows[0][0].repeat) {
    const pages=nativePages(source,rows)
    if (!pages) return
    const {from,to,caption,continued,old}=pages
    const line=source.indexOf('\n',from)+1
    return (grid:Grid,edit?:SourceEdit)=>{
      const title=edit ? caption.slice(0,edit.from-line)+edit.insert+caption.slice(edit.to-line) : caption
      // Preserve authored continuation text and the original layout on a
      // value edit. A column change needs new widths.
      const insert=old && (old.kind!=='aligned' || grid[0].length!==rows[0].length)
        ? renderPages(grid,title,source) : pageGrid(grid,title,continued,old)
      return {from,to,insert}
    }
  }
  const original=renderGrid(rows)
  const from=source.lastIndexOf('\\begin{tabular*}',rows[0][0].from)
  if (from<0 || rows[0][0].from>=from+original.length || !source.startsWith(original,from)) return
  return (grid:Grid)=>({from,to:from+original.length,insert:renderGrid(grid)})
}

// For an authored table, only splice regular data rows. Keep the header,
// column specification, every rule and surviving row's exact TeX.
export function resizableRows(source:string,rows:Grid) {
  if (rows.length<2 || rows.some(row=>row.some(c=>c.colspan || c.rowspan))) return
  const body=rows.slice(1)
  const first=body[0][0].from
  const from=source.lastIndexOf('\n',first-1)+1
  const end=source.indexOf('\n',body.at(-1)!.at(-1)!.to)
  if (!from || end<0 || from<=rows[0].at(-1)!.to) return
  const lines=source.slice(from,end).split('\n')
  if (body.length!==lines.length) return
  const originals=new Map<number,{text:string;at:number}>()
  let at=from
  for (const [i,text] of lines.entries()) {
    const row=body[i]
    if (!/\\\\\s*$/.test(text) || /\\(?:begin|end|.*rule|[ch]line|addlinespace|rowcolor|noalign|label|footnote)\b|(?<!\\)%/.test(text) ||
        row[0].from<at || row.at(-1)!.to>at+text.length) return
    originals.set(row[0].from,{text,at})
    at+=text.length+1
  }
  return (grid:Grid):SourceEdit[]=>{
    const insert=grid.slice(1).map(row=>{
      const original=originals.get(row[0].from)
      if (!original) return row.map(c=>c.raw).join(' & ')+' \\\\'
      let line=original.text
      for (const c of [...row].reverse()) {
        if (c.original!==c.raw) line=line.slice(0,c.from-original.at)+cellSource(c)+line.slice(c.to-original.at)
      }
      return line
    }).join('\n')
    return [...tableEdits([grid[0]]),{from,to:end,insert}]
  }
}

// Collect the entire rectangle before replacing any data. A merged header
// or a formula in the last cell must leave the first cell intact.
export function pasteCells(grid:Grid,i:number,j:number,data:string[][],notify?:(message:string)=>void) {
  const changes:[Cell,string][]=[]
  for (const [y,row] of data.entries()) {
    const target=grid[i+y]
    if (!target || row.length!==data[0].length || target.slice(0,j).some(c=>c.colspan)) return false
    for (const [x,input] of row.entries()) {
      const c=target[j+x]
      if (!c || c.covered || c.colspan || c.rowspan) return false
      const text=withoutUnit(input,c)
      if (c.numeric && text && !number.test(text)) return false
      const f=cellField(c)
      const raw=cellPaste(text,notify)
      if (!f || f.atoms.length || f.marks.length || raw===undefined) return false
      changes.push([c,raw])
    }
  }
  for (const [c,raw] of changes) c.raw=raw
  return true
}

// A proof may replace the project while the sheet is open. Only carry edits
// across when the complete, still-visible table is identical and unique.
export function relocateTable(base:string, current:string, from:number, to:number, edits:SourceEdit[], fields:Field[]) {
  // This displacement belongs exclusively to the unchanged table.
  if (edits.some(e=>e.from<from || e.to>to)) return
  const block=base.slice(from,to)
  const at=current.indexOf(block)
  if (!block || at<0 || current.lastIndexOf(block)!==at ||
      base.indexOf(block)!==from || base.lastIndexOf(block)!==from ||
      !fields.some(f=>f.from===at && f.to===at+block.length && f.label==='表格')) return
  const delta=at-from
  return edits.map(e=>({...e,from:e.from+delta,to:e.to+delta}))
}
