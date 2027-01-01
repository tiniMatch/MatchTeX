import { EditorState, type Range } from '@codemirror/state'
import { Decoration, EditorView, keymap, WidgetType } from '@codemirror/view'
import { defaultKeymap } from '@codemirror/commands'
import { Formula, showFormula, releaseMath } from './formula'
import { cellField, cellPaste, cellText, changeCell, withoutUnit, type Cell } from './table'
import { editRange, escapeText, type Field } from './writing'
import type { Library } from './references'
import { semanticSpan } from './clipboard'
import { manuscriptPaste, sheetData } from './paste'

export function paintCell(el:HTMLElement,c:Cell,library:Library,interactive=true) {
  const f=cellField(c,library)
  releaseMath(el)
  el.replaceChildren()
  if (!f) { el.textContent='查看成稿'; return }
  paintField(el,f,interactive)
  if (c.unit && c.raw) el.append(c.unit)
}

export function paintField(el:HTMLElement,f:Field,interactive=false) {
  function draw(root:HTMLElement,from:number,to:number) {
    let pos=from
    for (const t of f.atoms) {
      if (t.start<from || t.end>to) continue
      if (pos<t.start) root.append(f.value.slice(pos,t.start))
      const span=document.createElement('span')
      if (t.formula) {
        span.className='math-inline math-fit'
        if (interactive) {
          span.dataset.math=String(t.start)
          span.dataset.tip='编辑公式'
        }
        showFormula(span,t.formula)
      } else {
        span.className=t.superscript ? 'symbol sup' : 'symbol'
        span.textContent=f.value.slice(t.start,t.end)
      }
      root.append(span)
      pos=t.end
    }
    if (pos<to) root.append(f.value.slice(pos,to))
  }
  let pos=0
  for (const m of f.marks) {
    draw(el,pos,m.start)
    const span=document.createElement('span')
    span.className=m.style
    draw(span,m.start,m.end)
    el.append(span)
    pos=m.end
  }
  draw(el,pos,f.value.length)
}

class Unit extends WidgetType {
  constructor(readonly unit:string) {super()}
  toDOM() {
    const span=document.createElement('span')
    span.textContent=this.unit
    return span
  }
}

function marks(f:Field,unit?:string) {
  const atoms=f.atoms.map(t=>(t.formula ? Decoration.replace({widget:new Formula(t.formula,t.start)}) :
    Decoration.mark({class:'symbol'})).range(t.start,t.end))
  const lines:Range<Decoration>[]=[...atoms,...f.marks.map(m=>Decoration.mark({class:m.style}).range(m.start,m.end))]
  if (unit) lines.push(Decoration.widget({widget:new Unit(unit),side:1}).range(f.value.length))
  return {atoms:Decoration.set(atoms),lines:Decoration.set(lines,true)}
}

export type CellFormula={tex:string; existing?:'inline'; remove?:{from:number;to:number}; apply:(tex?:string)=>boolean}

export type SheetClipboard={last?:{id:string; raw:string; text:string; multiline:boolean}}
const clipboardType='application/x-matchtex-cell'
type Actions={
  source:string
  clipboard:SheetClipboard
  change:(raw:string,typing:boolean,selection?:{anchor:number;head:number})=>void
  paste:(data:string[][])=>void
  error:(text:string)=>void
  formula:(point:CellFormula)=>void
}

// Exactly one CodeMirror view in the sheet. Its selection uses the same
// inline source offsets and atomic formula widgets as the manuscript.
export function editCell(host:HTMLElement,initial:Cell,library:Library,label:string,actions:Actions) {
  let cell=initial
  const first=cellField(cell,library)
  if (!first) return
  let field:Field=first
  let decorations=marks(field,cell.raw && cell.unit)
  let composing:{raw:string;anchor:number;head:number}|undefined
  function reject() {
    actions.error(cell.numeric ? '此处填写数字，原单位会自动保留。' : '选区包含引用或特殊格式，请保留这部分再修改。')
    return false
  }
  function update(raw:string,typing=false,expected?:string) {
    const next={...cell,raw}
    const projection=cellField(next,library)
    if (!projection || expected!==undefined && projection.value!==expected) return false
    const previous=cell.raw
    cell=next
    field=projection
    decorations=marks(field,cell.raw && cell.unit)
    if (!composing && raw!==previous) actions.change(raw,typing)
    return true
  }
  function replace(a:number,b:number,insert:string) {
    const raw=changeCell(cell,field,a,b,insert)
    if (raw===undefined) return reject()
    const tail=field.value.length-b
    if (!update(raw)) return reject()
    const at=Math.max(0,field.value.length-tail)
    view.update([view.state.update({changes:{from:0,to:view.state.doc.length,insert:field.value},selection:{anchor:at}})])
    return true
  }
  function formula(pos?:number) {
    const {from,to}=view.state.selection.main
    const atom=field.atoms.find(t=>t.formula && (pos!==undefined ? t.start===pos : t.start===from && t.end===to))
    if (atom?.formula) {
      const tex=atom.formula
      const a=atom.start,b=atom.end
      const content=editRange(field,a,b,tex)
      if (!content) return reject()
      const original=cell.raw.slice(content.from,content.to)
      actions.formula({tex,existing:'inline',remove:{from:a,to:b},apply:next=>
        replace(a,b,next ? original.replace(tex,()=>next) : '')})
    } else {
      if (field.atoms.some(t=>t.start<to && t.end>from)) return reject()
      actions.formula({tex:field.value.slice(from,to),apply:tex=>!!tex && replace(from,to,'\\('+tex+'\\)')})
    }
  }
  function copy(e:ClipboardEvent,cut=false) {
    const {from,to}=view.state.selection.main
    if (!e.clipboardData || from===to) return true
    const text=cellText(field,from,to)+(cell.unit && cell.raw && !from && to===field.value.length ? cell.unit : '')
    e.clipboardData.setData('text/plain',text)
    const span=semanticSpan(field,from,to)
    if (span) {
      if (cell.unit && cell.raw && !from && to===field.value.length) span.append(cell.unit)
      e.clipboardData.setData('text/html',span.outerHTML)
    }
    // Keep raw TeX private to this sheet. A clipboard from another app can
    // only supply ordinary text or explicitly delimited, checked formulas.
    const whole=field.marks.every(m=>from>=m.end || to<=m.start || from<=m.start && to>=m.end)
    if (whole && !cell.unit && field.offsets[from]>=0 && field.offsets[to]>=0 &&
        field.atoms.every(t=>t.formula || t.key || t.end<=from || t.start>=to)) {
      const raw=cell.raw.slice(field.offsets[from],field.offsets[to])
      const id=crypto.randomUUID()
      actions.clipboard.last={id,text,raw,multiline:text.includes('\n')}
      e.clipboardData.setData(clipboardType,id)
    }
    if (cut) replace(from,to,'')
    return true
  }
  releaseMath(host)
  host.replaceChildren()
  const state=EditorState.create({
    doc:field.value,
    extensions:[
      EditorView.lineWrapping,
      EditorView.contentAttributes.of({'aria-label':label,spellcheck:'false'}),
      EditorView.decorations.of(()=>decorations.lines),
      EditorView.atomicRanges.of(()=>decorations.atoms),
      EditorView.domEventHandlers({
        copy:e=>copy(e),cut:e=>copy(e,true),
        dragstart:()=>true, drop:()=>true,
        paste(e) {
          const source=e.clipboardData?.getData('text/plain') || ''
          if (!source) return true
          const clip=actions.clipboard.last
          const {from,to}=view.state.selection.main
          if (clip && clip.text===source && clip.id===e.clipboardData?.getData(clipboardType)) {
            if (clip.multiline && !/\\(?:makecell|shortstack)\b/.test(cell.before || ''))
              actions.error('多行表头只能粘贴到多行单元格。')
            else replace(from,to,clip.raw)
            return true
          }
          const html=e.clipboardData?.getData('text/html') || ''
          const text=withoutUnit(source.replace(/\r\n?/g,'\n').replace(/\n$/,''),cell)
          if (text.includes('\t') || /<table\b/i.test(html)) {
            const data=sheetData(source,html)
            if (!data) { actions.error('表格含合并单元格或复杂内容，请分开粘贴。');return true }
            if (data.length>1 || data[0].length>1) {actions.paste(data);return true}
          }
          const mixed=manuscriptPaste(/<table\b/i.test(html) ? '' : html,text,actions.source)
          const plain=text.replace(/\s*\n\s*/g,' ')
          const raw=mixed?.raw?.includes('\n\\[') ? undefined : mixed?.raw?.replace(/\s*\n\s*/g,' ') ?? cellPaste(plain)
          if (mixed?.error || raw===undefined) actions.error(mixed?.error || '请通过「公式」插入特殊公式。')
          else {
            replace(from,to,raw)
            if (mixed.notice) actions.error(mixed.notice)
          }
          return true
        },
        compositionstart() {
          const {anchor,head}=view.state.selection.main
          composing={raw:cell.raw,anchor,head}
        },
        compositionend(e) {
          const before=composing
          composing=undefined
          // The view may still contain the uncommitted pinyin. Its selection
          // does not belong to the pre-composition document in undo history.
          if (before && before.raw!==cell.raw && e.data) actions.change(cell.raw,true,before)
          if (!e.data && before && before.raw!==cell.raw) {
            composing=before
            update(before.raw,true)
            composing=undefined
            view.update([view.state.update({changes:{from:0,to:view.state.doc.length,insert:field.value},
              selection:{anchor:before.anchor,head:before.head}})])
          }
        },
      }),
      keymap.of(defaultKeymap)
    ]
  })
  const view=new EditorView({
    state,parent:host,
    dispatchTransactions(trs,v) {
      for (const tr of trs) {
        if (tr.docChanged) {
          let raw:string|undefined
          tr.changes.iterChanges((a,b,_x,_y,text)=>{
            const insert=text.toString()
            if (!insert.includes('\n')) raw=changeCell(cell,field,a,b,escapeText(insert))
          })
          if (raw===undefined || !update(raw,true,tr.newDoc.toString())) {reject();return}
        }
        v.update([tr])
      }
    },
  })
  return {view,formula}
}
