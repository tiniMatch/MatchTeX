import { declaredPackages, visibleSource } from './structure.ts'
import { escapeText } from './writing.ts'
import { mathEnd, mathIssue } from './math.ts'

// Only convert explicitly delimited math. Outside it everything, including
// literal LaTeX commands, stays ordinary text. Custom macros need confirmation
// in the formula editor instead of running as a side effect of pasting prose.
const commonMath = new Set(('frac dfrac tfrac sqrt binom left right big Big bigg Bigg bigl bigr Bigl Bigr ' +
  'cdot times div pm mp approx sim simeq equiv propto neq ne le ge leq geq lt gt ll gg to mapsto rightarrow leftarrow Rightarrow Leftrightarrow ' +
  'sum prod int iint iiint oint lim limits infty partial nabla sin cos tan cot arcsin arccos arctan exp log ln min max arg det sup inf ' +
  'alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi pi varpi rho sigma tau upsilon phi varphi chi psi omega ' +
  'Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega ' +
  'in notin subset subseteq supset supseteq cup cap emptyset forall exists neg land lor wedge vee perp parallel circ ast oplus otimes ' +
  'ldots cdots vdots ddots dots langle rangle lvert rvert lVert rVert vert Vert ' +
  'mathbf mathrm mathsf mathit mathcal mathbb mathfrak boldsymbol text operatorname overline underline bar hat widehat tilde widetilde vec dot ddot quad qquad displaystyle textstyle boxed overset underset overbrace underbrace mathop pmod bmod deg prime').split(' '))

type Paste = {raw?:string; error?:string; notice?:string}
const mathNote='特殊公式已按原文粘贴，可在「公式」中确认。'
export function mixedMath(text:string): Paste {
  const tokens = /\\.|[$]{1,2}/g
  let last = 0, raw = '', notice:string|undefined
  for (let m; (m = tokens.exec(text));) {
    const open = m[0]
    if (!['$', '$$', '\\(', '\\['].includes(open)) continue
    const close = open === '\\(' ? '\\)' : open === '\\[' ? '\\]' : open
    const start = tokens.lastIndex
    const end = mathEnd(text,start,close)
    if (end < 0) continue
    const content = text.slice(start,end)
    if (open === '$' && (/^\s|\s$|\n/.test(content) || /^\d/.test(text[end+1] || ''))) continue
    const tex = content.trim().replace(/\s*\n\s*/g,' ')
    const commands = tex.replace(/\\(?:begin|end)\{(?:aligned|cases|[pbvV]?matrix|smallmatrix)\}/g,'')
    const unsupported = /\^\^/.test(tex) || Array.from(commands.matchAll(/\\([a-zA-Z]+|.)/g)).some(([,cmd]) =>
      !commonMath.has(cmd) && !/^[\\,;:! %_&#{}|]$/.test(cmd))
    const issue = mathIssue(tex)
    if (issue || unsupported) {
      notice=mathNote
      tokens.lastIndex=end+close.length
      continue
    }
    const display = open === '$$' || open === '\\['
    raw += escapeText(text.slice(last,m.index)) + (display ? '\n\\['+tex+'\\]\n' : '\\('+tex+'\\)')
    last = tokens.lastIndex = end + close.length
  }
  return last ? {raw:raw + escapeText(text.slice(last)),notice} : notice ? {notice} : {}
}

function scriptStyle(node:HTMLElement) {
  const style=node.style
  if (node.matches('del,s,strike') || style.textDecoration.includes('line-through') || style.textDecorationLine.includes('line-through')) return '\\sout'
  if (node.matches('sup') || style.verticalAlign==='super') return '\\textsuperscript'
  if (node.matches('sub') || style.verticalAlign==='sub') return '\\textsubscript'
  return ''
}
function hasTypesetting(root:DocumentFragment) {
  return [...root.querySelectorAll('del,s,strike,sub,sup,[style]')].some(el=>el instanceof HTMLElement && scriptStyle(el))
}

// A spreadsheet publishes tab-separated text and usually an HTML table.
// Don't flatten merged cells, tracked deletions or images into ordinary values.
export function sheetData(text:string,html='') {
  const data=text.replace(/\r\n?/g,'\n').replace(/\n$/,'').split('\n').map(row=>row.split('\t'))
  if (data.some(row=>row.length!==data[0].length) || /(?:^|[\t\n])"[^"]*[\t\n]/.test(text)) return
  if (html) {
    const node=document.createElement('template')
    node.innerHTML=html
    const root=node.content
    if (root.querySelector('img,svg,object,math') || hasTypesetting(root)) return
    const tables=root.querySelectorAll('table')
    if (tables.length) {
      const table=tables[0]
      if (tables.length!==1 || table.rows.length!==data.length) return
      for (const row of table.rows) {
        if (row.cells.length!==data[0].length || [...row.cells].some(c=>c.colSpan!==1 || c.rowSpan!==1)) return
      }
    }
  }
  return data
}

// Use the clipboard's plain text as an independent check before translating HTML.
// Keep the tree inert. No markup or LaTeX from another application is executed.
export function manuscriptPaste(html: string, text: string, source: string): Paste {
  if (!html) return mixedMath(text)
  const shell = document.createElement('template')
  shell.innerHTML = html
  const root = shell.content
  // The accessible and visual layers of KaTeX duplicate each other. Use
  // the source annotation once and never flatten the rendered glyphs.
  let annotated = false
  for (const math of root.querySelectorAll('math')) {
    const tex = math.querySelector('annotation[encoding="application/x-tex"]')?.textContent?.trim()
    if (!tex || /\\[()[\]]|\$/.test(tex)) continue
    const node = math.closest('.katex-display,.katex') || math
    const display = node.matches('.katex-display,[display=block]') || node.parentElement?.matches('.katex-display')
    node.replaceWith(display ? '\\['+tex+'\\]' : '\\('+tex+'\\)')
    annotated = true
  }
  if (root.querySelector('table,img,math,svg,object')) {
    return { error:'粘贴内容含图表或公式，未当作纯文字插入。请分开插入，或交给 Agent 迁入原稿。' }
  }
  const formatted = root.querySelector('a[href]') || hasTypesetting(root)
  if (!formatted && !annotated) return mixedMath(text)
  let plain = '', raw = ''
  const packages=declaredPackages(visibleSource(source).split('\\begin{document}',1)[0])
  const notices=new Set<string>()
  function newline() {
    if (!plain || plain.endsWith('\n')) return
    plain += '\n'
    raw += '\n\n'
  }
  function walk(node: Node) {
    if (node.nodeType === Node.TEXT_NODE) {
      const value = (node.textContent || '').replace(/[\t\n\r ]+/g, ' ')
      plain += value
      const part=mixedMath(value)
      raw += part.raw ?? escapeText(value)
      if (part.notice) notices.add(part.notice)
      return
    }
    if (!(node instanceof HTMLElement) || node.matches('script,style,meta,link,title')) return
    const block = node.matches('br,p,li,div')
    if (block) newline()
    let cmd = scriptStyle(node)
    let prefix='', suffix=''
    if (cmd==='\\sout' && !packages.has('ulem')) {
      prefix='[删除: '
      suffix=']'
      cmd=''
      notices.add('删除线已用文字标明')
    }
    if (!cmd && node.matches('a[href]')) {
      const href = node.getAttribute('href')!
      if (/^https?:\/\/[^\s\\{}]+$/i.test(href)) {
        if (packages.has('hyperref')) cmd = '\\href{' + escapeText(href) + '}'
        else {
          if (node.textContent?.trim()!==href) suffix+=' ('+escapeText(href)+')'
          notices.add('网址已保留为文字')
        }
      } else notices.add('仅保留了链接文字')
    }
    raw += prefix + (cmd ? cmd+'{' : '')
    node.childNodes.forEach(walk)
    raw += (cmd ? '}' : '') + suffix
    if (block) newline()
  }
  root.childNodes.forEach(walk)
  const normalized = (s:string) => s.replace(/\s+/g,' ').trim()
  if (!annotated && normalized(plain)!==normalized(text)) return {error:'原文与剪贴板文字不一致，未粘贴。请分段复制。'}
  const notice=[...notices].join('，')
  return {raw:raw.replace(/^\n+|\n+$/g,''),notice:notice || undefined}
}

// Native inputs have no rich runs. Keep the grouping explicit in their text.
export function pastePlainField(event:ClipboardEvent) {
  const html=event.clipboardData?.getData('text/html')
  const input=event.target
  if (!html || !(input instanceof HTMLInputElement || input instanceof HTMLTextAreaElement)) return
  const root=document.createElement('template')
  root.innerHTML=html
  if (!hasTypesetting(root.content)) return
  event.preventDefault()
  for (const el of root.content.querySelectorAll<HTMLElement>('sup,sub,s,del,strike,[style]')) {
    const kind=scriptStyle(el)
    if (!kind) continue
    el.prepend(kind==='\\sout'?'[删除: ':kind==='\\textsuperscript'?'^(':'_(')
    el.append(kind==='\\sout'?']':')')
  }
  input.setRangeText(root.content.textContent || '',input.selectionStart||0,input.selectionEnd||0,'end')
  input.dispatchEvent(new Event('input',{bubbles:true}))
}
