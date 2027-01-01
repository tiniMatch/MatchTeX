import { asParagraph, headingSpan, duplicate, labels, listBoundary, pastePiece, removalIssue, revise, sectionOrObject, selectedPiece, swapNeighbor, type Piece, type Revision } from './blocks'
import { levels, levelNames } from './structure'
import { targetName, printedNumber, refText, texLibrary, type CitationPoint } from './references'
import { type ChangeSet, Compartment, EditorState, StateEffect, StateField, Transaction, type Range } from '@codemirror/state'
import { Decoration, EditorView, keymap, showTooltip, WidgetType } from '@codemirror/view'
import { defaultKeymap, insertNewline } from '@codemirror/commands'
import { h, render } from 'vue'
import { Bot } from 'lucide-vue-next'
import { DisplayMath, Formula, releaseMath } from './formula'
import { paintCell } from './cellView'
import { removableDisplay, selectedFormula, unwrapMath, type FormulaPoint } from './math'
import { Picture } from './pdf'
import { manuscriptPaste, sheetData } from './paste'
import { readTable, type Grid } from './table'
import { writeClipboard, clipStorage as storageKey, type Clip } from './clipboard'
import { editRange, escapeText, type Field, type SourceEdit } from './writing'
import { followField, remapPosition, applyEdits, isCard, paperChange, projectPaper, textDiff, toggleMark, withMetadata, type Paper } from './paper'

function placeholder(f: Field) {
  if (f.kind === 'body') return f.label === '正文' ? '写正文…' : f.label
  return /^[a-z]/i.test(f.label) ? 'Enter '+f.label : '填写'+f.label
}

// The button belongs to the body, even when many appendix pages follow it.
// A block decoration keeps it out of selections and clipboard text.
class AddSection extends WidgetType {
  constructor(readonly append:()=>void) { super() }
  eq(other:AddSection) { return other.append===this.append }
  toDOM() {
    const row=document.createElement('div')
    row.className='section-insert'
    const button=document.createElement('button')
    button.type='button'
    button.className='add-section btn btn-ghost btn-sm'
    button.textContent='添加章节'
    button.setAttribute('aria-label','添加章节')
    button.onclick=this.append
    row.append(button)
    return row
  }
}

class HeadingButton extends WidgetType {
  constructor(readonly level:number, readonly numbered:boolean) { super() }
  eq(other:HeadingButton) { return this.level === other.level && this.numbered === other.numbered }
  ignoreEvent() { return false }
  toDOM() {
    const button = document.createElement('button')
    button.type = 'button'
    button.className = this.numbered ? 'adjust-heading' : 'adjust-heading unmarked'
    button.textContent = levelNames[this.level]
    button.setAttribute('aria-haspopup','menu')
    button.setAttribute('aria-expanded','false')
    // Keep Enter and Space on the control out of the editor's keymap.
    button.onkeydown = event => event.stopPropagation()
    if (!this.numbered) button.append(' · 无编号')
    return button
  }
}

class ObjectButton extends WidgetType {
  constructor(readonly label:string, readonly replace=false) { super() }
  eq(other:ObjectButton) { return this.label===other.label && this.replace===other.replace }
  ignoreEvent() { return false }
  toDOM() {
    const button=document.createElement('button')
    button.type='button'
    button.className=this.replace ? 'replace-image' : 'object-menu'
    if (this.replace) button.textContent='更换图片'
    else {
      button.dataset.tip=this.label+'操作'
      button.setAttribute('aria-label',button.dataset.tip)
      button.setAttribute('aria-haspopup','menu')
      button.setAttribute('aria-expanded','false')
    }
    button.onkeydown=e=>e.stopPropagation()
    return button
  }
}

function bibliographyPreview(doc:Paper,f:Field) {
  const inline=doc.source.slice(f.from,f.to).includes('\\begin{thebibliography}')
  const refs=inline ? texLibrary(doc.source.slice(f.from,f.to)).refs : doc.refs
  const rows=refs.map(r=>({key:r.key,text:refText(r.text),number:printedNumber(doc.library.printedCites,r.key)}))
  // An external .bib may contain hundreds of items not printed in this paper.
  const displayed=inline ? rows : rows.filter(row=>row.number).sort((a,b)=>a.number!-b.number!)
  if (displayed.length) return new ReferenceList(displayed)
}

class ReferenceList extends WidgetType {
  constructor(readonly rows: {key:string;text:string;number?:number}[]) { super() }
  eq(other:ReferenceList) {
    return this.rows.length===other.rows.length && this.rows.every((r,i)=>{
      const next=other.rows[i]
      return r.key===next.key && r.number===next.number && r.text===next.text
    })
  }
  ignoreEvent() { return false }
  toDOM() {
    const list=document.createElement('span')
    list.className='paper-references'
    list.append('参考文献 · '+this.rows.length)
    for (const r of this.rows) {
      const button=document.createElement('button')
      button.type='button'
      button.dataset.entry=r.key
      if (r.number) button.dataset.number='['+r.number+']'
      button.textContent=r.text
      list.append(button)
    }
    return list
  }
}

class TablePreview extends WidgetType {
  constructor(readonly source:string, readonly grid:Grid,readonly library:Paper['library']) { super() }
  eq(other:TablePreview) { return this.source === other.source && (!this.source.includes('ref{') && !this.source.includes('cite') || this.library===other.library) }
  ignoreEvent() { return false }
  destroy(el:HTMLElement) { releaseMath(el) }
  toDOM() {
    const box = document.createElement('span')
    const table = document.createElement('table')
    box.className = 'table-preview'
    table.classList.toggle('wide-table',this.grid[0].reduce((n,c)=>n+(c.colspan || 1),0)>5)
    box.append(table)
    for (const [i,row] of this.grid.slice(0,6).entries()) {
      const tr = table.insertRow()
      row.forEach((c,j)=>{
        if (c.covered) return
        const td = tr.insertCell()
        const content = document.createElement('span')
        td.append(content)
        td.dataset.cell = i+':'+j
        td.colSpan = c.colspan || 1
        td.rowSpan = c.rowspan || 1
        if (c.style) content.className=c.style
        paintCell(content,c,this.library,false)
      })
    }
    if (this.grid.length > table.rows.length) box.append('另有 '+(this.grid.length-table.rows.length)+' 行')
    return box
  }
}

function isDetail(f: Field) {
  return f.kind==='author' || f.kind==='title' && !!(f.marked || f.definition) || f.kind==='meta' && !f.caption && !f.front
}

function decorate(doc: Paper, project: string, editable: boolean, append:()=>void) {
  const lines: Range<Decoration>[] = [], atoms: Range<Decoration>[] = []
  doc.fields.forEach((f, i) => {
    const pos = doc.starts[i]
    const attrs: Record<string, string> = { 'data-index': String(i), 'aria-label': f.label }
    if (f.caption) {
      attrs['data-caption'] = f.caption.above ? 'above' : 'below'
      const number = f.number
      if (!isCard(f) && number) attrs['data-title'] = targetName(f.caption.kind,doc.library.english) + ' ' + number
    }
    if (isCard(f)) {
      if (editable && f.kind==='object' && f.label!=='参考文献') {
        attrs['data-controls']=''
        if (f.picture) lines.push(Decoration.widget({widget:new ObjectButton(f.label,true),side:-1}).range(pos))
        lines.push(Decoration.widget({widget:new ObjectButton(f.label),side:-1}).range(pos))
      }
      const grid = f.label === '表格' && readTable(doc.source,f)
      const list=f.label==='参考文献' && f.kind==='object' ? bibliographyPreview(doc,f) : undefined
      const widget = list || (f.equations ? new DisplayMath(f.equations, doc.library.numbers) :
        f.picture ? new Picture(project, f.picture.path) : grid ? new TablePreview(doc.source.slice(f.from,f.to),grid,{...doc.library,refs:doc.refs,targets:doc.targets}) : null)
      if (f.equations) attrs['data-display'] = ''
      else if (f.picture) attrs['data-picture'] = ''
      else attrs['data-action'] = f.kind === 'include' ? (['论文信息','封面'].includes(f.label) ? '点击填写' : /摘要|Abstract/.test(f.label) ? '编辑摘要' : '打开章节') : f.label === '参考文献' ? '查看文献'
        : editable && grid ? '编辑表格' : '查看成稿'
      const range = (widget ? Decoration.replace({widget}) : Decoration.mark({})).range(pos,pos + f.label.length)
      if (widget) lines.push(range)
      atoms.push(range)
    } else {
      if (f.kind==='item' || f.kind==='abstract' && (f.front || doc.fields[i-1]?.kind!=='abstract') ||
          f.kind==='meta' && f.front) attrs['data-label'] = f.label
      if (isDetail(f)) {
        attrs['data-label']=f.label
        attrs['data-detail']=f.label.replace(/[^\x00-\xff]/g,'xx').length<=18 ? 'inline' : 'stacked'
      }
      if (f.marked) attrs['data-fill']=''
      if (f.kind==='body' && f.label!=='正文') attrs['data-label']=f.label
      if (f.number && f.heading) attrs['data-number'] = f.number
      if (f.heading) {
        const depth = levels.indexOf(f.heading.command) - (doc.library.book ? 0 : 1)
        attrs['data-level'] = String(depth+1)
        if (editable && depth >= 0) {
          const widget = new HeadingButton(depth, f.heading.numbered)
          lines.push(Decoration.widget({widget,side:1}).range(pos+f.value.length))
        }
      }
      const after = doc.fields[i+1]
      if (!f.value && f.kind==='body' && !doc.fields[i-1]?.heading && (after?.caption || after && isCard(after))) attrs['data-gap'] = ''
      else if (!f.value && f.kind!=='item') attrs['data-hint'] = f.caption ? f.label : placeholder(f)
    }
    lines.push(Decoration.line({ class: 'paper-line ' + (f.kind==='title' && isDetail(f) ? 'meta' : f.kind), attributes: attrs }).range(pos))
    if (f.kind === 'body' || f.kind === 'abstract') {
      for (const br of f.value.matchAll(/\n/g)) {
        lines.push(Decoration.line({class:'paper-line '+f.kind,attributes:{'data-index':String(i)}}).range(pos+br.index!+1))
      }
    }
    for (const t of f.atoms) {
      const ref = t.cite ? doc.refs.find(r => r.key === t.key) : undefined
      const attributes:Record<string,string> = t.note!==undefined
        ? {'data-note':String(t.start),'data-tip':t.note||'脚注'}
        : t.cite && t.key ? {'data-ref':t.key,'data-from':String(f.offsets[t.start]),'data-tip':ref ? refText(ref.text) : '查看出处'}
        : t.link && editable ? {'data-link':String(t.start),'data-tip':t.link.text+' · 更换引用'} : {}
      const mark = t.formula ? Decoration.replace({widget:new Formula(t.formula,t.start)})
        : Decoration.mark({class:t.superscript ? 'citation sup' : t.key ? 'citation' : 'symbol',attributes})
      const range = mark.range(pos + t.start, pos + t.end)
      lines.push(range)
      atoms.push(range)
    }
    for (const m of f.marks) lines.push(Decoration.mark({ class: m.style }).range(pos + m.start, pos + m.end))
  })
  if (editable && doc.fields.length && !doc.definitions) {
    const next=doc.fields.findIndex(f=>(f.heading?.at ?? f.from)>=doc.bodyEnd && (f.kind!=='body' || f.label!=='正文'))
    const widget=new AddSection(append)
    const at=next<0 ? doc.text.length : doc.starts[next]
    lines.push(Decoration.widget({widget,block:true,side:next<0 ? 1 : -1}).range(at))
  }
  return { lines: Decoration.set(lines, true), atoms: Decoration.set(atoms, true) }
}

const refreshed = StateEffect.define<Paper>()
const access = new Compartment()
const editable = (yes: boolean) => [EditorView.editable.of(yes), EditorState.readOnly.of(!yes)]
const clipboardTag = 'application/x-matchtex-selection'

export function paperView(parent: HTMLElement, initial: Paper, fragment: boolean, enabled: boolean, actions: {
  projectId: string
  append: () => void
  edit: (expected: string, changes: SourceEdit[]) => boolean
  update: (paper: Paper) => void
  cursor: (i: number, pos: number) => void
  sources: (keys: string, from: number) => void
  card: (field: Field, cell?:string) => void
  replaceImage: (picture: NonNullable<Field['picture']>) => void
  sheet: (data:string[][])=>void
  target: (point:CitationPoint) => void
  follow: () => void
  agent: () => void
  menu: (field:Field, anchor:HTMLElement) => void
  note: (source:string, from:number, to:number, text:string) => void
  formula: (point:FormulaPoint) => void
  message: (msg:string, undo?:()=>void) => void
  reject: (msg: string, pos: number) => void
  file: (file: File) => void
  undo: (redo: boolean) => void
  boundary: () => void
  composing: (active: boolean) => void
}) {
  let doc = initial
  let pendingMove: {piece:Piece; source:string; id:string} | undefined
  let requested:Piece | undefined
  let copied: Clip | undefined
  function recall(id: string) {
    if (copied?.id === id) return copied
    try {
      const saved: Clip | null = JSON.parse(sessionStorage.getItem(storageKey) || 'null')
      if (saved?.id === id && saved.project === actions.projectId) return saved
    } catch { /* Private browsing may disable session storage. */ }
  }
  // Let CodeMirror keep the native marked range and selection. Replacing its
  // transaction mid-composition makes WebKit append every Pinyin prefix.
  let composing = false
  let typed: ChangeSet | undefined
  let deferred: Paper | undefined
  const marks = StateField.define({
    create: () => decorate(doc,actions.projectId,enabled,actions.append),
    update(prev, tr) {
      if (tr.effects.some(e => e.is(refreshed))) return decorate(doc,actions.projectId,enabled,actions.append)
      return tr.docChanged ? {lines:prev.lines.map(tr.changes), atoms:prev.atoms.map(tr.changes)} : prev
    },
    provide: field => [EditorView.decorations.from(field, value => value.lines), EditorView.atomicRanges.of(v => v.state.field(field).atoms)],
  })
  function sync(next: Paper, cursor?: number, event?: string) {
    // Resolving a reference in another chapter can change the displayed text length.
    let selection
    if (cursor == null && doc.source === next.source && doc.text !== next.text) {
      const {anchor,head} = view.state.selection.main
      const start = remapPosition(doc,next,anchor), end = remapPosition(doc,next,head)
      if (start !== undefined && end !== undefined) selection = {anchor:start,head:end}
    }
    const current = view.state.doc.toString()
    // Several distant cross-references can resolve at once. A single diff
    // replaces everything between them, including the scroll anchor.
    const changes = current===next.text ? undefined :
      current===doc.text && doc.source===next.source && doc.fields.length===next.fields.length
        ? doc.fields.flatMap((f,i) => {
            const g=next.fields[i]
            const before=isCard(f)?f.label:f.value, after=isCard(g)?g.label:g.value
            if (before===after) return []
            const {from,to,insert}=textDiff(before,after)
            return [{from:doc.starts[i]+from,to:doc.starts[i]+to,insert}]
          })
        : textDiff(current, next.text)
    const effects:StateEffect<unknown>[]=[refreshed.of(next)]
    if (selection && view.hasFocus) {
      const caret=view.coordsAtPos(view.state.selection.main.head)
      const bounds=view.scrollDOM.getBoundingClientRect()
      if (caret && caret.top>=bounds.top && caret.bottom<=bounds.bottom)
        effects.push(EditorView.scrollIntoView(selection.head,{y:'start',yMargin:caret.top-bounds.top}))
    }
    doc = next
    actions.update(doc)
    const tr = view.state.update({ changes, effects, userEvent: event,
      selection: cursor == null ? selection : { anchor: Math.min(cursor, doc.text.length) },
      scrollIntoView: cursor != null })
    view.update([tr])
  }
  function point() {
    const { field, offset, i } = doc.locate(view.state.selection.main.head)
    if (!field) return
    const {from,to}=view.state.selection.main
    const line=to>from && doc.text[to-1]==='\n' ? doc.locate(from).i : i
    actions.cursor(line, field.offsets[offset] >= 0 ? field.offsets[offset] : field.from)
  }
  // A pasted section can change the level of its new neighbour too.
  function skips(paper:Paper) {
    let previous=fragment ? undefined : paper.library.book ? -1 : 0
    let gaps=0
    for (const {heading} of paper.fields) {
      if (!heading?.numbered) continue
      const depth=levels.indexOf(heading.command)
      if (previous!==undefined && depth>previous+1) gaps++
      previous=depth
    }
    return gaps
  }
  function commit(revision:Revision):boolean {
    if ('error' in revision) {
      actions.message(revision.error)
      return false
    }
    if (view.state.readOnly || composing) return false
    const {edits,cursor}=revision
    const next=projectPaper(applyEdits(doc.source,edits),fragment,doc.library)
    actions.boundary()
    if (!actions.edit(doc.source,edits)) return false
    actions.boundary()
    if (skips(next)>skips(doc)) actions.message("章节层级有跳跃，编号可能不连续")
    // A heading or a caption can precede or overlap its source container.
    let pos=next.text.length
    for (const [i,f] of next.fields.entries()) {
      if (f.front && f.from>cursor && next.fields.some(g=>g.from<=cursor && cursor<=g.to)) continue
      if (isCard(f)) {
        if (f.from>=cursor) { pos=next.starts[i]; break }
      } else if (f.to>=cursor) {
        pos=next.starts[i]+Math.max(0,f.offsets.findIndex(n=>n>=cursor))
        break
      }
    }
    sync(next,pos,'input')
    view.focus()
    point()
    return true
  }
  function blockAction(field:Field,action:'copy'|'cut'|'delete'|'up'|'down'|'body') {
    if (view.state.readOnly || composing || !doc.fields.includes(field)) return
    if (action==='body') return commit(asParagraph(doc,field))
    const part=sectionOrObject(doc,field)
    if (!part) return actions.message('这一节还有单独排版的内容，请缩小选区')
    if (action==='up' || action==='down') return commit(swapNeighbor(doc,part,action==='up'?-1:1))
    if (action==='delete') {
      if (commit(revise(doc,part))) {
        const after=doc.source
        actions.message(field.heading ? '已删除整节' : '已删除'+field.label,()=>{
          if (view.dom.isConnected && doc.source===after && !view.state.readOnly) actions.undo(false)
          else actions.message('文稿已变动，请按顺序撤销')
        })
      }
      return
    }
    view.focus()
    view.dispatch({selection:{anchor:part.a,head:part.b}})
    requested=part
    try {
      if (!document.execCommand(action) || requested) actions.message('请用键盘复制或剪切已选内容')
    } finally { requested=undefined }
  }
  function replace(from: number, to: number, text: string, event: string, raw?: string) {
    if (view.state.readOnly) return
    const update = paperChange(doc, from, to, text, raw)
    if (!update && from!==to && !doc.range(from,to)) {
      const part=selectedPiece(doc,from,to)
      if (composing || view.state.doc.toString()!==doc.text) sync(doc)
      if (!part) return actions.message('选区只包含了部分标题、图表或其他排版内容，请选完整后再试')
      return commit(revise(doc,part,raw ?? escapeText(text)))
    }
    const next = update && projectPaper(applyEdits(doc.source, update.edits), fragment, doc.library)
    if (event === 'input.paste') actions.boundary()
    if (next && update && actions.edit(doc.source, update.edits)) {
      if (raw && event === 'input.paste') {
        const edit = update.edits.find(e => e.from >= doc.locate(from).field.from)!
        const end = edit.from + edit.insert.length - doc.locate(from).field.suffix.length
        const i = next.fields.findIndex(f => !isCard(f) && f.from <= end && f.to >= end)
        if (i >= 0) update.cursor = next.starts[i] + Math.max(0,next.fields[i].offsets.findIndex(n => n >= end))
      }
      sync(next, update.cursor, event)
      if (event === 'input.paste') actions.boundary()
      point()
    } else {
      // A native composition can already have updated the DOM. Restore the authoritative view.
      sync(doc)
      const field=doc.locate(from).field
      if (!update && field?.paired && text.includes(',')) actions.message('请分栏填写，栏内可以用中文逗号')
      else if (!update) actions.reject('选区包含独立的排版结构，请在段落内修改', field?.from ?? 0)
    }
  }
  function finishComposition(cancelled: boolean) {
    if (!composing) return
    composing = false
    actions.composing(false)
    const changes = typed, incoming = deferred
    typed = deferred = undefined
    if (cancelled || !changes || view.state.doc.toString() === doc.text) {
      sync(incoming ?? doc)
      return
    }
    apply(changes, 'input.type', incoming)
  }
  function dispatch(tr: Transaction) {
    if (composing) {
      if (tr.docChanged) typed = typed ? typed.compose(tr.changes) : tr.changes
      view.update([tr])
      return
    }
    if (!tr.docChanged) {
      view.update([tr])
      if (tr.selection) point()
      return
    }
    apply(tr.changes, tr.annotation(Transaction.userEvent) ?? 'input')
  }
  function apply(changes: ChangeSet, event:string, incoming?: Paper) {
    const edits: [number, number, string][] = []
    changes.iterChanges((a, b, _c, _d, text) => edits.push([a, b, text.toString()]))
    if (edits.length !== 1) {
      sync(incoming ?? doc)
      return actions.reject('请一次修改一个选区', 0)
    }
    let [a, b, insert] = edits[0]
    if (incoming) {
      const {field, i} = doc.locate(a)
      if (doc.source === incoming.source) {
        const from = remapPosition(doc,incoming,a), to = remapPosition(doc,incoming,b)
        if (from === undefined || to === undefined) {
          sync(incoming)
          return actions.reject('请在正文中输入「' + insert + '」',field?.from ?? 0)
        }
        a = from
        b = to
      } else {
        const moved = field && followField(doc, incoming, field)
        if (!moved || moved.value !== field.value || !doc.range(a,b)) {
          sync(incoming)
          return actions.reject('组词时原段落有变动，未写入「' + insert + '」', field?.from ?? 0)
        }
        const delta = incoming.starts[incoming.fields.indexOf(moved)] - doc.starts[i]
        a += delta
        b += delta
      }
      doc = incoming
    }
    replace(a, b, insert, event)
  }
  function focus(pos: number, center = false,length=0) {
    view.focus()
    view.dispatch({ selection: { anchor: pos,head:pos+length }, effects: EditorView.scrollIntoView(pos, { y: center ? 'center' : 'nearest' }) })
  }
  function formulaPoint(from:number,to:number,paste?:ReturnType<typeof unwrapMath>):FormulaPoint|undefined {
    const range = doc.range(from,to)
    if (!range || !['body','abstract','item'].includes(range.field.kind)) return
    const {field,a,b} = range
    const value = field.value.slice(a,b)
    if (value.includes('\n') || field.atoms.some(t=>t.start < b && a < t.end) ||
        field.marks.some(m=>a < m.end && b > m.start)) return
    const point = editRange(field,a,b,'')
    if (!point) return
    const block = field.kind === 'body' && !field.marks.some(m=>a>m.start && a<m.end) && !field.prefix.trim()
    return {source:doc.source,from:point.from,to:point.to,...(paste || selectedFormula(value)),
      placement:block ? paste?.placement : 'inline', block, prefix:a === 0 ? field.prefix : '', suffix:field.suffix}
  }
  function openFormula(paste?: ReturnType<typeof unwrapMath>) {
    if (view.state.readOnly) return
    const {from,to} = view.state.selection.main
    const point = formulaPoint(from,to,paste)
    if (point) actions.formula(point)
    else actions.reject('请选择正文或摘要中的连续文字',doc.locate(from).field?.from ?? 0)
  }
  function editFormula(f: Field, index:number) {
    if (view.state.readOnly) return
    const t = f.atoms.find(t=>t.start===index && t.formula)
    if (!t) return
    const start = f.offsets[t.start], stop = f.offsets[t.end]
    const size = doc.source.startsWith('$$',start) || doc.source.startsWith('\\(',start) ? 2 : 1
    actions.formula({source:doc.source,from:start+size,to:stop-size,tex:t.formula!,existing:'inline'})
  }
  function boundary(backward:boolean) {
    if (view.state.readOnly || composing) return false
    const {head,empty}=view.state.selection.main
    const {field,offset,i}=doc.locate(head)
    if (!field) return false
    if (!empty) {
      const {from,to}=view.state.selection.main
      if (doc.range(from,to)) return false
      replace(from,to,'',backward ? 'delete.backward' : 'delete.forward')
      return true
    }
    if (!offset && backward) {
      if (field.heading) {
        commit(asParagraph(doc,field))
        return true
      }
      if (field.list) {
        const change=listBoundary(doc,field,false)
        if (change) {commit(change);return true}
      }
    }
    if (backward ? offset!==0 : offset!==field.value.length) return false
    // The first press next to an object selects it, the second deletes it.
    const j=i+(backward ? -1:1)
    const other=doc.fields[j]
    if (!other || field.kind!=='body') return false
    const card=other.caption && !isCard(other) ? doc.fields[j+(backward?-1:1)] : other
    if (!card?.block || !isCard(card)) return false
    const part=sectionOrObject(doc,card)
    if (!part) return false
    view.dispatch({selection:{anchor:part.a,head:part.b},scrollIntoView:true})
    return true
  }
  function selectField() {
    const {from,to} = view.state.selection.main
    const {field,i}=doc.locate(from)
    if (!field || !['title','author','meta'].includes(field.kind)) return false
    const anchor=doc.starts[i], head=anchor+field.value.length
    if (to>head) return false
    view.dispatch({selection:{anchor,head}})
    return true
  }
  // Skip headings on the way out of front matter, but never skip a linked chapter.
  function afterFront(i:number) {
    const j=doc.fields.findIndex((f,k)=>k>i && (f.front || f.kind==='abstract' || f.kind==='body' || f.kind==='include'))
    const next=doc.fields[j]
    // An empty final paragraph can end exactly where the bibliography starts.
    return next && (next.to<=doc.bodyEnd || next.front) ? j : -1
  }
  function nextDetail(delta:number,tab=false) {
    const {head}=view.state.selection.main
    const {field,i}=doc.locate(head)
    if (tab && delta===1 && (field?.kind==='abstract' || field?.front==='keywords')) {
      const j=afterFront(i)
      if (j<0) return false
      const next=doc.fields[j]
      if (next.kind==='include') actions.card(next)
      else focus(doc.starts[j])
      return true
    }
    const next=doc.fields[i+delta]
    if (!field || !next || ![field,next].every(f=>isDetail(f) || f.kind==='title' || f.front)) return false
    focus(doc.starts[i+delta],false,next.front ? 0 : next.value.length)
    return true
  }
  function enter() {
    const { head, empty } = view.state.selection.main
    const { field, i } = doc.locate(head)
    if (!field) return true
    if ((isDetail(field) || field.kind==='title') && nextDetail(1)) return true
    if (empty && field.kind==='item') {
      const change=listBoundary(doc,field,true)
      if (change) {commit(change);return true}
    }
    if (empty && field.heading && field.block && head===doc.starts[i]+field.value.length) {
      const next=doc.fields[i+1]
      if (next?.kind==='body' && !next.prefix && !/\\noindent\s*$/.test(doc.source.slice(field.block.to,next.from))) {
        if (!next.value || next.value.startsWith('\n')) focus(doc.starts[i+1])
        else commit({edits:[{from:next.from,to:next.from,insert:'\n\n'}],cursor:next.from})
        return true
      }
      if ((next?.heading || next?.list) && !doc.source.slice(field.block.to,next.block?.from ?? next.list?.from).trim()) {
        const pos=field.block.to
        commit({edits:[{from:pos,to:pos,insert:'\n\n'}],cursor:pos+1})
        return true
      }
    }
    if (empty && field.heading && field.block && head<doc.starts[i]+field.value.length && head>doc.starts[i]) {
      const at=head-doc.starts[i]
      const tail=editRange(field,at,field.value.length,'')
      if (!tail || tail.to!==field.to || field.marks.some(m=>m.start<at && at<m.end)) {
        actions.message('请在完整的文字或公式之间分段')
        return true
      }
      const insert='\n\n'+doc.source.slice(tail.from,tail.to)
      const pos=field.block.to
      const edits=withMetadata(doc.source,field,tail)
      const start=edits.reduce((p,e)=>p+e.insert.length-(e.to-e.from),pos)
      commit({edits:[...edits,{from:pos,to:pos,insert:insert+'\n'}],cursor:start+2})
      return true
    }
    const leaveAbstract = field.kind==='abstract' && empty && head===doc.starts[i]+field.value.length && field.value.endsWith('\n')
    const beforeHeading = (isDetail(field) || field.kind==='title') && doc.fields[i+1]?.heading
    if (isCard(field)) actions.card(field)
    else if (field.front==='keywords' || beforeHeading || leaveAbstract) {
      const j=afterFront(i)
      const next=doc.fields[j]
      if (!next) return leaveAbstract ? insertNewline(view) : true
      if (leaveAbstract) replace(head - 1, head, '', 'delete.backward')
      if (next.kind==='include') actions.card(next)
      else focus(doc.starts[j])
    }
    else if (['body','abstract'].includes(field.kind)) return insertNewline(view)
    else if (field.kind === 'item' && empty) replace(head, head, '\n', 'input', '\n\\item ')
    else {
      const next = doc.fields.findIndex((f, j) => j > i && !isCard(f))
      if (next >= 0) focus(doc.starts[next])
    }
    return true
  }
  function mark(style: 'bold' | 'italic') {
    if (view.state.readOnly) return true
    const { from, to } = view.state.selection.main
    const edit = toggleMark(doc, from, to, style)
    if (!edit) actions.reject('请选择一段普通文字', doc.locate(from).field?.from ?? 0)
    else {
      actions.boundary()
      if (actions.edit(doc.source, [edit])) sync(projectPaper(applyEdits(doc.source, [edit]), fragment, doc.library))
      actions.boundary()
    }
    view.focus()
    return true
  }
  function copy(e: ClipboardEvent) {
    const {from,to,empty}=view.state.selection.main
    if (empty || !e.clipboardData) return false
    const cut=e.type==='cut' && !view.state.readOnly
    const r=doc.range(from,to)
    const piece=requested || (!r ? selectedPiece(doc,from,to) : undefined)
    requested=undefined
    let raw:string|undefined
    if (piece) raw=doc.source.slice(piece.from,piece.to)
    else if (r && r.field.offsets[r.a]>=0 && r.field.offsets[r.b]>=0 &&
        r.field.marks.every(m=>r.a>=m.end || r.b<=m.start || r.a<=m.start && r.b>=m.end))
      raw=doc.source.slice(r.field.offsets[r.a],r.field.offsets[r.b])
    const id=crypto.randomUUID()
    const text=writeClipboard(e.clipboardData,view.contentDOM,doc,from,to,id)
    pendingMove=undefined
    copied=undefined
    if (raw) {
      const defer=piece && cut && removalIssue(doc,piece)
      copied={id,text,raw,project:actions.projectId,block:!!piece,cut:cut && !defer}
      if (defer) {
        pendingMove={piece,source:doc.source,id}
        actions.message('这里有引用，在本章正文中粘贴后一起移动')
      } else {
        try { sessionStorage.setItem(storageKey, JSON.stringify(copied)) } catch { /* same view only */ }
      }
    }
    if (piece || !r || raw && (raw!==text || raw.includes('\\'))) e.clipboardData.setData(clipboardTag,id)
    if (cut && !pendingMove) {
      if (piece) commit(revise(doc,piece))
      else if (r) {
        actions.boundary()
        replace(from,to,'','delete.cut')
        actions.boundary()
      } else actions.message('选区含有未完整选中的结构，原文已保留')
    }
    return true
  }
  const selectionTools = showTooltip.compute(['selection', 'doc', marks], state => {
    const { from, to, empty } = state.selection.main
    if (empty || state.readOnly || (!toggleMark(doc, from, to, 'bold') && !toggleMark(doc, from, to, 'italic'))) return null
    return { pos: from, end: to, above: true, create() {
      const dom = document.createElement('div')
      dom.className = 'selection-tools'
      function tool(label: string, run: () => void) {
        const button = document.createElement('button')
        button.type = 'button'
        button.textContent = label
        button.className = 'btn btn-ghost btn-sm'
        button.onmousedown = e => e.preventDefault()
        button.onclick = run
        dom.append(button)
        return button
      }
      const r = doc.range(from,to)!
      for (const style of ['bold','italic'] as const) {
        if (!toggleMark(doc, from, to, style)) continue
        const active = r.field.marks.some(m=>m.style===style && m.start<=r.a && r.b<=m.end)
        const button = tool((active ? '取消' : '') + (style === 'bold' ? '加粗' : '斜体'), () => mark(style))
        button.setAttribute('aria-pressed',String(active))
        if (style === 'italic') button.style.fontStyle = 'italic'
      }
      if (r.field.kind==='body' && !r.field.marks.some(m=>m.start<r.b && m.end>r.b)) {
        const pos=r.field.offsets[r.b], source=doc.source
        tool('脚注', () => actions.note(source,pos,pos,''))
      }
      const more = tool('', actions.agent)
      more.classList.add('selection-more')
      more.setAttribute('aria-haspopup', 'dialog')
      more.setAttribute('aria-description', '让 AI 帮我改')
      render(h(Bot, { size: 16, strokeWidth: 1.75, 'aria-hidden': true }), more)
      more.append('其他')
      return { dom, destroy: () => render(null, more) }
    } }
  })
  const view: EditorView = new EditorView({
    parent, doc: doc.text, dispatch,
    extensions: [
      access.of(editable(enabled)), marks, selectionTools, EditorView.lineWrapping,
      EditorView.decorations.of(({state})=>{
        const line=state.doc.lineAt(state.selection.main.head)
        return Decoration.set([Decoration.line({class:'editing-field'}).range(line.from)])
      }),
      // The source still has an empty field while the IME owns the marked text.
      EditorView.decorations.of(({ state }) => {
        if (!composing) return Decoration.none
        const line = state.doc.lineAt(state.selection.main.head)
        return Decoration.set([Decoration.line({ class: 'ime-active' }).range(line.from)])
      }),
      EditorView.contentAttributes.of({ 'aria-label': '论文内容', spellcheck: 'false' }),
      EditorView.domEventHandlers({
        focus: () => { actions.boundary(); point() },
        compositionstart() { composing = true; actions.composing(true) },
        compositionend(e) {
          // Wait for CodeMirror to consume the browser's final DOM mutation.
          queueMicrotask(() => finishComposition(!e.data))
        },
        click(e) {
          const inline = (e.target as HTMLElement).closest<HTMLElement>('[data-math]')
          if (inline && !view.state.readOnly && !e.shiftKey) {
            const f = doc.fields[Number(inline.closest<HTMLElement>('.paper-line')?.dataset.index)]
            if (f) editFormula(f,Number(inline.dataset.math))
            return true
          }
          const row = (e.target as HTMLElement).closest<HTMLElement>('[data-row]')
          if (row && !view.state.readOnly && !e.shiftKey) {
            const f = doc.fields[Number(row.closest<HTMLElement>('.paper-line')?.dataset.index)]
            const part = f?.equations?.[Number(row.dataset.row)]
            if (part) {
              const remove = f.equations?.length === 1
                ? removableDisplay(doc.source,f.from,f.to,part) : undefined
              actions.formula({...part,source:doc.source,existing:'display',remove})
            }
            return true
          }
          const action = (e.target as HTMLElement).closest<HTMLElement>('.adjust-heading,.object-menu,.replace-image,[data-link],[data-note]')
          if (action && !view.state.readOnly && !e.shiftKey) {
            const index = Number(action.closest<HTMLElement>('.paper-line')?.dataset.index)
            const f = doc.fields[index]
            if (action.matches('.replace-image')) {
              if (f.picture) actions.replaceImage(f.picture)
            } else if (action.matches('.adjust-heading,.object-menu')) {
              actions.menu(f,action)
            } else if (view.state.selection.main.empty) {
              const token = f.atoms.find(t=>t.start === Number(action.dataset.note ?? action.dataset.link))
              if (token?.note!==undefined) actions.note(doc.source,f.offsets[token.start],f.offsets[token.end],token.note)
              if (token?.link) {
                const to = f.offsets[token.end]-1
                actions.target({source:doc.source,link:token.link,from:to-token.link.key.length,to})
              }
            }
            return true
          }
          const target = e.target as HTMLElement
          const line = target.closest<HTMLElement>('.paper-line')
          const card = line && doc.fields[Number(line.dataset.index)]
          if (card && isCard(card) && !e.shiftKey) {
            const direct=target.closest<HTMLElement>('[data-entry]')?.dataset.entry
            if (direct) actions.target({source:doc.source,direct})
            else actions.card(card,target.closest<HTMLElement>('[data-cell]')?.dataset.cell)
            return true
          }
          const hit = (e.target as HTMLElement).closest<HTMLElement>('[data-ref]')?.dataset
          if (e.shiftKey || !view.state.selection.main.empty) return false
          if (!hit?.ref) {
            if ((e.target as HTMLElement).closest('.cm-line.body,.cm-line.abstract,.cm-line.item,.cm-line.heading,.cm-line[data-fill],.cm-line.meta[data-caption]') &&
                !(e.target as HTMLElement).closest('[data-math]')) actions.follow()
            return false
          }
          actions.sources(hit.ref, Number(hit.from))
          return true
        },
        mousedown(e) {
          const target = e.target as HTMLElement
          const el = target.closest<HTMLElement>('.paper-line')
          const f = el && doc.fields[Number(el.dataset.index)]
          if (!f || e.button !== 0 || e.shiftKey) return false
          if (target.closest('.adjust-heading,.object-menu,.replace-image')) return true
          if (target.closest('[data-math]') && !view.state.readOnly) return true
          if (!isCard(f)) return false
          if (f.equations && !view.state.readOnly) return !!target.closest('[data-row]')
          return true
        },
        copy, cut: copy,
        // CodeMirror's default drop path serialises just the displayed text,
        // including widget placeholders, then deletes the original selection.
        dragstart(e) {
          const {from,to}=view.state.selection.main
          if (from===to) return false
          const r=doc.range(from,to)
          if (!r || [...r.field.atoms,...r.field.marks].some(t=>r.a<t.end && t.start<r.b)) {
            e.preventDefault()
            return true
          }
          return false
        },
        paste(e) {
          const clip = e.clipboardData
          if (!clip) return false
          const text = clip.getData('text/plain').replace(/\r\n?/g, '\n')
          const { from, to } = view.state.selection.main
          if (clip.files[0] && !text) actions.file(clip.files[0])
          else if (text) {
            const field = doc.locate(from).field
            if (!field) return true
            const id = clip.getData(clipboardTag) || clip.getData('text/html').match(/data-matchtex="([a-f0-9-]{36})"/)?.[1]
            const saved = id && recall(id)
            const compatible = ['body','abstract','item'].includes(field.kind) &&
              (!text.includes('\n') || field.kind !== 'item')
            if (!id && text.includes('\t') && text.trim().includes('\n')) {
              if (field.kind!=='body' || from!==to) {
                actions.message('把光标放到正文空行，再粘贴表格')
                return true
              }
              const rows=sheetData(text,clip.getData('text/html'))
              if (rows) actions.sheet(rows)
              else actions.message('表格含合并单元格或复杂内容，请分开粘贴。')
              return true
            }
            const formula = compatible && !id && unwrapMath(text)
            if (formula) openFormula(formula)
            else if (saved && saved.text===text && saved.block) {
              const move=pendingMove?.id===id ? pendingMove : undefined
              if (move && move.source!==doc.source) {
                actions.message('剪切后原稿已变，请重新选择要移动的内容')
                return true
              }
              const keys=labels(saved.raw)
              const existing=new Set([...labels(doc.source), ...doc.library.targets.map(t=>t.key)])
              const free=saved.cut && !keys.some(k=>existing.has(k))
              const raw=move || free ? saved.raw : duplicate(saved.raw,crypto.randomUUID().slice(0,8))
              if (commit(pastePiece(doc,from,to,raw,move?.piece))) {
                pendingMove=undefined
                saved.cut=false
                copied=saved
              }
            } else if (saved && saved.text === text && (compatible || !saved.raw.includes('\n') && !!doc.range(from,to))) {
              replace(from, to, text, 'input.paste', labels(saved.raw).length ? duplicate(saved.raw,crypto.randomUUID().slice(0,8)) : saved.raw)
            } else if (id) {
              actions.message('这里无法完整粘贴，请在原论文的正文中粘贴')
            } else {
              const {raw,error,notice} = manuscriptPaste(clip.getData('text/html'), text, doc.source)
              if (error || (raw?.includes('\n') && !['body','abstract'].includes(field.kind))) actions.reject(error || '请在正文中粘贴带格式的内容。', field.from)
              else {
                replace(from, to, text, 'input.paste', raw)
                if (notice) actions.message(notice)
              }
            }
          }
          return true
        },
      }),
      keymap.of([
        { key: 'Alt-=', run: () => { openFormula(); return true } },
        { key: 'Mod-a', run: selectField },
        { key: 'Mod-z', run: () => { actions.undo(false); return true }, shift: () => { actions.undo(true); return true } },
        { key: 'Mod-y', run: () => { actions.undo(true); return true } },
        { key: 'Mod-b', run: () => mark('bold') }, { key: 'Mod-i', run: () => mark('italic') },
        { key: 'Backspace', run: () => boundary(true) },
        { key: 'Delete', run: () => boundary(false) },
        { key: 'Tab', run: () => nextDetail(1,true), shift: () => nextDetail(-1) },
        { key: 'Enter', run: enter, shift: enter }, ...defaultKeymap,
      ]),
    ],
  })
  return {
    focus, resume: () => view.focus(), openFormula, blockAction, destroy: () => view.destroy(),
    setAccess(yes:boolean) {
      enabled=yes
      view.dispatch({effects:[access.reconfigure(editable(yes)),refreshed.of(doc)]})
    },
    update(next: Paper) {
      if (composing) deferred = next
      else sync(next)
    },
    headingSpan() {
      const {from,to}=view.state.selection.main
      return headingSpan(doc,from,to)
    },
    selection: () => doc.locate(view.state.selection.main.to),
  }
}
