// The editable part is the expression. Its delimiters, row separators,
// alignment, labels and numbering options belong to the document.
export type Expression = { from: number; to: number; tex: string; key?: string; aligned?: boolean }
export type FormulaPoint = {
  source: string; from: number; to: number; tex: string
  selection?: string
  existing?: 'inline' | 'display'; aligned?: boolean; placement?: Placement
  prefix?: string; suffix?: string; block?: boolean
  remove?: {from:number; to:number; key?:string}
}
export type Placement = 'inline' | 'display' | 'numbered'

export function mathEnd(source:string, start:number, close:string) {
  for (let i=start; i<source.length; i+=source[i] === '\\' ? 2 : 1) {
    if (source.startsWith(close,i)) return i
  }
  return -1
}

export function expressions(block: string, start = 0): Expression[] {
  const open = /^(?:\\begin\{(equation|align|alignat|gather|flalign|multline)(\*?)\}|\\\[|\$\$)/.exec(block)
  if (!open) return []
  const env = open[1], starred = open[2]
  const close = env ? '\\end{' + env + open[2] + '}' : open[0] === '$$' ? '$$' : '\\]'
  const end = block.indexOf(close, open[0].length)
  if (end < 0 || block.slice(end + close.length).trim()) return []
  let from = open[0].length
  if (env === 'alignat') from += /^\s*\{\d+\}/.exec(block.slice(from))?.[0].length || 0
  const rows: Expression[] = []
  const rowsEnv = env && env !== 'equation' && env !== 'multline'
  function row(to: number) {
    // Keep surrounding labels and tags at exactly the same offsets relative to the row.
    const raw = block.slice(from,to)
    const left = /^(?:\s|\\(?:label|tag\*?)\{[^{}]*\}|\\(?:notag|nonumber)\b)*/.exec(raw)![0].length
    const right = /(?:\s|\\(?:label|tag\*?)\{[^{}]*\}|\\(?:notag|nonumber)\b)*$/.exec(raw)!.index
    if (left >= right) return
    const tex = raw.slice(left,right)
    const key = starred || /\\(?:notag|nonumber)\b/.test(raw) ? undefined : /\\label\{([^{}\s]+)\}/.exec(raw)?.[1]
    rows.push({ tex, from:start+from+left, to:start+from+right, key, aligned:!!rowsEnv && env !== 'gather' })
  }
  if (rowsEnv) {
    let depth = 0
    const origin = from
    for (const m of block.slice(from,end).matchAll(/\\(?:begin|end)\{[^{}]+\}|\\\\\*?(?:\[[^\]]*\])?|\\.|[{}]/g)) {
      if (m[0].startsWith('\\begin') || m[0] === '{') depth++
      else if (m[0].startsWith('\\end')) depth--
      else if (m[0] === '}') depth--
      else if (!depth && m[0].startsWith('\\\\')) {
        const at = origin + m.index!
        row(at)
        from = at + m[0].length
      }
    }
  }
  row(end)
  return rows
}

// Only a single, self-contained display can be deleted in one operation.
export function removableDisplay(source:string, from:number, to:number, row:Expression) {
  if (/^\s*\\label\b/.test(source.slice(to))) return
  const before = source.slice(from,row.from).trim()
  const after = source.slice(row.to,to).trim()
  const shell = (before+after).replace(/\s/g,'')
  const label = row.key ? '\\label{'+row.key+'}' : ''
  if (!['$$$$','\\[\\]','\\begin{equation*}\\end{equation*}',
      '\\begin{equation}'+label+'\\end{equation}'].includes(shell)) return
  return {from,to,key:row.key}
}

// Only an entire pasted expression is eligible. Never parse dollar amounts in prose.
export function unwrapMath(value: string) {
  const raw = value.trim()
  const fence = /^\x60{3}(latex|tex|math)?\s*\n([\s\S]+?)\n\x60{3}$/i.exec(raw)
  const s = fence ? fence[2].trim() : raw
  const environment = /^\\begin\{(equation\*?)\}([\s\S]*?)\\end\{\1\}$/.exec(s)
  if (environment) return { tex:environment[2].trim(), placement:environment[1]==='equation' ? 'numbered' : 'display' } as const
  for (const [left,right] of [['$$','$$'],['\\[','\\]'],['\\(','\\)'],['$','$']]) {
    if (!s.startsWith(left) || !s.endsWith(right) || s.length <= left.length + right.length) continue
    const tex = s.slice(left.length,-right.length).trim()
    if (tex && !tex.includes(right) && !/(^|[^\\])\$/.test(tex))
      return {tex, placement:left === '$' || left === '\\(' ? 'inline' : 'display'} as const
  }
  if (fence?.[1] || /^\\(?:frac|dfrac|tfrac|sqrt|int|lim|sum|prod|begin\{(?:matrix|cases|aligned|[bpv]matrix)\})/.test(s) && !/[\n。]/.test(s))
    return {tex:s, placement:'inline'} as const
}

// A literal user selection is the only authority for the extent of a formula.
// Existing LaTeX and explicitly pasted formulas never go through text conversion.
export function selectedFormula(text:string) {
  const validate = !text.includes('\\') && (/[^\x20-\x7e]/.test(text) || /[_^]/.test(text))
  return {selection:text || undefined, tex:validate ? '' : text}
}

export function mathIssue(tex:string, aligned=false) {
  if (!tex.trim()) return '请先填写公式'
  if (/\\placeholder\b|⬚/.test(tex)) return '还有空格没有填完'
  if (/\\(?:label|tag|nonumber|notag)\b/.test(tex)) return '请只填写公式内容，编号和引用标记由原稿保留'
  const stack: string[] = []
  let braces = 0
  for (const m of tex.matchAll(/\\(begin|end)\{([^{}]+)\}|\\.|[{}$%&]/g)) {
    const t = m[0]
    if (m[1] === 'begin') {
      if (/^(?:document|equation|align|gather|multline|figure|table)\*?$/.test(m[2])) return '请一次填写一个公式，换行对齐可用 aligned'
      stack.push(m[2])
    } else if (m[1] === 'end') {
      if (stack.pop() !== m[2]) return '公式中的环境没有配对'
    } else if (t === '{') braces++
    else if (t === '}' && --braces < 0) return '少了左花括号'
    else if (t === '%') return '公式中的百分号请写成 \\%'
    else if (t === '$' || /^\\[\[\]()]/.test(t)) return '请只保留公式内容，不要混合多个公式'
    else if (!stack.length && (t === '\\\\' || (t === '&' && !aligned))) return '多行公式请使用 aligned 或 cases'
  }
  if (braces || stack.length) return '请补全花括号或公式环境'
}

export function mathEdit(p:FormulaPoint, tex:string, placement:Placement, id:string) {
  const raw = p.existing === 'display' ? tex.trim() : tex.trim().replace(/\s*\n\s*/g,' ')
  if (p.existing) return {from:p.from, to:p.to, insert:raw}
  const formula = placement === 'inline' ? '$'+raw+'$' : placement === 'display'
    ? '\n\\[\n'+raw+'\n\\]\n' : '\n\\begin{equation}\\label{eq:'+id+'}\n'+raw+'\n\\end{equation}\n'
  return {from:p.from, to:p.to, insert:(p.prefix || '')+formula+(p.suffix || '')}
}

export function previewMath(row: Pick<Expression,'tex'|'aligned'>) {
  return row.aligned ? '\\begin{aligned}'+row.tex+'\\end{aligned}' : row.tex
}

// MathLive serializes \boldsymbol as the bm package's shorthand even in
// papers using only amsmath. Never introduce that dependency through the UI.
export function visualLatex(tex:string, original:string) {
  return /\\bm\b/.test(original) ? tex : tex.replace(/\\bm\b/g,'\\boldsymbol')
}
