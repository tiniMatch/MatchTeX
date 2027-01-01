import { visibleSource } from './structure.ts'
import { groupEnd } from './tex.ts'
import { expressions, previewMath } from './math.ts'
// Search metadata only. The TeX engine owns sorting, labels and punctuation.
export type CitationPoint = {
  direct?: string
  link?: Target
  source: string; keys?: string; from?: number; to?: number; literal?: string; prefix?: string; suffix?: string
}
export type Target = { hidden?:boolean; number?:string; key: string; text: string; kind: '图' | '表' | '式' | '章节' }
export type Reference = { at?: number; key: string; text: string; label?: string; url?: string }
export type CitationNumbers = { labels:Record<string,number>; order:string[] }
export type Library = {
  pictures?: import('./materials.ts').Pictures
  occurrences?:(key:string)=>{text:string;open:()=>void}[]
  openReference?:(key:string)=>void
  printedCites?: CitationNumbers
  superscript?:boolean; handwritten?:boolean
  refs: Reference[]; targets: Target[]
  links?: string[]; citations?: string[]; styles?: string[]; equationStyle?: string
  english?: boolean
  classLabels?: Map<string,string>; preamble?: boolean; coverDefinitions?: string[]
  captions?: Map<string,string>
  neighbors?: (pos:number, replacing:boolean) => { previous?:number; next?:number }
  headings?: Record<number,string>
  chapters?: Record<string,string>; numbers?: Record<string,string>; incomplete?: string; book?: boolean
}
export const emptyLibrary: Library = { refs: [], targets: [] }

function trimUrl(raw:string) {
  let value=raw.replace(/\\([_%&#])/g,'$1').replace(/[.,;。，；、）】]+$/,'')
  while (value.endsWith(')') && value.split(')').length>value.split('(').length) value=value.slice(0,-1)
  return value
}

export function doiIn(text:string) {
  const doi=text.match(/\b10\.\d{4,9}\/[^\s{}<>"，。；、）】]+/i)?.[0]
  if (doi) return trimUrl(doi)
}

export function sourceUrl(s:string) {
  const doi=doiIn(s)
  if (doi) return 'https://doi.org/'+doi
  const url=s.match(/https?:\/\/[^\s{}<>"，。；、]+/i)?.[0]
  return url && trimUrl(url)
}

export function printedNumber(numbers:CitationNumbers | undefined,key:string) {
  const n=numbers?.labels[key]
  return typeof n==='number' ? n : undefined
}

export function refText(text: string) {
  return text.replace(/\\href\{[^{}]*\}\{([^{}]*)\}/g, '$1')
    .replace(/\\doi\{([^{}]+)\}/g, 'DOI $1')
    .replace(/\\url\{([^{}]*)\}/g,'$1').replace(/\\sourcepdf\{[^{}]*\}\.?/g, '')
    .replace(/\\(?:emph|textit|textbf|textsc|textnormal|newblock)\b/g, '')
    .replace(/\\([_%&#$])/g, '$1').replace(/[{}]/g, '').replace(/(?<=\d)--(?=\d)/g, '–').replace(/\s+/g,' ').trim()
}

// A replacement only touches the key in one selected citation. Keep its
// command, page locator, formatting and every other occurrence unchanged.
export function citationRange(source: string, from: number, key: string, group = false) {
  const m = /^(?:\\textsuperscript\{)?\\[a-zA-Z]*cite[pt]?\*?(?:\[[^\]]*\])*\{([^{}]+)\}/.exec(source.slice(from))
  if (!m || m[1] !== key || (!group && key.includes(','))) return
  const to = from + m[0].length - 1
  const wrapped = m[0].startsWith('\\textsuperscript{')
  if (wrapped && source[to + 1] !== '}') return
  const outerTo = to + 1 + Number(wrapped)
  return {from:to-key.length, to, outerFrom:from, outerTo}
}

// Stable source name, never the ordinal position of a record in a file.
export function citeName(r: Reference) {
  if (r.label) return refText(r.label)
  const text = refText(r.text)
  const id=standaloneDoi(text)
  if (id) return 'DOI '+id
  const author = text.match(/^[\p{L}’'-]+/u)?.[0]
  const year = text.match(/\b(?:18|19|20)\d\d[a-z]?\b/)?.[0]
  if (author && year) return author.slice(0,12)+' '+year
  const doi=doiIn(text)
  return doi ? 'DOI '+doi : text.length>22 ? text.slice(0,21)+'…' : text || '文献'
}

// Use the same key boundaries when detecting uses and when duplicating a
// fragment. A key in a bibliography or literal paragraph is not a label.
export function mapLinks(code:string, map:(key:string)=>string) {
  const targets=/(?<!\\)%[^\n]*|\\(?:[a-zA-Z]*refrange\*?\s*\{[^{}]*\}\s*\{[^{}]*\}|hyperref\s*\[[^\]]*\]|(?!href\b)[a-zA-Z]*ref\*?\s*\{[^{}]*\})/g
  return code.replace(targets,token=>token.startsWith('%') ? token :
    token.replace(/[\[{]([^\]{}]*)[\]}]/g,group=>group.replace(/[^\s,{}\[\]]+/g,map)))
}
export function referenceKeys(code:string) {
  const links:string[]=[]
  mapLinks(code,key=>{links.push(key);return key})
  return links
}

export function usesSuperCites(source:string) {
  return /\\(?:usepackage|RequirePackage)\s*\[[^\]]*\bsuper\b[^\]]*\]\s*\{(?:natbib|cite)\}/.test(source.replace(/(?<!\\)%.*/g,''))
}

export type CounterSlot = {at:number; section?:number; type:'figure'|'table'|'equation'; key?:string; caption?:string; rule?:string; literal?:string}
export function texLibrary(source: string, slots?:CounterSlot[]): Library {
  const refs: Reference[] = [], targets: Target[] = []
  const code = visibleSource(source).replace(/(?<!\\)%.*/g, s=>' '.repeat(s.length)).replace(/\\begin\{([vV]erbatim\*?|comment|minted|lstlisting)\}[\s\S]*?\\end\{\1\}/g, s=>' '.repeat(s.length))
  if (slots) {
    // A reset belongs to one counter. Its position in that sequence matters.
    for (const m of code.matchAll(/\\(?:(?:set|addto|step|refstep)counter\s*\{|(?:counter|number)within\s*\{|the)(figure|table|equation)\b(?!\}\s*\{[\w.-]+\}\s*\\caption\b).*/g))
      slots.push({at:m.index!,type:m[1] as CounterSlot['type'],rule:m[0].trim()})
  }
  for (const m of code.matchAll(/\\bibitem\s*(?:\[([^\]]+)\]\s*)?\{([^{}\s]+)\}([\s\S]*?)(?=\\bibitem\b|\\end\{thebibliography\}|$)/g)) {
    refs.push({ at:m.index, key: m[2], label: m[1], text: m[3].trim() })
  }
  for (const m of code.matchAll(/\\begin\{(equation|align|alignat|gather|multline|flalign)\}[\s\S]*?\\end\{\1\}/g)) {
    const rows=expressions(m[0])
    if (slots) {
      const special=m[0].match(/\\(?:tag\*?\{[^{}]*\}|notag|nonumber)/g)
      if (special || !rows.length) slots.push({at:m.index!,type:'equation',rule:JSON.stringify([m[1],special,rows.map(r=>r.key)])})
      else for (const row of rows) slots.push({at:m.index!,type:'equation',key:row.key})
    }
    for (const row of rows) {
      if (row.key) targets.push({key:row.key,kind:'式',text:previewMath(row)})
    }
  }
  function collectCaption(type:string,body:string,at:number) {
    const caption=readCaption(body)
    if (!caption || caption.star) return
    const kind=type==='figure' ? '图' : '表'
    const title=body.slice(caption.from,caption.to)
    if (slots) {
      // A float can override its own printed designator. It still steps the
      // counter at \caption, not when the surrounding environment starts.
      const local=body.slice(0,caption.from).match(/\\renewcommand\s*\{\\the(figure|table)\}\s*\{([\w.-]+)\}\s*\\caption/)
      const literal=local?.[1]===type ? local[2] : undefined
      slots.push({at:at+caption.from,type:type==='figure'?'figure':'table',key:caption.key,caption:captionId(kind,caption.short ?? title),literal})
    }
    if (caption.key) targets.push({key:caption.key,text:refText(title),kind,...(caption.hidden && {hidden:true})})
  }
  for (const m of code.matchAll(/\\begin\{(figure|table|longtable|minipage)\*?\}([\s\S]*?)\\end\{\1\*?\}/g)) {
    const body=m[2]
    const type=m[1]==='longtable' ? 'table' : m[1]==='minipage' ? /\\captionsetup\{[^{}]*\btype\s*=\s*(figure|table)\b/.exec(body)?.[1] : m[1]
    if (type) collectCaption(type,body,m.index!+m[0].indexOf(body))
  }
  for (const m of code.matchAll(/\\captionof\{(table|figure)\}/g)) {
    const start=m.index!+m[0].length
    collectCaption(m[1],'\\caption'+code.slice(start),start-'\\caption'.length)
  }
  for (const m of code.matchAll(/\\(?:chapter|(?:sub){0,2}section)\{([^{}]+)\}\s*\\label\{([^{}\s]+)\}/g)) {
    targets.push({key:m[2], kind:'章节', text:refText(m[1])})
  }
  const citations: string[] = [], styles = new Set<string>()
  // Infer only wrappers in actual use, not optional notes, individual
  // commands in a macro definition or the choice of a narrative citation.
  const prose = code.replace(/^[ \t]*\\(?:[a-z]*command|def|let|Declare\w+).*$/gm, '')
  // References inside command definitions can still keep an entry in use.
  for (const m of code.matchAll(/\\[a-zA-Z]*cite[pt]?\*?\s*(?:\[[^\]]*\]\s*)*\{([^{}]+)\}/g)) {
    citations.push(...m[1].split(',').map(k => k.trim()))
  }
  for (const m of prose.matchAll(/(\\textsuperscript\{)?(\\[a-zA-Z]*cite[pt]?)\*?(?:\[[^\]]*\])*\{[^{}]+\}/g)) {
    if (/^\\(?:cite|citep|parencite|autocite|supercite|refcite|upcite)$/.test(m[2])) {
      styles.add((m[1] || '') + m[2])
    }
  }
  const equationStyle = prose.match(/式（\\ref\{|式~?\\eqref\{|式~?\\ref\{/)?.[0]
  const links = referenceKeys(code)
  const superscript=usesSuperCites(code)
  const body=code.split('\\begin{document}').at(-1)!.replace(/\\begin\{thebibliography\}[\s\S]*?\\end\{thebibliography\}/g,'')
  const handwritten=/(?:\[|［|【)\s*\d+(?:\s*[,，、–—-]\s*\d+)*\s*(?:\]|］|】)|\\textsuperscript\{\d/.test(body.replace(/\\[a-zA-Z]*cite[pt]?\*?\s*(?:\[[^\]]*\]\s*)*\{[^{}]+\}/g,'').replace(/\$[^$\n]*\$|\\\[[\s\S]*?\\\]/g,''))
  slots?.sort((a,b)=>a.at-b.at)
  return { refs, targets, links, citations, superscript, handwritten, styles:[...styles], equationStyle }
}

// Preserve source offsets, including comments and the optional short title.
export function captionId(kind:string,title:string) {
  return kind+':'+title.replace(/\\(?:ignorespaces|protect|relax)\b|\s/g,'')
}
export function printedCaptions(rows:[string,string,string][]) {
  const result = new Map<string,string>()
  for (const [type,number,title] of rows) {
    const id = captionId(type==='figure' ? '图' : '表',title)
    // Repeated captions cannot identify one specific float.
    result.set(id,result.has(id) ? '' : number)
  }
  return result
}

export function readCaption(block:string) {
  const code = block.replace(/(?<!\\)%.*/g, comment=>' '.repeat(comment.length))
  const m = /\\caption(\*)?\s*(?:\[[^\]]*\]\s*)?\{/.exec(code)
  if (!m) return
  const from = m.index + m[0].length
  const to = groupEnd(code,from-1)-1
  if (to < from) return
  const key = /^\s*(?:\\vspace\*?\{[^{}]*\}\s*)?\\label\{([^{}\s]+)\}/.exec(code.slice(to+1))?.[1]
  // An invisible label can still advance the counter and resolve \ref.
  let hidden=false
  for (const setup of code.slice(0,m.index).matchAll(/\\captionsetup\s*\{([^{}]*)\}/g)) {
    const format=setup[1].match(/(?:^|,)\s*labelformat\s*=\s*([\w-]+)/)
    if (format) hidden=format[1]==='empty'
  }
  return {from,to,key,hidden:hidden || !!m[1],star:!!m[1],short:m[0].match(/\[([^\]]*)\]/)?.[1]}
}


// Never carry a locator (e.g. p. 42) across citations.
export function citeStyle(local: Library, project: Library) {
  const styles = [...new Set(local.styles?.length ? local.styles : project.styles)]
  return styles.length === 1 ? styles[0] : '\\cite'
}

export function citationSource(style: string, keys: string) {
  return style + '{' + keys + '}' + (style.startsWith('\\textsuperscript{') ? '}' : '')
}

// A legacy layout may wrap the literal heading in a font declaration.
export function abstractName(preamble:string) {
  const code=preamble.replace(/(?<!\\)%.*/g,'')
  return Array.from(code.matchAll(/\\renewcommand\*?\s*\{\\abstractname\}\s*\{(?:\\fontsize\{[^{}]+\}\{[^{}]+\}\\selectfont\s*)?([^{}]+)\}/g))
    .at(-1)?.[1].replace(/\\ /g,' ').trim()
}

export function englishPaper(source:string) {
  const preamble=source.split('\\begin{document}',1)[0].replace(/(?<!\\)%.*/g,'')
  const name=abstractName(preamble)
  if (name) return /^[a-z]/i.test(name)
  return /\\documentclass(?:\[[^\]]*\])?\{(?:article|report|book|IEEEtran|elsarticle|acmart)\}/.test(preamble)
    && !/\\usepackage(?:\[[^\]]*\])?\{ctex\}/.test(preamble)
}
export function targetName(kind:string,english?:boolean) {
  if (!english) return kind==='章节' ? '' : kind
  return ({'图':'Figure','表':'Table','式':'Eq.','章节':'Section'} as Record<string,string>)[kind] ?? ''
}
export function targetSource(kind: string, key: string, style?: string, english=false) {
  if (kind === '式' && style) return style + key + '}' + (style.includes('（') ? '）' : '')
  const name=targetName(kind,english)
  return (name ? name + '~' : '') + '\\ref{' + key + '}'
}

// Keep authored markup out of the text area. Only edit runs whose source
// boundaries are known. No macro expansion, flattening or key regeneration.
export function databases(source: string) {
  const paths: string[] = []
  for (const m of visibleSource(source).replace(/(?<!\\)%.*/g, '').matchAll(/\\(?:bibliography|addbibresource)(?:\[[^\]]*\])?\{([^{}]+)\}/g)) {
    for (const item of m[1].split(',')) paths.push(item.trim().replace(/^\.\//, '').replace(/(?:\.bib)?$/, '.bib'))
  }
  return paths
}

export function bibRecords(source: string) {
  const refs: Reference[] = []
  const starts = [...source.matchAll(/^[ \t]*@(?=[a-z]+\s*[{(])/gim)]
  for (const [i, start] of starts.entries()) {
    const entry = source.slice(start.index! + start[0].length, starts[i+1]?.index)
    const item = /^(?!comment\b|string\b|preamble\b)[a-z]+\s*[{(]\s*([^\s,{}]+)\s*,/i.exec(entry)
    if (!item) continue
    const fields = new Map<string, string>()
    for (const m of entry.matchAll(/\b(author|editor|title|year|date|journal|doi|url)\s*=\s*(?:\{((?:[^{}]|\{[^{}]*\})*)\}|"([^"]*)"|(\d+))/gi)) {
      fields.set(m[1].toLowerCase(), (m[2] || m[3] || m[4] || '').trim())
    }
    const get = (k: string) => fields.get(k)
    const author=get('author') || get('editor')
    const date=get('year') || get('date')
    const text = [author, get('title'), get('journal'), date, get('doi')].filter(Boolean).join(' · ')
    const first=author?.split(/\s+and\s+/i)[0]
    // In BibTeX the family name comes before a comma, otherwise after the
    // given names. Leave protected corporate names intact.
    const family=first?.startsWith('{') ? first : first?.includes(',') ? first.split(',')[0] : first?.split(/\s+/).at(-1)
    const year=date?.match(/^\d{4}[a-z]?/)?.[0]
    const label=family && year ? family+' '+year : undefined
    refs.push({ at:start.index, key:item[1], text, label, url:sourceUrl(get('doi') || '') || sourceUrl(get('url') || '') })
  }
  return refs
}

export function uniqueKeys<T extends {key: string}>(records: T[]) {
  const map = new Map<string,T>(), duplicates = new Set<string>()
  for (const r of records) {
    if (map.has(r.key)) duplicates.add(r.key)
    map.set(r.key,r)
  }
  return { records: records.filter(r => !duplicates.has(r.key)), duplicates }
}

export function standaloneDoi(raw:string) {
  const value=raw.trim().replace(/^(?:doi:\s*|https?:\/\/(?:dx\.)?doi\.org\/)/i,'')
  const doi=doiIn(value)
  return doi && doi===value.replace(/[.,;。]+$/,'') ? doi : undefined
}
