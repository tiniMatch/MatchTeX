import { pictureResolver } from './materials.ts'
import { coverRows, coverCommand, hasCoverFields } from './cover.ts'
import { groupEnd } from './tex.ts'
import { documentTail, headingAliases, scanStructure, verbEnd, visibleSource } from './structure.ts'
import { mathEnd, expressions, removableDisplay, type Expression } from './math.ts'
import { abstractName, englishPaper, captionId, readCaption, printedNumber, citeName, texLibrary, uniqueKeys, emptyLibrary, type Library, type Target, type Reference } from './references.ts'
// A writing surface over source ranges, not a second document format.
export type Kind = 'title' | 'author' | 'meta' | 'abstract' | 'heading' | 'body' | 'item' | 'object' | 'include'
export type Field = {
  kind: Kind
  label: string
  from: number
  to: number
  value: string
  offsets: number[] // UTF-16 source position, or -1 inside a protected command
  number?: string
  block?: {from:number;to:number}
  list?: {from:number;to:number; items:number[]}
  heading?: {at:number; wrapperFrom?:number; command:string; numbered:boolean; label?:string; toc?:{at:number;title:number;end:number}}
  caption?: {kind:'图'|'表'; above:boolean; key?:string; canLabel:boolean; hidden?:boolean}
  marked?: boolean
  definition?: string
  paired?: boolean
  path?: string
  equations?: Expression[]
  picture?: {path:string;from:number;to:number}
  placeholder?: boolean
  front?: 'abstract' | 'keywords'
  atoms: { start: number; end: number; key?: string; cite?: boolean; link?:Target; formula?: string; note?:string; superscript?:boolean }[]
  marks: { start: number; end: number; inner: number; style: 'bold' | 'italic' | 'sup' | 'sub' | 'strike' | 'underline' | 'mono' | 'styled' }[]
  prefix: string
  suffix: string
}
export type SourceEdit = { from: number; to: number; insert: string }
const escapes: Record<string, string> = {
  '%': '\\%', '&': '\\&', '#': '\\#', '_': '\\_', '$': '\\$', '{': '\\{', '}': '\\}',
  '\\': '\\textbackslash{}', '~': '\\textasciitilde{}', '^': '\\textasciicircum{}',
}
const literalText=/^(?:[^{}$%~\\\n^_#&]|\\(?:[{}%&#_$]|text(?:asciitilde|asciicircum|backslash)\{\}))*$/
const literals = new Map(Object.entries(escapes).map(([ch, tex]) => [tex, ch]))

export function escapeText(text: string) {
  return text.replace(/[\\%&#_$~^{}]/g, ch => escapes[ch]).replace(/\r?\n/g, '\n\n')
}

export function inlineField(raw:string,from:number,to:number,library:Library,mode:'cell'|'run'='cell') {
  const f:Field={kind:'body', label:'', from, to, value:'', offsets:[from], atoms:[], marks:[], prefix:'', suffix:''}
  if (projectText(raw.slice(from,to),f,library.refs,library.targets,library.numbers,library.printedCites,library.superscript,mode)) return f
}

function projectText(raw: string, field: Field, refs: Reference[], targets: Target[], numbers?:Library["numbers"], cites?:Library["printedCites"], superCite=false, cell:false|'cell'|'run'=false) {
  const re = /\\(?:[a-zA-Z@]+\*?|.)|\$\$?|[{}%~]|\n\n?/g
  let pos = 0
  function append(text: string) {
    for (let n = 0; n < text.length; n++) field.offsets.push(field.from + ++pos)
    field.value += text
  }
  for (let m; (m = re.exec(raw));) {
    append(raw.slice(pos, m.index))
    const cmd = m[0]
    let end = re.lastIndex
    const secondArg=cmd==='\\textcolor' || cmd==='\\href'
    if (secondArg && raw[end]==='{') {
      const first=groupEnd(raw,end)
      if (first>0 && raw[first]==='{') end=first
    }
    if (/^\\(?:textbf|textit|emph|textsuperscript|textsubscript|sout|underline|texttt|textrm|textsf|textnormal|textsc|textcolor|href|mbox)$/.test(cmd) && raw[end] === '{' && (!secondArg||end>re.lastIndex)) {
      const close = groupEnd(raw, end)
      const content = raw.slice(end + 1, close - 1)
      // A formatted table heading can contain inline math. Reuse the same
      // offsets for one styled run, without expanding nested macros.
      const nested=cell==='cell' && close>0 && content && !literalText.test(content)
        ? inlineField(raw,end+1,close-1,{refs,targets,numbers,printedCites:cites,superscript:superCite},'run') : undefined
      if (close>0 && content && (literalText.test(content) || nested?.value && !nested.marks.length)) {
        const start = field.value.length
        const inner = field.from + end + 1
        if (nested) {
          field.value+=nested.value
          for (const x of nested.offsets.slice(1)) field.offsets.push(x<0 ? x : field.from+x)
          for (const t of nested.atoms) field.atoms.push({...t,start:t.start+start,end:t.end+start})
        } else {
          pos = end + 1
          for (const token of content.matchAll(/\\(?:[{}%&#_$]|text[a-z]+\{\})|[\s\S]/g)) {
            pos += token[0].length
            field.value += literals.get(token[0]) ?? token[0]
            field.offsets.push(field.from + pos)
          }
        }
        field.marks.push({ start, end: field.value.length, inner, style: cmd === '\\textbf' ? 'bold' : cmd === '\\textsuperscript' ? 'sup' : cmd === '\\textsubscript' ? 'sub' : cmd === '\\sout' ? 'strike' :
          cmd === '\\underline' ? 'underline' : cmd === '\\texttt' ? 'mono' :
          cmd === '\\emph' || cmd === '\\textit' ? 'italic' : 'styled' })
        field.offsets[field.value.length] = field.from + close
        pos = re.lastIndex = close
        continue
      }
    }
    let key: string | undefined
    let formula: string | undefined
    let note: string | undefined
    let cite = false
    let link: Target | undefined
    let text = cmd
    if (cmd === '%' || cmd === '}') return false
    if (cmd==='\\verb' || cmd==='\\verb*') {
      const stop=verbEnd(raw,end)
      if (stop<0) return false
      text='〈'+raw.slice(end+1,stop-1)+'〉'
      end=stop
    } else if (cmd.startsWith('\n')) text = cell ? ' ' : '\n'
    else if (cmd === '\\textgreater') text = '>'
    else if (cmd === '\\textless') text = '<'
    else if (cmd === '~') text = ' '
    else if (literals.has(cmd)) text = literals.get(cmd)!
    else if (cmd.startsWith('$') || cmd === '\\(') {
      const close = cmd === '\\(' ? '\\)' : cmd
      const stop = mathEnd(raw, end, close)
      if (stop < 0) return false
      formula = raw.slice(end, stop).trim()
      const math = formula.replace(/\\(?:text|mathrm)\{([^{}]*)\}/g, '$1').replace(/\\%/g, '%')
      text = cell ? '\ufffc' : '〈' + (math.length > 65 ? '公式' : math) + '〉'
      end = stop + close.length
    } else {
      if (cmd === '{') end--
      while (raw[end] === '[') {
        const stop = raw.indexOf(']', end)
        if (stop < 0) return false
        end = stop + 1
      }
      while (raw[end] === '{') {
        end = groupEnd(raw, end)
        if (end < 0) return false
      }
      const token = raw.slice(pos, end)
      const citation = /^\\textsuperscript\{(\\[a-zA-Z]*cite[pt]?\*?(?:\[[^\]]*\])*\{[^{}]+\})\}$/.exec(token)?.[1] || token
      if (literals.has(token)) text = literals.get(token)!
      else if (token.startsWith('\\footnote{') && literalText.test(token.slice(10,-1))) {
        note=token.slice(10,-1).replace(/\\(?:[{}%&#_$]|text[a-z]+\{\})/g,m=>literals.get(m)!)
        text='〔注〕'
      }
      else if (/^\\[a-zA-Z]*cite[pt]?\*?(?:\[[^\]]*\])*\{[^{}]+\}$/.test(citation)) {
        cite = true
        key = citation.match(/\{([^{}]+)\}$/)?.[1]
        const keys=key!.split(',').map(k=>k.trim())
        const notes=Array.from(token.matchAll(/\[([^\]]+)\]/g), m=>m[1])
        const labels=keys.map(k=>printedNumber(cites,k))
        const numeric=labels.every(n=>n!==undefined) && /^\\(?:cite|citep|upcite|refcite|supercite)\b/.test(citation)
        const names=keys.map(k=>{
          const ref=refs.find(r=>r.key===k)
          return ref ? citeName(ref) : '待核对'
        })
        const prefix=notes.length>1 ? notes.shift()+' ' : ''
        text=(numeric ? '[' : '〔')+prefix+(numeric ? labels.join(', ') : names.join(', '))+
          (notes.length ? '，'+notes.join('，') : '')+(numeric ? ']' : '〕')
      } else if (/^\\(?:ref|eqref|autoref|pageref|cref|Cref)$/.test(cmd)) {
        key = token.match(/\{([^{}]+)\}$/)?.[1]
        const target = targets.find(t => t.key === key)
        if (/^\\(?:eq)?ref\{[^{}]+\}$/.test(token) && target) link = target
        const n = link && numbers?.[link.key]
        const name = target?.text || key || '编号'
        const short = name.split(/[$\\]/,1)[0].trim().slice(0,18)
        text = n ? (cmd === '\\eqref' ? '（'+n+'）' : n)
          : '〔' + (short ? short+(short===name ? '' : '…') : target?.kind || '编号') + '〕'
      } else if (cmd === '\\texttt' && token.endsWith('}')) text = '〈' + token.slice(8,-1).replace(/\\allowbreak\{\}/g,'').replace(/\\([%&#_$])/g,'$1') + '〉'
      else if (cmd === '\\\\') text = cell ? '\n' : ' ↵ '
      else if (cell && cmd === '\\allowbreak') text = '\u200b'
      else if (cell && /^\{[\[\]]\}$/.test(token)) text=token[1]
      else if (field.kind === 'heading' && /^\\hspace\*?\{(?:\d+\.?\d*|\.\d+)(?:em|ex|pt|bp|cm|mm|in)\}$/.test(token)) text = '　'
      else if (/^\\(?:quad|qquad|enspace|,|;| )$/.test(cmd)) {
        if (/^\\[a-z]/.test(cmd)) end+=/^[ \t]*/.exec(raw.slice(end))![0].length
        text = '　'
      }
      else {
        const label = token.match(/\{([^{}]+)\}$/)?.[1] || '内嵌内容'
        text = '〈' + label + '〉'
      }
    }
    const start = field.value.length
    field.value += text
    if (key || formula || text.length > 1) field.atoms.push({ start, end: field.value.length, key, cite, link, formula, note, superscript: note!==undefined || cite && (cmd === '\\textsuperscript' || cmd === '\\supercite' || superCite && cmd==='\\cite') })
    for (let i = 1; i < text.length; i++) field.offsets.push(-1)
    field.offsets.push(field.from + end)
    pos = re.lastIndex = end
  }
  append(raw.slice(pos))
  return true
}

const keywordLine = /^(?:\\(?:par|bigskip|medskip|smallskip|vspace\{[^{}]*\})\s*)*(?:\\noindent\s*)?(?:\\textbf\{|\{\\heiti\s+)(?:\\fontsize\{[\d.]+bp\}\{[\d.]+bp\}\\selectfont )?((?:关(?:\\? )*键(?:\\? )*[词字]|主题词|索引词|Index(?:\\? )*terms|Key(?:\\? )*words)[：:]?)\}\s*(?:\\(?:quad|enspace)\b\s*)?/i
const titles: Record<string, string> = {
  title: '论文标题', author: '作者', timu: '论文标题',
}
// A manually written contents entry can have a different, shorter title.
// Only link an adjacent copy of an unnumbered heading.
export function contentsTitle(title:string) {
  return title.replace(/\\(?:quad|qquad|enspace)\b\s*|\\?\s+/g,' ').trim()
    .replace(/(?<=[\u3400-\u9fff]) (?=[\u3400-\u9fff])/g,'')
}
const passages:Record<string,string>={
  theorem:'定理',lemma:'引理',proof:'证明',corollary:'推论',proposition:'命题',
  definition:'定义',remark:'注解',example:'例',acknowledgements:'致谢',acknowledgments:'致谢',
}
const objects: Record<string, string> = {
  flushright: '右对齐内容', tabular: '表格', tabularx: '表格', table: '表格', figure: '插图', equation: '公式', align: '公式', gather: '公式',
  thebibliography: '参考文献', titlepage: '封面', lstlisting: '程序', Verbatim: '程序清单', verbatim: '原文', center: '居中排版',
}

// A TeX block and the next sentence can share a physical line. Split only
// at structural boundaries, retaining offsets in the original (unmodified) file.
function manuscriptLines(source: string) {
  const lines: string[] = [], at: number[] = []
  let offset = 0, dollars = false
  for (const line of source.split('\n')) {
    let start = 0
    function split(pos: number) {
      if (pos <= start) return
      lines.push(line.slice(start, pos))
      at.push(offset + start)
      start = pos
    }
    if (line.includes('\\') || line.includes('$$') || line.includes('\0')) {
      let depth = 0
      for (const m of line.matchAll(/\\(?:begin|end)\{[^{}]+\}|\\(?:[A-Za-z]+\*?|.)|\$\$|[%{}]|\0+/g)) {
        const token = m[0], pos = m.index!
        const end = pos + token.length
        if (token[0]==='\0') {
          split(pos)
          lines.push('%'.padEnd(token.length))
          at.push(offset+pos)
          start=end
          continue
        }
        if (token === '%') break
        if (token === '{') { depth++; continue }
        if (token === '}') { depth--; continue }
        if (depth || pos < start) continue
        const leading = !line.slice(start, pos).trim()
        const after = (p:number) => { if (!/^\s*(?:%|$)/.test(line.slice(p))) split(p) }
        if (leading && /^\\(?:small|normalsize|selectfont|footnotesize|linespread|setlength|fontsize|vspace\*?)$/.test(token)) {
          // A layout directive may share a line with real prose.
          const args = /^(?:\\setlength|\\fontsize)$/.test(token) ? 2 : /^(?:\\linespread|\\vspace\*?)$/.test(token) ? 1 : 0
          let stop=end
          for(let i=0;i<args && stop>0;i++) {
            while (/\s/.test(line[stop] || '')) stop++
            stop=line[stop]==='{' ? groupEnd(line,stop) : -1
          }
          if (stop>0) after(stop + /^[ \t]*/.exec(line.slice(stop))![0].length)
        }
        if (!leading && /^\\(?:begin\{(?:equation|align|gather|multline|figure|table|longtable)\*?\}|(?:chapter|(?:sub){0,2}section)\*?)$/.test(token)) split(pos)
        if (/^\\(?:begin|end)\{(?:document|(?:cn?|en?|zh)?abstract\*?|summary|quote|quotation)\}$/.test(token)) {
          if (!leading) split(pos)
          after(end)
        } else if ((leading || start === pos) && /^\\(?:chapter|(?:sub){0,2}section|label|input|include)\*?$/.test(token)) {
          const head = /^\s*(?:\[[^\]]*\]\s*)?\{/.exec(line.slice(end))
          if (head) {
            const stop = groupEnd(line,end + head[0].length - 1)
            if (stop > 0) after(stop)
          }
        } else if (leading && /^\\(?:maketitle|par|newpage|clearpage|phantomsection)$/.test(token)) {
          after(end)
        } else if (token === '\\[' || token === '$$' && !dollars) {
          if (!leading) split(pos)
          dollars = token === '$$'
        } else if (token === '\\]' || token === '$$' || /^\\end\{(?:equation|align|gather|multline|figure|table|longtable)\*?\}$/.test(token)) {
          dollars = false
          after(end)
        }
      }
    }
    at.push(offset + start)
    lines.push(line.slice(start))
    offset += line.length + 1
  }
  at.push(source.length)
  return {lines, at}
}

function summaryInfo(env:string, english:boolean, title?:string) {
  const en=env==='abstract' ? english : env==='summary' || env==='abstract*' || env.startsWith('e')
  const label=env==='abstract' && title || (env==='summary' ? 'Summary' : en ? 'Abstract' : '摘要')
  return {en,label}
}

// A keyword in prose or a page with no page number says nothing about its role.
export function fragmentName(source:string,english:boolean) {
  const code=visibleSource(source).replace(/(?<!\\)%.*/g,'')
  if (hasCoverFields(source)) return '论文信息'
  if (/\\begin\{thebibliography\}/.test(code)) return '参考文献'
  const summaries=Array.from(code.matchAll(/\\begin\{((?:cn?|en?|zh)?abstract\*?|summary)\}/g),m=>summaryInfo(m[1],english))
  if (summaries.length) return summaries.some(s=>s.en!==summaries[0].en) ? '中英文摘要' : summaries[0].label
  if (/\\(?:begin\{titlepage\}|maketitle\b)/.test(code)) return '封面'
}

// Only expose ranges we can edit locally. Unsupported environments stay in CodeMirror.
export function writingFields(source: string, fragment = false, library: Library = emptyLibrary) {
  const {visible,unclosed}=scanStructure(source)
  const {body:bodyEnd, end:documentEnd} = documentTail(visible)
  let opaqueTail = false
  const fields: Field[] = []
  const declarations = new Set(library.coverDefinitions)
  const aliases = headingAliases(visible)
  let resolvePicture:ReturnType<typeof pictureResolver> | undefined
  const local = texLibrary(visible)
  const {records:refs, duplicates} = uniqueKeys([...local.refs, ...library.refs])
  const {records:targets, duplicates:ambiguous} = uniqueKeys([...local.targets, ...library.targets])
  const descriptions = targets.map(t => t.kind !== '式' ? t : {...t,text:library.numbers?.[t.key] || (/^[^\\{}_]+$/.test(t.text) ? t.text : '公式')})
  const {lines, at} = manuscriptLines(visible)
  const begin = lines.findIndex(l => /^\s*\\begin\{document\}/.test(l))
  const english=library.english ?? englishPaper(source)
  const definitions=fragment && (library.preamble || /\\(?:usepackage|RequirePackage)\b/.test(source) && hasCoverFields(source))
  const preamble=begin>=0 ? source.slice(0,at[begin]) : ''
  const abstractTitle=abstractName(preamble)
  let abstract:ReturnType<typeof summaryInfo>|undefined
  let summaryField = 0
  function finish() {
    // A starred heading with its own contents entry or keyword line can
    // serve the same purpose as an abstract environment. Only fold plain
    // front matter; an ordinary section called Summary is still a section.
    for (let i=0; i<fields.length; i++) {
      const h=fields[i]
      if (h.heading?.numbered || h.kind==='include' || h.kind==='body') break
      if (!h.heading || h.atoms.length || h.marks.length) continue
      const text=fields[i+1]
      const label=contentsTitle(h.value)
      if (text?.kind!=='body' || !/^(?:(?:中文|英文)?摘要|Abstract|Summary)$/i.test(label)) continue
      if (!h.heading.toc && fields[i+2]?.front!=='keywords') continue
      text.kind='abstract'
      text.front='abstract'
      text.label=label
      fields.splice(i,1)
    }
    // Some classes collect the keywords in the preamble and print them
    // after the abstract. Change display order only, never move a command.
    const k=fields.findIndex(f=>f.front==='keywords' && f.from<at[begin])
    let end=fields.length-1
    while (k>=0 && end>k && fields[end].kind!=='abstract') end--
    if (k>=0 && k<end && fields.filter(f=>f.front==='abstract').length===1)
      fields.splice(end,0,fields.splice(k,1)[0])
    return {fields,bodyEnd,opaqueTail,unclosed,definitions,refs,targets,duplicates:[...duplicates,...ambiguous]}
  }
  const lists: {number:number; range:NonNullable<Field['list']>}[] = []
  let slot = fragment && !source.trim()
  function add(kind: Kind, label: string, from: number, to: number, suffix = ''): void {
    const prefix = from === source.length && from > 0 && source[from - 1] !== '\n' ? '\n' : ''
    if (english) {
      if (kind==='author') label='Author'
      if (kind==='title') label='Title'
    }
    if (kind==='abstract' && abstract) label=abstract.label
    const f: Field = { kind, label, from, to, value: '', offsets: [from], atoms: [], marks: [], prefix, suffix }
    if (kind !== 'object' && kind !== 'include' && !projectText(source.slice(from, to), f, refs, descriptions, library.numbers, library.printedCites, local.superscript || library.superscript)) {
      // An opaque paragraph must not hide unrelated paragraphs either side.
      if (kind === 'body' || kind === 'abstract') {
        const content = source.slice(from,to)
        if (/\n[ \t]*\n/.test(content)) {
          for (const part of content.matchAll(/[^\n](?:[^\n]|\n(?![ \t]*\n))*/g)) {
            if (part[0].trim()) add(kind,label,from+part.index!,from+part.index!+part[0].length)
          }
          return
        }
      }
      // A failed projection may already contain a formula or mark. Those
      // offsets cannot decorate the much shorter placeholder.
      return add('object',label+'节选',from,to)
    }
    fields.push(f)
    // Never append inside a block. With no explicit end matter, a final
    // opaque environment can hide whole sections; a layout command cannot
    // by itself tell us where the manuscript ends.
    if (from<bodyEnd && (kind!=='body' || f.value.trim())) {
      opaqueTail = kind==='object' && (to>bodyEnd ||
        bodyEnd===documentEnd && label==='排版内容' && source.startsWith('\\begin{',from))
    }
  }
  function addForm(block:string,base:number) {
    const rows=coverRows(block)
    for (const row of rows) {
      const pos=base+row.offset
      add('meta',row.label,pos,row.width ? pos : pos+row.value.length)
      if (row.width) Object.assign(fields.at(-1)!,{placeholder:true,to:pos+row.value.length,
        prefix:'\\makebox['+row.width+'][c]{',suffix:'}'})
    }
    return rows.length>0
  }
  function paragraph(from: number, to: number, suffix = '') {
    add(abstract ? 'abstract' : 'body', abstract ? '摘要' : '正文', from, to, suffix)
  }
  function body(start: number, stop: number) {
    let from = at[start], to = at[stop]
    if (stop < lines.length && to > from && source[to - 1] === '\n') to--
    // One or two line breaks often separate commands. Each extra pair is a user paragraph.
    if (to > from && /^(?:\n\n)*\n(?!\n)/.test(source.slice(from, to))) from++
    if (to > from && /(?:^|[^\n])(?:\n\n)*\n$/.test(source.slice(from, to))) to--
    // A trailing comment belongs to the line. Keep it outside every editable range.
    for (let k = start; k < stop; k++) {
      const atComment = lines[k].search(/(?<!\\)(?:\\\\)*%/)
      if (atComment < 0) continue
      const end = at[k] + lines[k].indexOf('%',atComment)
      if (end > from) paragraph(from, from + source.slice(from,end).trimEnd().length)
      from = at[k + 1]
      slot = false
    }
    if (to > from || slot) {
      // A single newline in TeX is a space. Filling a blank section must
      // not consume the paragraph break before a following keyword line.
      const next=lines[stop]?.trim()
      const keys=from===to && next && (keywordLine.test(next) || next.startsWith('\\vspace{') && keywordLine.test(lines[stop+1]?.trim() || ''))
      const suffix=keys ? '\n'.repeat(Math.max(0,2-(at[stop]-from))) : from===at[stop] && stop<lines.length ? '\n' : ''
      paragraph(from,to,suffix)
    }
    slot = false
  }
  let start = 0, lineNo = 1, newline = source.indexOf('\n')
  for (let i = 0; i < lines.length; i++) {
    while (newline >= 0 && newline < at[i]) {
      lineNo++
      newline = source.indexOf('\n',newline+1)
    }
    const line = lines[i], trimmed = line.trim(), base = at[i] + line.indexOf(trimmed)
    const s = trimmed.startsWith('%') ? trimmed : trimmed.replace(/(?<!\\)%.*/, '').trimEnd()
    if (i === begin) { start = i + 1; continue }
    const meta = /^\\(title|author|timu|(?:cn?|en?|zh)?keywords?\*?)\s*\{/.exec(s)
    const keyword = keywordLine.exec(s)
    const commandHead = /^\\([A-Za-z]+)\*?\s*(?:\[[^\]]*\]\s*)?\{/.exec(s)
    const heading = commandHead && (/^(?:chapter|(?:sub){0,2}section)$/.test(commandHead[1]) || aliases.has(commandHead[1])) ? commandHead : null
    const centered = /^\\begin\{center\}(?:(?:\\(?:heiti|bfseries|selectfont|songti)|\\zihao\{-?\d+\}|\\fontsize\{[\d.]+(?:bp|pt)\}\{[\d.]+(?:bp|pt)\})\s*)+((?:[^\\{}%]|\\quad\b)+)\\end\{center\}/.exec(s)
    const match = meta || heading
    const inner = commandHead ? groupEnd(s, commandHead[0].length - 1) : -1
    if (i > begin && begin >= 0 && s === '\\thispagestyle{empty}' && fields.some(f=>f.kind==='title') && !fields.some(f=>f.kind==='body'||f.kind==='heading')) {
      const last = lines.findIndex((l,j) => j>i && /^\\(?:clearpage|newpage|begin\{(?:abstract|summary)\})\s*$/.test(l.trim()))
      if (last>i && /\\(?:centering|begin\{center\})/.test(source.slice(base,at[last])) &&
          !/\\(?:section|chapter|input|include|begin\{abstract\})\b/.test(source.slice(base,at[last]))) {
        body(start,i)
        if (!addForm(source.slice(base,at[last]),base) && !/^\\begin\{(?:abstract|summary)\}/.test(lines[last].trim()))
          add('object','封面',base,at[last])
        i=last-1
        start=last
        continue
      }
    }
    const before = begin === -1 ? !fragment || definitions : i < begin
    // A chapter may contain just the reusable cover fields, with no document wrapper.
    const cover = (before || fragment || /%\s*填写[：:]/.test(trimmed)) && coverCommand(trimmed,library.classLabels)
    if (cover) {
      if (!before) body(start,i)
      if (cover.definition) declarations.add(cover.definition)
      for (const part of cover.fields) {
        const pos=base+part.offset
        const kind=cover.title ? 'title' : part.label==='作者' ? 'author' : 'meta'
        add(kind,part.label,pos,pos+part.value.length)
        const current=fields.at(-1)!
        if (cover.marked) current.label=part.label
        current.marked=cover.marked
        current.definition=cover.definition
        current.paired=cover.fields.length>1
        if (cover.placeholder) Object.assign(current,{kind,value:'',offsets:[pos],marks:[],atoms:[],placeholder:true})
      }
      start=i+1
      continue
    }
    if (before) {
      const file=/^\\input\s*\{([^{}]+)\}$/.exec(s)?.[1]?.replace(/^\.\//,'').replace(/(?:\.tex)?$/,'.tex')
      if (file && library.chapters?.[file]==='论文信息') {
        add('include','论文信息',base,base+s.length)
        fields.at(-1)!.path=file
      }
      start = i + 1
      if (!meta) continue
      const binding=/^\\(?:author|title|timu)\s*\{\\([A-Za-z]+)\}$/.exec(s)
      if (binding && declarations.has(binding[1])) continue
    } else {
      const command = /^(?:%|\$\$|\\(?![(&%#$^_{}]|(?:textbf|emph|textit|texttt|textrm|textsf|textnormal|textsc|mbox|sout|textsuperscript|textsubscript|href|url|footnote|textcolor|underline|[a-zA-Z]*cite[pt]?|(?:eq|auto|page|c|C)?ref|LaTeX|TeX|textbackslash|textasciitilde|textasciicircum)\b))/.test(s)
      if (!match && !command && !keyword) {
        const tail = /\\par(?:\\nobreak)?$/.exec(s)
        if (tail) {
          body(start, i)
          add(abstract ? 'abstract':'body', abstract ? '摘要':'正文',base,base + tail.index)
          start = i+1
        }
        continue
      }
      if (!keyword && /^\\[A-Za-z]+\*?(?:\[[^\]]*\])?\{[^{}]*\}\s*[，。,.；：:!?\u3400-\u9fffA-Za-z]/.test(s) &&
          !/^\\(?:begin|end|section|chapter|input|include|label|vspace|setlength|newcommand|renewcommand)\b/.test(s)) continue
      // An empty paragraph at this boundary belongs to the chapter above.
      // Letting the generic comment handler skip it puts the first sentence
      // *after* the reference list as soon as a citation is added.
      if (/^% MatchTeX bibliography\s*$/i.test(s)) {
        body(start,i)
        start=i+1
        continue
      }
      // Layout commands, labels and comments may precede the first sentence.
      if (slot && at[i]!==bodyEnd && !source.slice(at[start], at[i]).trim() && !match && !keyword &&
          !(s.startsWith('\\vspace') && keywordLine.test(lines[i+1]?.trim() || '')) &&
          /^(?:%|\\(?:phantomsection|addcontentsline|markboth|begingroup|label|linespread|selectfont|vspace|setlength|fontsize|small|footnotesize|normalsize|parindent)\b)/.test(s)) {
        start = i + 1
        continue
      }
      if (/^\\(?:end\{document\}|begin\{thebibliography\}|bibliography\b|printbibliography\b)/.test(s) &&
          !fields.some(f => f.kind === 'body' || f.kind === 'include' || f.label==='参考文献')) slot = true
      if (slot && abstract && !source.slice(at[start],at[i]).trim() && /^\\(?:input|include)\{/.test(s)) slot=false
      if (slot && !abstract && fields.at(-1)?.kind==='heading' && i-start<2 && !source.slice(at[start], at[i]).trim() &&
          /^\\(?:input\{|include\{|begin\{(?:itemize|enumerate)\}|sub(?:sub)?section\b)/.test(s)) slot = false
      body(start, i)
    }
    if (/^\\(?:begin|end)\{(?:quote|quotation)\}$/.test(s)) {
      start = i + 1
      continue
    }
    const list = /^\\begin\{(enumerate|itemize)\}(?:\[([^\]]*)\])?\s*(?:%.*)?$/.exec(s)
    const item = lists.length && /^\\item(?![a-zA-Z])\s*(?!\s*\[)/.exec(s)
    const fixed = /\\begin\{minipage\}.*\\captionsetup\{[^{}]*\btype\s*=\s*(table|figure)\b/.exec(s)
    const header=/^(\\(?:pagehead|fancyhead(?:\[[LRCERO,]+\])?)\{(?:\\(?:small|footnotesize|heiti|songti|bfseries|zihao\{-?\d+\})\s+)*)((?:[^{}\\]|\\[%&#_$])*)\}$/.exec(s)
    const plain = /^\\noindent\b\s*/.exec(s)
    if (list) {
      const number = list[1] === 'itemize' ? 0 : Number(list[2]?.match(/start\s*=\s*(\d+)/)?.[1] || 1)
      lists.push({number,range:{from:base,to:-1,items:[]}})
    } else if (lists.length && /^\\end\{(?:enumerate|itemize)\}/.test(s)) {
      const closed = lists.pop()!
      if (!lists.length && source[base+s.length]==='\n') slot = true
      // A list is one movable unit only when its visible items account
      // for the whole environment. Nested or custom items stay editable in place.
      const {range}=closed
      const items=fields.slice(-range.items.length)
      if (range.items.length && /^\\end\{(?:enumerate|itemize)\}$/.test(s) &&
          !source.slice(source.indexOf('\n',range.from)+1,range.items[0]).trim() &&
          items.every((f,k)=>f.kind==='item' && f.list===range && !source.slice(f.to,range.items[k+1]??base).trim()))
        range.to=base+s.length
    } else if (item) {
      const context = lists[lists.length-1]
      const end = base + s.length
      add('item', context.number ? String(context.number++) + '.' : '•', base + item[0].length, end)
      context.range.items.push(base)
      fields[fields.length-1].list = context.range
      if (item[0] === '\\item') fields[fields.length - 1].prefix = ' '
    } else if (header) {
      add('meta','页眉',base+header[1].length,base+s.length-1)
    } else if (centered) {
      const end = base + s.indexOf('\\end{center}')
      add('heading', '标题', end - centered[1].length, end)
      slot = true
    } else if (match && inner > 0 && /^\s*(?:\\label\{[^{}]*\}\s*)?(?:%.*)?$/.test(s.slice(inner))) {
      const name = match[1].replace(/\*$/,'')
      const kind = heading ? 'heading' : name === 'author' ? 'author' : /keywords?$/.test(name) ? 'meta' : 'title'
      const title = s.slice(commandHead![0].length, inner - 1)
      const wrapper = heading && /^\\(?:textrm|textsf|textbf)\{(?:\\bfseries\s+)?([^{}\\]+)\}$/.exec(title)
      const startTitle = base + commandHead![0].length
      const keywordEn = /^e/.test(name) || match[1].endsWith('*') || /^keywords?$/.test(name) && (abstract?.en ?? english)
      const keywordLabel = kind==='meta' ? keywordEn ? 'Keywords' : '关键词' : ''
      add(kind, keywordLabel || titles[name] || (name.startsWith('sub') ? '小节标题' : '章节标题'),
        wrapper ? startTitle + title.indexOf(wrapper[1]) : startTitle, base + inner - (wrapper ? 2 : 1))
      const field = fields[fields.length-1]
      if (/keywords?$/.test(name)) field.front='keywords'
      if (heading && field.kind === 'heading') {
        field.number = library.headings?.[lineNo]
        if (!aliases.has(name)) {
          const label = /^\s*\\label\{([^{}]+)\}/.exec(source.slice(base+inner))
          field.heading = {at:base, wrapperFrom:wrapper ? startTitle : undefined, command:name, numbered:!s.startsWith('\\'+name+'*'),label:label?.[1]}
          field.block = {from:base,to:base+inner+(label?.[0].length || 0)}
          if (!field.heading.numbered && !wrapper && !field.atoms.length && !field.marks.length) {
            const toc=/^\s*\\addcontentsline\{toc\}\{([a-z]+)\}\{([^{}]*)\}/.exec(source.slice(field.block.to))
            if (toc && toc[1]===name && contentsTitle(title)===toc[2]) {
              const end=field.block.to+toc[0].length
              field.heading.toc={at:field.block.to+toc[0].indexOf('\\'),title:end-1-toc[2].length,end}
              field.block.to=end
            }
          }
        }
      }
      slot = !!heading
    } else if (keyword) {
      const title=keyword[1].replace(/\\ /g,' ')
      add('meta', title.replace(/[：:]$/,''), base + keyword[0].length, base + s.length)
      fields[fields.length-1].front='keywords'
      if (/\\(?:quad|enspace)$/.test(s) || (keyword[0]===s && /^(?:Key|Index)/i.test(title))) fields[fields.length - 1].prefix = ' '
    } else if (plain && s.length > plain[0].length && !/^\\(?:begin|rule|makebox|includegraphics)\b/.test(s.slice(plain[0].length))) {
      const end = s.length - (s.endsWith('\\par') ? 4 : 0)
      if (end >= plain[0].length) {
        paragraph(base + plain[0].length, base + end)
        if (plain[0] === '\\noindent') fields[fields.length-1].prefix = ' '
      }
    } else if (s.startsWith('\\end{document}') || s==='\\endinput') {
      return finish()
    } else if (/^\\(?:begin|end)\{(?:(?:cn?|en?|zh)?abstract\*?|summary)\}$/.test(s)) {
      slot = s.startsWith('\\begin')
      abstract = slot ? summaryInfo(s.slice(7,-1),english,abstractTitle) : undefined
      if (abstract) {
        summaryField=fields.length
      } else {
        const first=fields[summaryField]
        if (first?.kind==='abstract') first.front='abstract'
      }
    } else if (/^\\(?:input|include)\{/.test(s)) {
      const path = s.match(/\{([^{}]+)\}/)?.[1]
      if (path) {
        const full = path.replace(/^\.\//,'').replace(/(?:\.tex)?$/,'.tex')
        add('include', abstract?.label || library.chapters?.[full] || '分章', base, base + s.length)
        fields[fields.length - 1].path = path
      }
    } else if (fixed || /^\\begin\{/.test(s) || s.startsWith('\\[') || s.startsWith('$$')) {
      const env = fixed ? 'minipage' : s.match(/^\\begin\{([^{}]+)\}/)?.[1]
      const close = env ? '\\end{' + env + '}' : s.startsWith('$$') ? '$$' : '\\]'
      const name = env?.startsWith('longtable') ? 'table' : fixed?.[1] || env?.replace(/\*$/, '') || 'equation'
      let j = i
      while (j < lines.length && !lines[j].slice(i === j ? line.indexOf(s) + 2 : 0).includes(close)) j++
      if (j >= lines.length) j = lines.length - 1
      const block = source.slice(base, at[j + 1])
      if (name==='center' && lines[j+1]?.trim()==='\\begin{summary}' && /\\PaperTitle\b/.test(block)) {
        start=j+1
        i=j
        continue
      }
      if (['center','titlepage','flushleft'].includes(name)) {
        if (addForm(block,base)) {
          i=j
          start=i+1
          continue
        }
      }
      // Edit only the prose. Keep theorem options, labels and counters outside it.
      if (Object.hasOwn(passages,name)) {
        const opening=/^\\begin\{[^}]+\}(?:\[[^\]\n]*\])?\s*(?:\\label\{[^{}]*\}\s*)?/.exec(block)
        const text=opening && block.slice(opening[0].length,block.indexOf(close)).trimEnd()
        if (opening && text && block.trimEnd().endsWith(close) &&
            !/\\(?:begin|end|label|input|include|item|par)\b|\\\[|\$\$|(?<!\\)%/.test(text)) {
          const pos=base+opening[0].length
          add('body',passages[name],pos,pos+text.length)
          i=j
          start=i+1
          continue
        }
      }
      const caption = (name === 'figure' || name === 'table') && readCaption(block)
      const rows = expressions(block,base)
      const label = rows.length ? '公式' : objects[name] || '排版内容'
      add('object', label === '表格' && /\\begin\{(?:Verbatim|lstlisting)\}/.test(block) ? '代码表' : label, base, at[j + 1])
      const card = fields[fields.length-1]
      if (rows.length) card.equations = rows
      const end = block.trimEnd()
      if ((rows.length || name === 'figure' || name === 'table' || name === 'tabular' || name === 'tabularx') &&
          end.endsWith(close) && end.length > close.length && !/^\s*\\label\b/.test(source.slice(base+end.length))) {
        card.block = {from:base,to:base+end.length}
      }
      if (name === 'figure') {
        const files = [...block.matchAll(/\\includegraphics\s*(?:\[[^\]]*\])?\s*\{([^{}\\%]+)\}/g)]
        const file = files[0]
        if (files.length === 1 && !/\bpage\s*=/.test(file[0]) && !block.slice(0,file.index).split('\n').pop()!.includes('%')) {
          const to = base + file.index! + file[0].length - 1
          resolvePicture ??= pictureResolver(visible,library.pictures)
          const path=resolvePicture(file[1])
          if (path) card.picture = {path,from:to-file[1].length,to}
        }
      }
      if (caption) {
        const content = block.search(/\\(?:includegraphics\b|begin\{(?:tabular\*?|tabularx|tabulary|longtable|tikzpicture|tabularray|tblr)\})/)
        const kind = name === 'figure' ? '图' : '表'
        add('meta', kind+'题', base+caption.from, base+caption.to)
        const title = fields[fields.length-1]
        if (title.kind === 'meta') {
          const captions=env==='longtable' ? block.replace(/\\endfirsthead[\s\S]*?\\endhead\b/,'') : block
          const canLabel = !caption.hidden && !fixed && !/\\(?:label|subfloat|subcaption|begin\{sub(?:table|figure)\})/.test(block) &&
            captions.match(/\\caption\b/g)?.length === 1
          const id = captionId(kind,caption.short ?? block.slice(caption.from,caption.to))
          if (!caption.hidden) title.number = (caption.key && library.numbers?.[caption.key]) || library.captions?.get(id)
          card.caption = title.caption = {kind, above:env?.startsWith('longtable') ? caption.from < block.indexOf('\\\\') : caption.from < content, key:caption.key, canLabel, hidden:caption.hidden}
          if (title.caption.above) fields.splice(fields.length-2,2,title,card)
        }
      }
      slot = name === 'figure' || name === 'table' || !!rows.length
      i = j
    } else if (/^\\(?:VerbatimInput|includegraphics|bibliography|printbibliography|lstinputlisting|item)\b/.test(s) || match ||
        (/^\\/.test(s) && /[\u3400-\u9fff]/.test(s) && !/^\\(?:label|addcontentsline|markboth|BackPage|AtBeginEnvironment|AtEndEnvironment|renewcommand|newcommand|clearpage|phantomsection)\b/.test(s))) {
      add('object', /^\\(?:bibliography|printbibliography)\b/.test(s) ? '参考文献' : /\\includegraphics\b/.test(s) ? '插图' : /\\(?:VerbatimInput|lstinputlisting)\b/.test(s) ? '程序清单' : '排版内容', base, base + s.length)
    }
    start = i + 1
  }
  if (unclosed) slot=false
  if (begin >= 0 || fragment && !definitions) body(start, lines.length)
  return finish()
}

export function changedRange(old: string, value: string) {
  let a = 0, b = old.length, c = value.length
  while (a < b && a < c && old[a] === value[a]) a++
  while (b > a && c > a && old[b - 1] === value[c - 1]) { b--; c-- }
  if (a > 0 && /[\uD800-\uDBFF]/.test(old[a - 1])) a--
  if (b < old.length && /[\uDC00-\uDFFF]/.test(old[b])) { b++; c++ }
  return { a, b, c }
}

// Translate just the native edit. A partial command can never be overwritten.
export function proseEdit(field: Field, value: string): SourceEdit | null {
  const { a, b, c } = changedRange(field.value, value)
  return editRange(field, a, b, escapeText(value.slice(a, c)))
}

// A numbered equation in an imported chapter may not have a label yet.
// Offer it locally and add a label only when the writer inserts a reference.
export function unlabelledEquations(source:string, fields:Field[]) {
  return fields.flatMap(({from,to,equations})=>{
    if (equations?.length !== 1 || !source.startsWith('\\begin{equation}',from)) return []
    const row = equations[0]
    if (row.key || /\\(?:label|tag|nonumber|notag)\b/.test(row.tex) || !removableDisplay(source,from,to,row)) return []
    return [{at:row.from, text:row.tex}]
  })
}

export function unlabelledTargets(source:string, fields:Field[]) {
  const targets:{kind:Target['kind'];at:number;text:string;number?:string}[] = unlabelledEquations(source,fields).map(t=>({...t,kind:'式'}))
  for (const f of fields) {
    if (f.heading?.numbered && !f.heading.label && f.block && f.value.trim() &&
        !/^\s*(?:%[^\n]*\s*)?\\label\b/.test(source.slice(f.block.to)))
      targets.push({kind:'章节',at:f.block.to,text:f.value,number:f.number})
    if (f.kind === 'meta' && f.caption?.canLabel && f.value.trim())
      targets.push({kind:f.caption.kind,at:f.to+1,text:f.value,number:f.number})
  }
  return targets
}

export function editRange(field: Field, a: number, b: number, insert: string): SourceEdit | null {
  if (field.kind === 'object' || field.kind === 'include' || a < 0 || b > field.value.length) return null
  if (field.paired && insert.includes(',')) return null
  let from = field.offsets[a], to = field.placeholder ? field.to : field.offsets[b]
  for (const mark of field.marks) {
    if (a >= mark.end || b <= mark.start) continue
    if (a >= mark.start && b <= mark.end && (insert || a !== mark.start || b !== mark.end)) {
      if (insert.includes('\n')) return null
      if (a === mark.start) from = mark.inner
      if (b === mark.end) to = field.offsets[mark.end] - 1
    } else if (a > mark.start || b < mark.end) return null
  }
  if (from < 0 || to < 0 || field.atoms.some(t => !t.key && !t.formula && t.note===undefined && a < t.end && b > t.start)) return null
  return { from, to, insert: (a === 0 ? field.prefix : '') + insert + field.suffix }
}
