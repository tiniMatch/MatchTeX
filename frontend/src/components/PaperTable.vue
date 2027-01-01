<template>
  <div class="modal-backdrop" @click.self="close">
    <form class="modal-panel modal-lg" :class="{wide}" role="dialog" aria-label="表格" :data-unsaved="dirty" v-dialog-focus="close"
      @keydown.capture="key" @submit.prevent="save">
      <header class="modal-header">
        <h2 class="modal-title">{{ rows ? '编辑表格' : '插入表格' }}</h2>
        <button type="button" class="btn btn-ghost btn-icon" aria-label="关闭" @click="close"><X :size="17" /></button>
      </header>
      <div class="modal-body">
        <div v-if="!rows || titleField" ref="captionHost" class="field-input caption" aria-label="表题"
          :tabindex="inCaption ? -1 : 0" v-preview="captionCell" @focus.self="focus(-1,0,false)"
          @mousedown="pick($event,-1,0)" @click="click($event,-1,0)"></div>
        <div class="tools">
          <button type="button" class="btn btn-ghost btn-sm" aria-label="撤销" data-tip="撤销" :disabled="!past.length" @click="undo(false)"><Undo2 :size="15" /></button>
          <button type="button" class="btn btn-ghost btn-sm" aria-label="重做" data-tip="重做" :disabled="!future.length" @click="undo(true)"><Redo2 :size="15" /></button>
          <button type="button" class="btn btn-ghost btn-sm" :disabled="selectedCell?.numeric" @mousedown.prevent @click="insertFormula"><Sigma :size="15" />公式</button>
          <fieldset v-if="rowEdit || resize" :disabled="inCaption">
            <i></i>
            <button type="button" class="btn btn-ghost btn-sm" @click="structure('row',1)"><Rows3 :size="15" />下方插行</button>
            <button v-if="resize" type="button" class="btn btn-ghost btn-sm" @click="structure('col',1)"><Columns3 :size="15" />右侧插列</button>
            <button type="button" class="btn btn-ghost btn-sm" :disabled="grid.length<=2 || !resize && !selected?.[0]" @click="structure('row',-1)">删除行</button>
            <button v-if="resize" type="button" class="btn btn-ghost btn-sm" :disabled="grid[0].length<=2" @click="structure('col',-1)">删除列</button>
          </fieldset>
          <button v-if="convert && !dirty" type="button" class="btn btn-ghost btn-sm" @click="paginate">改为跨页表格</button>
          <span v-if="!rows && !dirty">可粘贴 Excel 表格</span>
        </div>
        <div ref="sheet" class="sheet" :style="{'--first-column':widths[0]+'px'}">
          <table :style="{minWidth:Math.max(widths.length*88,Math.round(width*0.82))+'px'}">
            <colgroup><col v-for="(size,k) in widths" :key="k" :style="{width:100*size/width+'%'}"></colgroup>
            <tbody>
              <tr v-for="(row,i) in grid" :key="i">
                <td v-for="(c,j) in row" :key="j" :data-cell="i+':'+j" v-show="!c.covered" :colspan="c.colspan" :rowspan="c.rowspan"
                  :class="{selected:selected?.[0]===i && selected?.[1]===j}" @mousedown="pick($event,i,j)" @click="click($event,i,j)">
                  <div v-preview="c" class="surface" :class="c.style"></div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <p v-if="hint" role="alert">{{ hint }}</p>
      </div>
      <footer class="modal-footer">
        <span v-if="!resize" class="structure-hint">{{ rowEdit ? '增删列' : '增删行列' }}、合并单元格，可交给 AI 处理</span>
        <button v-if="rows && !dirty" type="button" class="btn btn-ghost" @click="emit('source')">查看源码</button>
        <button type="button" class="btn btn-secondary" @click="close">{{ discard && dirty ? '放弃修改' : '取消' }}</button>
        <button class="btn btn-primary" :disabled="!dirty">{{ rows ? '保存修改' : '插入' }}</button>
      </footer>
    </form>
    <Transition name="fade">
      <PaperFormula v-if="formula" :point="formula" @close="formula=undefined" @save="setFormula" @remove="setFormula()" />
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onBeforeUnmount, ref, shallowRef, watch, type Directive } from 'vue'
import { X, Undo2, Redo2, Sigma, Rows3, Columns3 } from 'lucide-vue-next'
import PaperFormula from './PaperFormula.vue'
import { releaseMath } from '../editor/formula'
import { editCell, paintCell, type CellFormula } from '../editor/cellView'
import { tableEdits, tableSource, tablePreamble, pagedReplacement, pasteCells, resizableGrid, resizableRows, emptyCell, validCell, cellField, type Cell, type Grid } from '../editor/table'
import { escapeText, type Field, type SourceEdit } from '../editor/writing'
import type { Library } from '../editor/references'

const props=defineProps<{draft?:{grid:Grid;caption:string;inline?:boolean};source:string; position:number; titleField?:Field; rows?:Grid; pasted?:string[][]; cell?:string; library:Library; edit:(s:string,edits:SourceEdit[],paged?:{caption:boolean})=>boolean}>()
const emit=defineEmits<{close:[];source:[];draft:[draft?:{grid:Grid;caption:string;inline?:boolean}]}>()
const sheet=ref<HTMLElement>()
const captionHost=ref<HTMLElement>()
const originalCaption=props.titleField ? props.source.slice(props.titleField.from,props.titleField.to) : ''
const caption=ref(props.draft ? (props.draft.inline ? props.draft.caption : escapeText(props.draft.caption)) : originalCaption)
const captionCell=computed(()=>emptyCell(caption.value))
const hint=ref('')
const discard=ref(false)
const formula=shallowRef<CellFormula>()
const emptyRow=(n:number)=>Array.from({length:n},()=>emptyCell())
const resize=props.rows ? resizableGrid(props.source,props.rows) : true
const paged=!!tablePreamble(props.source)
const convert=props.rows && resize && paged && pagedReplacement(props.source,props.position,props.rows)
function paginate() {
  if (!convert || dirty.value) return
  if (props.edit(props.source,[convert],{caption:convert.insert.startsWith('\\begin{longtable}')})) emit('close')
}
const rowEdit=props.rows && !resize && resizableRows(props.source,props.rows)
const initial=props.rows || [emptyRow(3),emptyRow(3),emptyRow(3)]
const grid=shallowRef(props.draft?.grid || initial)
type Point=[number,number]
const selected=ref<Point>()
// The caption shares the sheet's active editor, clipboard and undo history.
const inCaption=computed(()=>selected.value?.[0]===-1)
const selectedCell=computed(()=>inCaption.value ? captionCell.value : selected.value && grid.value[selected.value[0]]?.[selected.value[1]])
const resized=computed(()=>grid.value.length!==initial.length || grid.value[0].length!==initial[0].length ||
  grid.value.some((row,i)=>row.some((c,j)=>c.from!==initial[i][j].from)))
const dirty=computed(()=>caption.value!==originalCaption || resized.value ||
  grid.value.some(row=>row.some(c=>c.raw!==c.original)))
let draftTimer=0
function stash() {
  emit('draft',dirty.value ? {grid:grid.value,caption:caption.value,inline:true}:undefined)
}
watch([grid,caption],()=>{
  discard.value=false
  hint.value=''
  clearTimeout(draftTimer)
  draftTimer=window.setTimeout(stash,250)
})
function close() {
  if (!dirty.value || discard.value) return emit('close')
  discard.value=true
  hint.value='表格还没保存。可继续编辑，或选择放弃修改。'
}

// Measure the initial values once. Typing must never shift neighbouring columns.
function columnWidths(rows:Grid) {
  const widths=Array<number>(rows[0].reduce((n,c)=>n+(c.colspan||1),0)).fill(96)
  for (const row of rows) {
    let j=0
    for (const c of row) {
      const f=cellField(c)
      if (f && !c.colspan) {
        const math=f.atoms.map(t=>t.formula?.replace(/\\[a-zA-Z]+/g,'x').replace(/[{}_^]/g,'').length || 0)
        const chars=Math.max(...math,...f.value.split('\n').map(s=>s.replace(/\ufffc/g,'xxxxxx').replace(/[^\x00-\xff]/g,'xx').length))
        widths[j]=Math.min(310,Math.max(widths[j],chars*7.5+26))
      }
      j+=c.colspan||1
    }
  }
  return widths
}
const widths=shallowRef(columnWidths(grid.value))
const width=computed(()=>widths.value.reduce((n,x)=>n+x,0))
const wide=computed(()=>width.value>670 || widths.value.length>5)
const library=props.library
const clipboard={}
let host:HTMLElement|undefined
let editor:ReturnType<typeof editCell>
const vPreview:Directive<HTMLElement,Cell>={
  mounted(el,{value}){paintCell(el,value,library)},
  beforeUnmount:releaseMath,
  updated(el,{value,oldValue}){if(el!==host && value!==oldValue) paintCell(el,value,library)},
}
function release() {
  editor?.view.destroy()
  if (host && selectedCell.value) paintCell(host,selectedCell.value,library)
  host=undefined
  editor=undefined
  selected.value=undefined
}
onBeforeUnmount(()=>{
  if (dirty.value) stash()
  clearTimeout(draftTimer)
  window.removeEventListener('pagehide',stash)
  editor?.view.destroy()
})

function focus(i:number,j:number,select=true) {
  const el=i===-1 ? captionHost.value : sheet.value?.querySelector<HTMLElement>('[data-cell="'+i+':'+j+'"] .surface')
  const c=i===-1 ? captionCell.value : grid.value[i]?.[j]
  if (!el || !c || c.covered) return
  if (el!==host) {
    release()
    host=el
    selected.value=[i,j]
    editor=editCell(el,c,library,i===-1 ? '表题' : '第 '+(i+1)+' 行第 '+(j+1)+' 列',{
      source:props.source,clipboard,
      change(raw,typing,selection) {
        if (i===-1) {
          record(grid.value,typing,selection)
          caption.value=raw
          return
        }
        const next=grid.value.slice()
        next[i]=next[i].slice()
        next[i][j]={...next[i][j],raw}
        record(next,typing,selection)
      },
      paste:data=>i===-1 ? hint.value='请在单元格中粘贴表格' : paste(data,i,j),
      formula:point=>{formula.value=point},
      error:text=>{hint.value=text},
    })
  }
  if (!editor) return
  const {view}=editor
  view.focus()
  if (select) {
    view.dispatch({selection:{anchor:0,head:view.state.doc.length}})
  }
  el.scrollIntoView({block:'nearest',inline:'nearest'})
  return view
}
onMounted(()=>{
  window.addEventListener('pagehide',stash)
  const [i,j]=props.cell?.split(':').map(Number) || [0,0]
  const f=cellField(grid.value[i][j],library)
  focus(i,j,!f?.atoms.length)
  if (!props.draft && props.pasted) paste(props.pasted,0,0)
})
function symbol(e:MouseEvent) {
  return (e.target as Element).closest<HTMLElement>('[data-math]')?.dataset.math
}
function pick(e:MouseEvent,i:number,j:number) {
  if (e.button!==0 || (e.target as Element).closest('.cm-content')) return
  e.preventDefault()
  if (symbol(e)!==undefined) return
  const view=focus(i,j,false)
  // Put the caret where the user pressed, including the first drag across text.
  view?.contentDOM.dispatchEvent(new MouseEvent('mousedown',e))
}
function click(e:MouseEvent,i:number,j:number) {
  const pos=symbol(e)
  if (pos!==undefined) {
    focus(i,j,false)
    editor?.formula(+pos)
  } else if (!(e.target as Element).closest('.cm-editor') && !editor?.view.hasFocus) focus(i,j,false)
}
function insertFormula() {
  editor?.view.focus()
  editor?.formula()
}
function setFormula(tex?:string) {
  if (formula.value?.apply(tex?.trim().replace(/\s*\n\s*/g,' '))) formula.value=undefined
}

type Snapshot={grid:Grid;caption:string;point:Point;widths:number[];selection?:{anchor:number;head:number}}
const past=shallowRef<Snapshot[]>([]),future=shallowRef<Snapshot[]>([])
let group:Point|undefined, lastTyping=0
function snapshot(selection?:Snapshot['selection']):Snapshot {
  const at=selection ?? editor?.view.state.selection.main
  return {grid:grid.value,caption:caption.value,point:selected.value || [0,0],widths:widths.value,selection:at && {anchor:at.anchor,head:at.head}}
}
function record(next:Grid,typing=false,selection?:Snapshot['selection']) {
  const now=Date.now()
  if (!typing || !group || group!==selected.value || now-lastTyping>650)
    past.value=[...past.value.slice(-79),snapshot(selection)]
  group=typing ? selected.value : undefined
  lastTyping=now
  future.value=[]
  grid.value=next
}
function restore(state:Snapshot) {
  release()
  caption.value=state.caption
  grid.value=state.grid
  widths.value=state.widths
  group=undefined
  void nextTick(()=>{
    const view=focus(...state.point,!state.selection)
    if (state.selection) view?.dispatch({selection:state.selection})
  })
}
function undo(redo:boolean) {
  const [from,to]=redo ? [future,past] : [past,future]
  const prior=from.value.at(-1)
  if (!prior) return
  to.value=[...to.value,snapshot()]
  from.value=from.value.slice(0,-1)
  restore(prior)
}
function structure(axis:'row'|'col',count:1|-1) {
  const [i,j]=selected.value || [0,0]
  const next=grid.value.slice()
  const row=axis==='row'
  const at=(row ? i : j)+(count===1 ? 1 : 0)
  if (row) next.splice(at,count===1?0:1,...(count===1?[emptyRow(next[0].length)]:[]))
  else next.forEach((r,k)=>{
    next[k]=r.slice()
    next[k].splice(at,count===1?0:1,...(count===1?[emptyCell()]:[]))
  })
  const point:Point=[Math.min(row?at:i,next.length-1),Math.min(row?j:at,next[0].length-1)]
  changeGrid(next,point)
}
function changeGrid(next:Grid,point:Point) {
  past.value=[...past.value.slice(-79),snapshot()]
  future.value=[]
  restore({grid:next,caption:caption.value,point,widths:columnWidths(next)})
}
function key(e:KeyboardEvent) {
  if (e.isComposing || e.keyCode===229) return
  if (e.key==='Escape') {e.preventDefault();close();return}
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase()==='s') {
    e.preventDefault()
    if (dirty.value) save()
    return
  }
  if ((e.metaKey || e.ctrlKey) && !e.altKey && ['z','y'].includes(e.key.toLowerCase())) {
    e.preventDefault()
    undo(e.shiftKey || e.key.toLowerCase()==='y')
    return
  }
  if (!selected.value || !editor?.view.hasFocus || e.metaKey || e.ctrlKey || e.altKey) return
  const [i,j]=selected.value
  const rows=grid.value
  if (inCaption.value) {
    if (e.key==='Enter' || e.key==='Tab' && !e.shiftKey) {e.preventDefault();focus(0,0)}
    return
  }
  const step=e.shiftKey?-1:1
  if (e.key==='Tab') {
    let y=i,x=j
    do {
      x+=step
      if (x>=rows[y].length || x<0) {
        y+=step
        if (!rows[y]) return
        x=step===1 ? 0 : rows[y].length-1
      }
    } while (rows[y][x].covered)
    e.preventDefault()
    focus(y,x)
  } else if (e.key==='Enter' || !e.shiftKey && (e.key==='ArrowDown' || e.key==='ArrowUp')) {
    const {view}=editor
    const up=e.key==='ArrowUp'
    if (e.key!=='Enter') {
      const cursor=view.state.selection.main
      if (cursor.empty && view.moveVertically(cursor,!up).head!==cursor.head) return
    }
    e.preventDefault()
    const dy=up || e.shiftKey ? -1 : 1
    // Header merges are visual columns, not array indices.
    const col=rows[i].slice(0,j).reduce((sum,c)=>sum+(c.colspan || 1),0)
    for (let y=i+dy;rows[y];y+=dy) {
      let end=0
      const x=rows[y].findIndex(c=>(end+=c.colspan || 1)>col)
      if (x>=0 && !rows[y][x].covered) {focus(y,x);return}
    }
  }
}
function paste(data:string[][],i:number,j:number) {
  const blank=!props.rows && !i && !j && data.length>=2 && data[0].length>=2 && grid.value.every(r=>r.every(c=>!c.raw))
  const next=blank ? data.map(r=>emptyRow(r.length)) : grid.value.map(r=>r.map(c=>({...c})))
  if (resize) {
    const cols=Math.max(next[0].length,j+data[0].length)
    for (const row of next) row.push(...emptyRow(cols-row.length))
    while (next.length<i+data.length) next.push(emptyRow(cols))
  }
  let notice=""
  if (!pasteCells(next,i,j,data,message=>notice=message)) {
    hint.value='粘贴范围超出表格或包含合并单元格、公式等内容。原数据已保留。'
    return
  }
  changeGrid(next,[i,j])
  hint.value=notice
}
function save() {
  const {rows,position:from,source}=props
  for (const [i,row] of grid.value.entries()) {
    const j=row.findIndex(c=>!validCell(c))
    if (j>=0) {focus(i,j);hint.value='请保留原来的数字格式，单位会自动保留。';return}
  }
  const data=grid.value
  let edits:SourceEdit[]
  const title=props.titleField
  const change=title && caption.value!==originalCaption ?
    {from:title.from,to:title.to,insert:caption.value} : undefined
  if (!rows) {
    const insert=tableSource(data,captionCell.value,crypto.getRandomValues(new Uint32Array(1))[0].toString(36),paged,source)
    if (!insert || !data.some(row=>row.some(c=>c.raw.trim()))) {hint.value='请填写表格内容。';return}
    if (props.edit(source,[{from,to:from,insert}],paged ? {caption:!!caption.value.trim()} : undefined)) emit('close')
    return
  } else if (rows[0][0].repeat && typeof resize==='function') {
    edits=[resize(data,change)]
  } else {
    if (resized.value && typeof resize==='function') edits=[resize(data)]
    else if (resized.value && rowEdit) edits=rowEdit(data)
    else edits=tableEdits(data)
    if (change) {
      edits.push(change)
      edits.sort((a,b)=>a.from-b.from)
    }
  }
  if (edits.length && props.edit(source,edits)) emit('close')
}
</script>

<style scoped>
.modal-panel.wide {width:min(1120px,96vw);max-width:96vw}
.modal-body {display:flex;flex-direction:column;gap:10px}
.modal-footer {flex-wrap:wrap}
.structure-hint {margin-right:auto;font-size:12px;color:var(--text-tertiary)}
@media (max-width:560px) {
  .structure-hint {flex-basis:100%}
}
.field-input {font:14px var(--font-sans);flex-shrink:0}
.sheet {overflow:auto;overscroll-behavior:contain;max-height:58vh;scroll-padding:50px 0 0}
.tools {display:flex;flex-wrap:wrap;gap:2px;align-items:center}
.tools i {height:14px;border-left:1px solid var(--border-strong);margin-inline:4px}
.tools span {margin-left:auto;font-size:12px;color:var(--text-secondary)}
table {border-spacing:0;table-layout:fixed;width:100%;font-size:14px;line-height:1.65;color:var(--text-primary);border-block:1.5px solid var(--text-primary)}
td {padding:0;vertical-align:middle;cursor:text;border-right:1px solid var(--border-hairline);border-bottom:1px solid var(--border-hairline);background:var(--bg-elevated)}
td:first-child {border-left:1px solid var(--border-hairline)}
tr:first-child td {position:sticky;top:0;z-index:2;font-weight:600;border-bottom-color:var(--text-secondary)}
@media (min-width:760px) {
  .sheet:has(col:nth-child(6)) {scroll-padding-left:var(--first-column)}
  .sheet:has(col:nth-child(6)) tr td:first-child:not([colspan]) {position:sticky;left:0;z-index:1}
  .sheet:has(col:nth-child(6)) tr:first-child td:first-child:not([colspan]) {z-index:3}
}
td[colspan] {text-align:center}
td:hover {background:var(--bg-subtle)}
td.selected {box-shadow:inset 0 0 0 1.5px var(--brand-text);background:linear-gradient(var(--brand-soft),var(--brand-soft)),var(--bg-elevated)}
.surface {padding:9px 10px;white-space:pre-wrap;overflow-wrap:anywhere;min-height:41px}
.modal-body :deep(.cm-editor) {outline:0}
.modal-body :deep(.cm-scroller), .modal-body :deep(.cm-content) {font:inherit;line-height:inherit;color:inherit;overflow:visible;padding:0}
.modal-body :deep(.cm-content) {min-width:0;caret-color:var(--brand-text);min-height:1.65em}
.modal-body :deep(.cm-line) {padding:0}
.modal-body :deep(.math-inline) {display:inline-block;max-width:100%;font-size:1.05em;line-height:1.3;vertical-align:middle;cursor:pointer;border-radius:3px;color:var(--brand-text)}
.modal-body :deep(.math-inline:hover) {background:var(--brand-soft);box-shadow:0 0 0 2px var(--brand-soft)}
.modal-body :deep(.math-inline > .katex) {display:inline-block;white-space:nowrap}
.modal-body :deep(.symbol) {color:var(--text-secondary)}
.modal-body :deep(.bold) {font-weight:600}
.modal-body :deep(.italic) {font-style:italic}
.modal-body :deep(.mono) {font-family:var(--font-mono)}
.modal-body :deep(.sup) {vertical-align:super;font-size:.8em}
.modal-body :deep(.sub) {vertical-align:sub;font-size:.8em}
.modal-body :deep(.strike) {text-decoration:line-through}
p {font-size:13px;color:var(--text-secondary);margin:0}
.tools fieldset {display:contents}
.caption {height:auto;min-height:38px;cursor:text;line-height:1.6;white-space:pre-wrap}
.caption:empty::before {content:'表题（可选）';color:var(--text-tertiary)}
.caption:focus-within {border-color:var(--brand-text)}
</style>
