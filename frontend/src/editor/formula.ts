import { WidgetType } from '@codemirror/view'
import { previewMath, type Expression } from './math'

// Never give individual symbols scroll boxes. Only shrink expressions that
// really exceed the whole line, including after a divider or font change.
const fit = new ResizeObserver(entries => {
  for (const {target} of entries) {
    const math = target.firstElementChild as HTMLElement | null
    if (!math || !target.clientWidth || !math.offsetWidth) continue
    math.style.zoom = String(Math.min(1, target.clientWidth / math.offsetWidth))
  }
})

export function releaseMath(root:HTMLElement) {
  root.querySelectorAll('.math-fit').forEach(n=>fit.unobserve(n))
}

let renderMath:typeof import('katex').render | undefined
export function showFormula(el: HTMLElement, tex: string, displayMode = false) {
  el.textContent = '公式'
  el.dataset.formula = tex
  if (tex.length > 4000) return
  function draw() {
    if (!renderMath || el.dataset.formula!==tex) return
    try {
      renderMath(tex,el,{output:'mathml',displayMode,trust:false,throwOnError:true,maxSize:8,maxExpand:300})
      el.querySelector('annotation')?.remove()
      if (el.classList.contains('math-fit')) fit.observe(el)
    } catch { el.textContent='公式 · 见成稿' }
  }
  if (renderMath) draw()
  else void import('katex').then(({render})=>{
    renderMath=render
    if (el.isConnected) draw()
  }).catch(()=>{ if (el.dataset.formula===tex) el.textContent='公式 · 见成稿' })
}

export const vFormula = {
  mounted(el: HTMLElement, {value}: {value: string}) { showFormula(el, value) },
  updated(el: HTMLElement, {value}: {value: string}) { if (value !== el.dataset.formula) showFormula(el, value) },
}

export class Formula extends WidgetType {
  constructor(readonly tex: string, readonly index: number) { super() }
  eq(other: Formula) { return other.tex === this.tex && other.index === this.index }
  ignoreEvent() { return false }
  destroy(el: HTMLElement) { fit.unobserve(el) }
  toDOM() {
    const el = document.createElement('span')
    el.className = 'math-inline math-fit'
    el.dataset.math = String(this.index)
    el.dataset.tip = '编辑公式'
    el.setAttribute('aria-label','编辑公式')
    showFormula(el,this.tex)
    return el
  }
}

export class DisplayMath extends WidgetType {
  constructor(readonly rows:Expression[],readonly numbers?:Record<string,string>) { super() }
  eq(other:DisplayMath) {
    return this.rows.length === other.rows.length && this.rows.every((r,i) => {
      const o = other.rows[i]
      return r.tex === o.tex && r.aligned === o.aligned && r.key === o.key && (!r.key || this.numbers?.[r.key] === other.numbers?.[r.key])
    })
  }
  ignoreEvent() { return false }
  destroy(el: HTMLElement) { releaseMath(el) }
  toDOM() {
    const el = document.createElement('span')
    this.rows.forEach((row,i) => {
      const button = document.createElement('button')
      button.type = 'button'
      button.className = 'math-row'
      button.dataset.row = String(i)
      const number = row.key && this.numbers?.[row.key]
      button.setAttribute('aria-label','编辑公式' + (number ? ' '+number : ''))
      button.dataset.tip = '编辑公式'
      const expr = document.createElement('span')
      expr.className = 'math-fit'
      showFormula(expr,previewMath(row),true)
      button.append(expr)
      if (number) {
        const n = document.createElement('span')
        n.className = 'math-number'
        n.textContent = '('+number+')'
        button.append(n)
      }
      el.append(button)
    })
    return el
  }
}
