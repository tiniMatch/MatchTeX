import { groupEnd } from './tex.ts'
import type { Printed } from '../types'

export const levels = ['chapter', 'section', 'subsection', 'subsubsection']
export const levelNames = ['一级标题','二级标题','三级标题','四级标题']

// Simple wrappers still contain an ordinary title argument. Do not expand
// arbitrary macros or interpret their layout code.
export function headingAliases(source: string) {
  const names = new Map<string,string>()
  for (const m of source.matchAll(/^[ \t]*\\(?:newcommand|renewcommand)\{\\([A-Za-z]+)\}\[1\]\{\\(chapter|(?:sub){0,2}section)\*?\{#1\}/gm)) {
    names.set(m[1],m[2])
  }
  return names
}

function outlineTitle(raw: string, printed = false): string {
  if (raw.startsWith('\\texorpdfstring{')) {
    const first = raw.indexOf('{')
    const second = groupEnd(raw, first)
    if (second > 0 && raw[second] === '{' && groupEnd(raw,second) === raw.length)
      raw = printed ? raw.slice(first+1,second-1) : raw.slice(second+1,-1)
  }
  return raw
    .replace(/\\(?:quad|qquad|enspace|thinspace|hspace\*?\{[^}]*\})/g, ' ')
    .replace(/\\(?:textbf|textit|emph|texttt|textrm|heiti|songti)\s*\{([^{}]*)\}/g, '$1')
    .replace(/\\(?:bfseries|rmfamily|normalfont)\b\s*/g, '')
    .replace(/\\texorpdfstring\s*\{[^{}]*\}\s*\{([^{}]*)\}/g, '$1')
    .replace(/(\\[a-zA-Z]+)\s+(?=\$)/g, '$1')
    .replace(/\\([#%&_{}])/g, '$1')
    .replace(/\\?\s+/g, ' ')
    .trim()
}

export type Heading = { at: number; level: number; title: string; line: number; toc?: string; label?: string }
export type Entry = Heading | { at: number; input: string }

// Literal examples and inactive branches occupy their original UTF-16
// positions. Only the projected text reads the actual contents of a verb.
export function verbEnd(line:string, delimiter:number) {
  if (delimiter>=line.length || line[delimiter]==='\n') return -1
  const end=line.indexOf(line[delimiter],delimiter+1)
  return end<0 || line.slice(delimiter,end).includes('\n') ? -1 : end+1
}

export function visibleSource(source:string) {
  return scanStructure(source).visible
}

// '\0' separates excluded text from live prose. A verb stays a single
// inline atom. Neither mask changes a source offset or exposes inner TeX.
export function scanStructure(source:string) {
  if (!/\\(?:if(?:false|true)|endinput|verb(?![A-Za-z@])|begin\{(?:[vV]erbatim\*?|minted|lstlisting|comment)\})/.test(source))
    return {visible:source,unclosed:false}
  const stack:{hidden:boolean;known:boolean}[]=[]
  let verbatim='', ended=false
  const visible=source.replace(/^.+$/gm,line=>{
    if (ended) return '%'.padEnd(line.length)
    const hidden=()=>stack.some(s=>s.hidden)
    const block=/^\s*\\begin\{([vV]erbatim\*?|minted|lstlisting|comment)\}/.exec(line)
    if (verbatim) {
      if (line.includes(verbatim)) verbatim=''
      return verbatim || hidden() ? '%'.padEnd(line.length) : line
    }
    if (block && !hidden()) {
      const end='\\end{'+block[1]+'}'
      if (!line.includes(end)) verbatim=end
      return line
    }
    if (!hidden() && /^\s*\\endinput\s*(?:%|$)/.test(line)) ended=true
    if (!stack.length && !/\\(?:verb|iffalse|iftrue)(?![A-Za-z@])/.test(line)) return line
    const tokens=/\\(?:[a-zA-Z@]+|.)|%/g
    let out='', start=0
    function take(to:number) {
      out+=hidden() ? '\0'.repeat(to-start) : line.slice(start,to)
      start=to
    }
    for (let m; (m=tokens.exec(line));) {
      const cmd=m[0]
      if (cmd==='%') break
      if (cmd==='\\verb') {
        const end=verbEnd(line,tokens.lastIndex+Number(line[tokens.lastIndex]==='*'))
        take(m.index)
        start=tokens.lastIndex=end<0 ? line.length : end
        out+=(hidden() ? '\0' : '\ufffc').repeat(start-m.index)
        continue
      }
      const known=cmd==='\\iftrue' || cmd==='\\iffalse'
      const top=stack.at(-1)
      if (!known && !top) continue
      if (known || cmd.startsWith('\\if')) {
        // Don't evaluate conditionals inside macro definitions.
        if (!top && /\\(?:def|(?:new|renew|provide)command)\b/.test(line.slice(0,m.index))) continue
        take(m.index)
        stack.push({known,hidden:cmd==='\\iffalse'})
        if (!known) continue
      } else if (top && (cmd==='\\else' || cmd==='\\fi')) {
        take(m.index)
        if (cmd==='\\fi') stack.pop()
        else if (top.known) top.hidden=!top.hidden
        if (!top.known) continue
      } else continue
      out+='\0'.repeat(cmd.length)
      start=tokens.lastIndex
    }
    take(line.length)
    return out.includes('\0') && /^[\s\0]*$/.test(out) ? '%'.padEnd(line.length) : out
  })
  return {visible,unclosed:!!verbatim || stack.length>0}
}

export function parseOutline(source: string) {
  source=visibleSource(source)
  const items: Entry[] = []
  const aliases = headingAliases(source)
  const heading = new RegExp('\\\\(' + [...levels, ...aliases.keys()].join('|') + ')\\*?\\s*(?:\\[[^\\]]*\\]\\s*)?\\{')
  let offset = 0, at = 0, done = false
  let depth = 0, line = 0, level = 0, raw = ''
  let verbatim = '', command = ''
  let preamble = /^[ \t]*\\begin\{document\}/m.test(source)
  source.split('\n').forEach((text, i) => {
    if (done) return
    const base = offset
    offset += text.length + 1
    if (verbatim) {
      if (text.includes(verbatim)) verbatim = ''
      return
    }
    const code = text.replace(/\0/g,' ').replace(/(?<!\\)%.*/, '')
    const block = /\\begin\{(lstlisting|[vV]erbatim\*?|minted|comment)\}/.exec(code)
    if (block) {
      const end = '\\end{' + block[1] + '}'
      if (!code.includes(end)) verbatim = end
      return
    }
    if (/^\s*\\end\{document\}/.test(code)) { done = true; return }
    if (preamble) {
      if (/^\s*\\begin\{document\}/.test(code)) preamble=false
      return
    }
    if (!depth) {
      for (const input of code.matchAll(/\\(?:input|include)\s*\{([^{}\\]+)\}/g)) {
        items.push({ at:base + input.index!, input: input[1].trim().replace(/^\.\//, '') })
      }
    }
    if (!depth && /^\s*\\(?:begin\{thebibliography\}|bibliography\b|printbibliography\b)/.test(code)) {
      items.push({at:base,level:0,title:'参考文献',line:i+1})
      return
    }
    if (/^\s*\\(?:def\w*|(?:new|renew|provide)command)\b/.test(code)) return
    const match = heading.exec(code)
    let start = 0
    if (match) {
      at = base + match.index
      line = i + 1
      command = match[0]
      level = levels.indexOf(aliases.get(match[1]) || match[1])
      raw = ''
      depth = 1
      start = match.index + match[0].length
    }
    if (!depth) return
    for (let pos = start; pos < code.length; pos++) {
      if (code[pos] === '\\') { pos++; continue }
      if (code[pos] === '{') depth++
      if (code[pos] === '}' && --depth === 0) {
        const value = raw + code.slice(start, pos)
        const title = outlineTitle(value)
        const short = command.match(/\[([^\]]+)\]/)?.[1]
        const toc = /^\\\w+\*/.test(command) ? undefined : outlineTitle(short || value,true)
        const label=/^\s*\\label\{([^{}\s]+)\}/.exec(source.slice(base+pos+1))?.[1]
        items.push({ at, level, title, line, toc, label })
        return
      }
    }
    raw += code.slice(start) + ' '
  })
  return items
}

// Call with the visible preamble, excluding commented-out package examples.
export function declaredPackages(code:string) {
  const imports=code.replace(/(?<!\\)%.*/g,'').matchAll(/\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}/g)
  return new Set(Array.from(imports).flatMap(m=>m[1].split(',').map(s=>s.trim())))
}

// Keep offsets in the original source. An example in a code listing is not a
// second bibliography. Preamble inputs (styles, cover definitions) are not chapters.
export function documentTail(source:string) {
  source=visibleSource(source).replace(/\0/g,' ')
  const code = source.replace(/\\[\\%]|%[^\n]*|\\begin\{([vV]erbatim\*?|comment|minted|lstlisting)\}[\s\S]*?\\end\{\1\}/g,
    block => /^\\[\\%]$|^% MatchTeX bibliography\s*$/i.test(block) ? block : block.replace(/[^\n]/g,' '))
  const start = /\\begin\{document\}/.exec(code)?.index ?? 0
  const end = /(?:^[ \t]*)?\\end\{document\}|^[ \t]*\\endinput[ \t]*$/m.exec(code)?.index ?? source.length
  const endMatter = /^\\(?:backmatter\b|appendix\b|begin\{(?:appendices|acknowledg(?:e)?ments?|thebibliography)\}|(?:bibliographystyle|bibliography|printbibliography)\b)/
  // A zero-argument alias can expose a known boundary. Match the command
  // token, independent of any empty group after it. Never expand TeX.
  const aliases = new Set<string>()
  const preamble = code.slice(0,start)
  for (const m of preamble.matchAll(/^[ \t]*\\(?:newcommand|renewcommand)\*?\s*(?:\{(\\[A-Za-z]+)\}|(\\[A-Za-z]+))\s*\{\s*(\\[A-Za-z]+)/gm)) {
    const name=m[1] || m[2]
    if (endMatter.test(m[3])) aliases.add(name)
    else aliases.delete(name)
  }
  let body = end
  let heading:{to:number}|undefined
  let pageStart:number|undefined
  // Keep a page break with the next top-level command, on this line or
  // the next. Arguments (including macro definitions) are not boundaries.
  let depth=0
  for (const m of code.matchAll(/(?:^[ \t]*)?(\\(?:[A-Za-z@]+|.)|\{\}|[{}]|% MatchTeX bibliography|[^\s\\{}]+)/gmi)) {
    const at=m.index!
    if (at<start) continue
    if (at>=end) break
    const token=m[1]
    if (token==='{') { depth++; pageStart=undefined; continue }
    if (token==='}') { if (depth) depth--; continue }
    if (depth || token==='{}') continue
    if (token.startsWith('%')) {
      body=Math.min(body,pageStart ?? at)
      continue
    }
    if (/^\\(?:clear(?:double)?page|newpage|phantomsection|BackPage)$/.test(token)) {
      pageStart ??= at
      continue
    }
    const before=pageStart ?? at
    pageStart=undefined
    if (!token.startsWith('\\')) continue
    const pos=at+m[0].length-token.length
    const text=code.slice(pos)
    const title=/^\\(?:chapter|section)\*?\s*\{([^{}]*)\}/.exec(text)
    // Keep the preceding page break and manual TOC destination with the bibliography.
    const entry=title || /^\\addcontentsline\{toc\}\{(?:chapter|section)\}\{([^{}]*)\}/.exec(text)
    const name=entry && outlineTitle(entry[1]).replace(/[~\s]/g,'').toLowerCase()
    const bib=!!name && /^(?:参考文献|references|bibliography|\\(?:refname|bibname))$/.test(name)
    if (bib && title && !heading) {
      heading={to:pos+title[0].length}
    }
    if (bib || name && /^(?:致谢|谢辞|(?:ai|人工智能)(?:工具)?使用(?:声明|说明)|acknowledg(?:e)?ments?|附录|appendix|appendices)(?:$|[:：])/.test(name) ||
        endMatter.test(text) || aliases.has(token)) {
      body=Math.min(body,before)
    }
  }
  return {body,heading,end}
}

// Follow repeated explicit breaks at the same level. A single manual page
// break (e.g. after the contents page) is not a layout convention.
export function sectionBreak(source:string,level:string) {
  const entries=parseOutline(source).filter(h=>'level' in h && h.toc!==undefined && levels[h.level]===level)
  if (entries.length<3) return ''
  const breaks=entries.slice(1).map((h,i)=>/(?:^|\n)[ \t]*(\\(?:clear(?:double)?page|newpage))\s*$/.exec(source.slice(entries[i].at,h.at))?.[1])
  return breaks[0] && breaks.every(b=>b===breaks[0]) ? breaks[0]+'\n' : ''
}

export function printedNumbers(items:Heading[], printed:Printed) {
  const groups = new Map<string,string[]>()
  for (const [number,title] of printed.headings) {
    const key = outlineTitle(title)
    const numbers = groups.get(key) || []
    numbers.push(number)
    groups.set(key,numbers)
  }
  const counts = new Map<string,number>()
  for (const {toc} of items) if (toc) counts.set(toc,(counts.get(toc) || 0) + 1)
  for (const [title, numbers] of groups) if (numbers.length !== counts.get(title)) groups.delete(title)
  return items.map(({toc}) => toc ? groups.get(toc)?.shift() : undefined)
}

// Keep source offsets so counter changes can be interleaved with \input
// and headings in document order, including files without any headings.
export type CounterChange = { at:number; kind:'main'|'appendix'|'unknown' }
export function counterPlan(source:string) {
  const code = visibleSource(source).replace(/(?<!\\)%.*/g,m=>' '.repeat(m.length))
  const cls = /\\documentclass\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}/.exec(code)?.[1]
  const standard = !!cls && ['article','ctexart','book','report'].includes(cls)
  const book = /\\chapter\b/.test(code) || !!cls && ['book','report','ctexrep','ctexbook'].includes(cls)
  const changes:CounterChange[]=[]
  const body=code.indexOf('\\begin{document}')
  for (const m of code.matchAll(/\\(?:(appendix|frontmatter|mainmatter|backmatter)\b|(?:set|addto|step|refstep)counter\s*\{(chapter|(?:sub){0,2}section|secnumdepth)\})/g)) {
    // The initial numbering depth controls visibility, not the counters.
    // Matter commands in preamble definitions aren't document boundaries.
    if (m.index!<body && (m[1] || m[2]==='secnumdepth')) continue
    changes.push({at:m.index!,kind:m[1]==='appendix'?'appendix':m[1]==='mainmatter'?'main':'unknown'})
  }
  const rules = code.match(/\\(?:documentclass|(?:set|addto|step|refstep)counter\s*\{(?:chapter|(?:sub){0,2}section|secnumdepth)\}|the(?:chapter|(?:sub){0,2}section)\b|ctexset|@startsection).*|\bnumber\s*=.*/g) || []
  const custom=rules.some(rule=>!rule.startsWith('\\documentclass'))
  return {standard,custom,book,changes,headingKey:JSON.stringify(rules)}
}

export function decimalNumbers(items:Heading[], book:boolean) {
  const counters = [0,0,0,0]
  const root = book ? 0 : 1
  return items.map(({level,toc}) => {
    if (toc === undefined || level > (book ? 2 : 3) || level < root) return
    const depth = level - root
    counters[depth]++
    counters.fill(0,depth+1)
    const path = counters.slice(0,depth+1)
    if (!path.includes(0)) return path.join('.')
  })
}

export function levelOptions(book:boolean, {previous,next}:{previous?:number;next?:number}, current?:number) {
  const root = book ? 0 : 1
  const parent = previous ?? root - 1
  // Advise on numbering without rewriting the author's hierarchy.
  function reason(level?:number) {
    if (level != null && level > parent + 1) return '缺少' + levelNames[level - root - 1]
    if (next != null && next > (level ?? parent) + 1 && next <= (current ?? parent) + 1) return '后文会跳级'
    return ''
  }
  return {
    choices:levels.slice(root).map((value,i) => ({value,label:levelNames[i],reason:reason(i+root)})),
    unnumbered:reason(),
  }
}
