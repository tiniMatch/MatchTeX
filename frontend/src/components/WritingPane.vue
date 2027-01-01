<template>
  <div ref="root" class="paper-scroll" @scroll.capture="placeMenu">
    <input ref="picture" type="file" hidden accept="image/png,image/jpeg" @change="chooseImage" />
    <Teleport to="body">
      <Transition name="fade">
        <div v-if="preview" class="modal-backdrop" @click.self="closeImage">
          <section class="modal-panel image-preview" role="dialog" aria-modal="true" aria-label="查看插图" v-dialog-focus="closeImage">
            <header class="modal-header">
              <button class="btn btn-icon btn-ghost" aria-label="关闭" @click="closeImage"><X :size="18"/></button>
            </header>
            <div :ref="renderImage" class="image-frame" role="img" aria-label="插图"></div>
          </section>
        </div>
      </Transition>
    </Teleport>
    <div class="paper">
      <div v-if="!fields.length" class="empty">
        <p>这个文件使用自定义排版，当前没有识别到可编辑的段落。</p>
        <button v-if="editable" class="btn btn-tinted btn-sm" @click="emit('agent', false)">让 AI 帮我改</button>
        <button class="btn btn-secondary btn-sm" @click="emit('source', 0)">查看源码</button>
      </div>
      <div ref="mount" v-show="fields.length" class="manuscript" />
    </div>

    <Teleport to="body">
    <Transition name="bs-pop">
    <div v-if="menuField" ref="menu" class="heading-menu bs-menu" role="menu" :aria-label="adjusting || paragraph ? '段落样式' : menuField?.label + '操作'"
      @keydown.esc.stop.prevent="closeMenu(true)" @keydown.tab="closeMenu(true)" @keydown.down.prevent="moveOption(1)" @keydown.up.prevent="moveOption(-1)">
      <button v-if="captionChange" class="bs-option" role="menuitem" @click="changeCaption">{{ captionChange.label }}</button>
      <template v-if="adjusting || paragraph">
        <button class="bs-option" role="menuitemradio" :aria-checked="!!paragraph" @click="paragraph ? resume() : blockAction('body')">
          正文<Check v-if="paragraph" :size="15" />
        </button>
        <button v-for="o in menuLevels" :key="o.value" class="bs-option" role="menuitemradio"
          :aria-checked="adjusting?.command === o.value"
          :aria-description="o.reason || undefined"
          @click="adjust(o.value,adjusting?.numbered ?? true)">
          {{ o.label }}
          <Check v-if="adjusting?.command === o.value" :size="15" />
          <small v-if="o.reason" aria-hidden="true">{{ o.reason }}</small>
        </button>
        <div class="menu-divider" role="separator"></div>
        <button v-if="adjusting" class="bs-option numbering" role="menuitemcheckbox" :aria-checked="adjusting.numbered" :disabled="!!(adjusting.numbered && adjusting.label)"
          @click="adjust(adjusting.command,!adjusting.numbered)">
          <span>自动编号<small v-if="toggleReason">{{ toggleReason }}</small></span>
          <span class="numbering-switch" aria-hidden="true"></span>
        </button>
      </template>
      <template v-if="movable">
        <div v-if="adjusting || captionChange" class="menu-divider" role="separator"></div>
        <div v-if="movable.up || movable.down" class="menu-move">
          <button class="bs-option" :disabled="!movable.up" role="menuitem" @click="blockAction('up')"><ArrowUp :size="14"/>上移{{ adjusting ? '整节' : '' }}</button>
          <button class="bs-option" :disabled="!movable.down" role="menuitem" @click="blockAction('down')"><ArrowDown :size="14"/>下移{{ adjusting ? '整节' : '' }}</button>
        </div>
        <button class="bs-option" role="menuitem" @click="blockAction('copy')">复制{{ blockName }}</button>
        <button class="bs-option" role="menuitem" @click="blockAction('cut')">剪切{{ blockName }}</button>
        <button class="bs-option remove" role="menuitem" @click="blockAction('delete')">删除{{ blockName }}</button>
      </template>
      <template v-if="!adjusting && !paragraph">
        <button class="bs-option" role="menuitem" @click="handoff">复制位置给 AI</button>
        <button class="bs-option" role="menuitem" @click="editSource">查看对应源码</button>
      </template>
    </div>
    </Transition>
    </Teleport>
    <Transition name="fade">
    <PaperFormula v-if="formulaAt" :point="formulaAt" @close="formulaAt = undefined" @save="saveFormula" @remove="removeFormula" />
    </Transition>
    <Transition name="fade">
      <PaperTable v-if="tableAt" :draft="restoredTable" @draft="keepTable" :pasted="tableAt.pasted" :library="{...library,refs:projection.refs,targets:projection.targets}" :rows="tableAt.rows" :title-field="tableAt.title" :cell="tableAt.cell" :source="base" :position="tableAt.pos" :edit="saveTable"
        @close="clearTable" @source="emit('source', tableAt.pos); clearTable()" />
    </Transition>
    <Transition name="fade">
      <div v-if="note" class="modal-backdrop" @click.self="closeNote">
        <form class="modal-panel sections" role="dialog" aria-label="脚注" :data-unsaved="note.text!==note.before" v-dialog-focus="closeNote" @submit.prevent="saveNote(false)">
          <header class="modal-header">
            <h2 class="modal-title">脚注</h2>
            <button type="button" class="btn btn-ghost btn-icon" aria-label="关闭" @click="closeNote"><X :size="17" /></button>
          </header>
          <div class="modal-body">
            <textarea data-initial-focus class="field-input" v-model="note.text" rows="4" aria-label="脚注内容" @paste="pastePlainField" @input="note.discard=false" />
            <p class="notice" v-if="note.discard" role="alert">脚注尚未保存，再次取消将放弃修改。</p>
          </div>
          <footer class="modal-footer">
            <button type="button" class="btn btn-ghost" v-if="note.from!==note.to" @click="saveNote(true)">删除脚注</button>
            <button type="button" class="btn btn-secondary" @click="closeNote">取消</button>
            <button class="btn btn-primary" :disabled="!note.text.trim() || note.text===note.before">确定</button>
          </footer>
        </form>
      </div>
    </Transition>
    <Transition name="fade">
      <div v-if="sectionAt" class="modal-backdrop" @click.self="closeSection">
        <form class="modal-panel sections" role="dialog" aria-label="章节" :data-unsaved="!!sectionAt.title.trim()" v-dialog-focus="closeSection" @submit.prevent="createSection">
          <header class="modal-header">
            <h2 class="modal-title">{{ sectionAt.append ? '添加章节' : '在这里插入标题' }}</h2>
            <button type="button" class="btn btn-ghost btn-icon" aria-label="关闭" @click="closeSection"><X :size="17" /></button>
          </header>
          <div class="modal-body">
            <input data-initial-focus v-model="sectionAt.title" aria-label="章节标题" @paste="pastePlainField" placeholder="例如 研究方法" class="field-input" required @input="discardSection=false" />
            <p v-if="discardSection" class="notice" role="alert">标题尚未添加，再次取消将放弃修改。</p>
            <BaseSelect v-if="levelChoices.length>1" class="level" aria-label="标题层级" v-model="sectionAt.level" :options="levelChoices" />
          </div>
          <footer class="modal-footer">
            <button type="button" class="btn btn-secondary" @click="closeSection">取消</button>
            <button class="btn btn-primary" :disabled="!sectionAt.title.trim()">添加</button>
          </footer>
        </form>
      </div>
    </Transition>
    <Transition name="fade">
      <PaperReferences v-if="picker" :point="picker" :fields="fields" :editable="editable" :library="library"
        :notes="referenceNotes" :edit="edit" @close="picker = undefined" @boundary="emit('boundary')"
        @jump="pos => nextTick(() => jump(pos))" />
    </Transition>
  </div>
</template>

<script setup lang="ts">
import BaseSelect from './BaseSelect.vue'
import { computed, nextTick, onMounted, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { levels, levelNames, levelOptions, sectionBreak } from '../editor/structure'
import { ArrowUp, ArrowDown, Check, X } from 'lucide-vue-next'
import { pastePlainField } from '../editor/paste'
import PaperFormula from './PaperFormula.vue'
import { mathEdit, type FormulaPoint, type Placement } from '../editor/math'
import PaperReferences from './PaperReferences.vue'
import { texLibrary, type Library, type CitationPoint } from '../editor/references'
import { paperView } from '../editor/paperView'
import { asHeading, captionEdit, sectionOrObject, swapNeighbor } from '../editor/blocks'
import { projectPaper, isCard, followField, followInline } from '../editor/paper'
import { escapeText, type Field, type SourceEdit } from '../editor/writing'
import { useToast } from '../composables/useToast'
import { cellField, readTable, relocateTable, tablePreamble, type Grid } from '../editor/table'
import PaperTable from './PaperTable.vue'

const props = defineProps<{
  userId:number
  filePath: string
  source: string
  fragment: boolean
  editable: boolean
  library: Library
  referenceNotes?: string[]
  projectId: string
  edit: (expected: string, changes: SourceEdit[]) => boolean
}>()
const emit = defineEmits<{
  follow: []
  agent: [fromSelection: boolean]
  handoff: [location: string]
  locate: [position: number]
  source: [position: number]
  include: [path: string]
  image: [file: File, insert: (snippet: string, path: string) => boolean]
  boundary: []
  cursor: [position: number]
  undo: [redo: boolean]
}>()
const toast = useToast()
const root = ref<HTMLElement>()
const picture = ref<HTMLInputElement>()
const preview = shallowRef<HTMLCanvasElement>()
function openImage(field: Field) {
  // Use the decoded original or the rendered PDF page, leaving CodeMirror's widget in place.
  const row = mount.value?.querySelector(`[data-picture][data-index="${fields.value.indexOf(field)}"]`)
  const source = row?.querySelector<HTMLImageElement|HTMLCanvasElement>('.paper-picture')
  if (!source || (source instanceof HTMLImageElement && !source.complete)) return
  const width = source instanceof HTMLImageElement ? source.naturalWidth : source.width
  const height = source instanceof HTMLImageElement ? source.naturalHeight : source.height
  if (!width || !height) return
  const scale = Math.min(1, devicePixelRatio * innerWidth / width, devicePixelRatio * innerHeight / height)
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(width * scale))
  canvas.height = Math.max(1, Math.round(height * scale))
  const context = canvas.getContext('2d')
  if (!context) return toast.show('无法预览插图')
  context.drawImage(source, 0, 0, canvas.width, canvas.height)
  preview.value = canvas
}
function closeImage() { preview.value=undefined }
function renderImage(el:unknown) {
  if (el instanceof HTMLElement && preview.value && el.firstChild !== preview.value) el.replaceChildren(preview.value)
}
const composing = ref(false)
const mount = ref<HTMLElement>()
const projection = shallowRef(projectPaper(props.source, props.fragment, props.library))
const fields = computed(() => projection.value.fields)
let paper: ReturnType<typeof paperView> | undefined
const sectionAt = ref<{pos:number; title:string; level:string; append:boolean} | null>(null)
const menu = ref<HTMLElement>()
function reviseBlock(edit:SourceEdit,cursor:number,notice?:string) {
  closeMenu()
  emit('boundary')
  if (!props.edit(base,[edit])) return
  emit('boundary')
  const expected=base.slice(0,edit.from)+edit.insert+base.slice(edit.to)
  if (notice) toast.show(notice,{actionLabel:'撤销',onAction:()=>{
    if (root.value && props.source===expected) emit('undo',false)
    else toast.show('文稿已变化，请按顺序撤销')
  }})
  nextTick(()=>jump(cursor,true))
  return true
}
const currentIndex = ref(0)
const currentField = computed(()=>fields.value[currentIndex.value])
const paragraphStyle = computed(()=>{
  const f=currentField.value
  if (f?.heading) return levelNames[levels.indexOf(f.heading.command)-(props.library.book ? 0 : 1)]
  if (f?.kind==='body' && f.label==='正文') return '正文'
})
const paragraph = shallowRef<ReturnType<NonNullable<typeof paper>['headingSpan']>>()
const toolbarMenu = ref(false)
function resume() {
  closeMenu()
  paper?.resume()
}
function openStyles(button:HTMLElement) {
  if (anchor===button) return resume()
  if (!paragraphStyle.value) return
  const f=currentField.value
  const span=f.heading ? undefined : paper?.headingSpan()
  if (!f.heading && !span) return toast.show('请选择一个正文段落')
  void showMenu(span?.field ?? f,button,true,span)
}
const sections=computed(()=>new Map(fields.value.flatMap(f=>f.heading ? [[f.heading.at,f] as const] : [])))
function openSection(at:number,button:HTMLElement) {
  const f=sections.value.get(at)
  if (f && props.editable && projection.value.source===props.source) void showMenu(f,button)
}
const menuIndex = ref(-1)
const menuField = computed(()=>fields.value[menuIndex.value])
const captionChange=computed(()=>menuField.value && captionEdit(projection.value,menuField.value))
function changeCaption() {
  const change=captionChange.value
  if (change) reviseBlock(change.edit,change.cursor,change.edit.insert ? undefined : '已'+change.label)
}
function editSource() {
  const pos=menuField.value.from
  closeMenu()
  emit('source',pos)
}
function handoff() {
  const f=menuField.value
  const caption=f.caption && fields.value.find(t=>t.caption===f.caption && !isCard(t))
  const name=caption?.value.trim() || f.label
  const line=base.slice(0,f.from).split('\n').length
  closeMenu(true)
  emit('handoff','微光排印项目 '+props.projectId+'，「'+name+'」（'+props.filePath+' 第 '+line+' 行附近）。\n\n修改要求：')
}
const movable = computed(()=>{
  const p=projection.value
  const piece=!paragraph.value && menuField.value && sectionOrObject(p,menuField.value)
  if (!piece) return
  return {up:'edits' in swapNeighbor(p,piece,-1),down:'edits' in swapNeighbor(p,piece,1)}
})
const adjusting = computed(()=>menuField.value?.heading)
const blockName = computed(()=>adjusting.value ? '整节' : menuField.value?.label)
function blockAction(action:Parameters<NonNullable<typeof paper>['blockAction']>[1]) {
  const field = menuField.value
  closeMenu()
  if (field && props.source===base) paper?.blockAction(field,action)
}
const options = computed(() => {
  const h = adjusting.value
  const near = props.library.neighbors?.(h?.at ?? paragraph.value?.from ?? sectionAt.value?.pos ?? 0,!!h)
  return levelOptions(!!props.library.book,near || {},h?.numbered ? levels.indexOf(h.command) : undefined)
})
const menuLevels = computed(()=>options.value.choices.map(o=>adjusting.value?.numbered===false ? {...o,reason:''} : o))
const levelChoices = computed(() => options.value.choices)
const toggleReason = computed(() => adjusting.value?.numbered ?
  (adjusting.value.label ? '保留引用编号' : options.value.unnumbered) :
  options.value.choices.find(o=>o.value === adjusting.value?.command)?.reason)
function moveOption(step:number) {
  const buttons = Array.from(menu.value!.querySelectorAll<HTMLButtonElement>('button:enabled'))
  const index = buttons.findIndex(b=>b === document.activeElement)
  buttons[(index + step + buttons.length) % buttons.length]?.focus()
}
let anchor:HTMLElement | undefined
function closeMenu(restore=false) {
  if (!anchor) return
  anchor.closest('.outline-scroll')?.removeEventListener('scroll',placeMenu)
  anchor.setAttribute('aria-expanded','false')
  if (restore) {
    if (toolbarMenu.value) paper?.resume()
    else anchor.focus({preventScroll:true})
  }
  paragraph.value=undefined
  menuIndex.value = -1
  anchor = undefined
}
function dismissOutside(e:Event) {
  if (anchor && e.target instanceof Node && !anchor.contains(e.target) && !menu.value?.contains(e.target)) closeMenu()
}
function placeMenu() {
  const el = menu.value
  if (!anchor || !el) return
  const rect = anchor.getBoundingClientRect()
  const area = root.value!.getBoundingClientRect()
  if (!anchor.isConnected || !toolbarMenu.value && (rect.bottom < area.top || rect.top > area.bottom)) return closeMenu()
  const above = rect.bottom + el.scrollHeight + 17 > innerHeight && rect.top > innerHeight - rect.bottom
  el.style.maxHeight = Math.max(0,(above ? rect.top : innerHeight-rect.bottom)-15)+'px'
  const top = above ? rect.top - el.offsetHeight - 5 : rect.bottom + 5
  el.dataset.place = above ? 'top' : 'bottom'
  el.style.transformOrigin = (above ? 'bottom' : 'top')+' right'
  el.style.left = Math.max(10,Math.min(innerWidth - el.offsetWidth - 10,(toolbarMenu.value ? rect.left : rect.right - el.offsetWidth))) + 'px'
  el.style.top = Math.max(10,Math.min(top,innerHeight - el.offsetHeight - 10)) + 'px'
}
async function showMenu(field:Field,button:HTMLElement,toolbar=false,span?:typeof paragraph.value) {
  if (anchor===button) return closeMenu(true)
  if (composing.value) return
  if (anchor) closeMenu()
  base = props.source
  paragraph.value=span
  toolbarMenu.value=toolbar
  menuIndex.value = fields.value.indexOf(field)
  anchor = button
  anchor.closest('.outline-scroll')?.addEventListener('scroll',placeMenu)
  anchor.setAttribute('aria-expanded','true')
  await nextTick()
  placeMenu()
  const el = menu.value
  if (!el || !anchor) return
  const first = el.querySelector<HTMLElement>('[role=menuitemradio][aria-checked=true]:enabled') || el.querySelector<HTMLElement>('button:enabled')
  first?.focus({preventScroll:true})
}
async function adjust(level:string,numbered:boolean) {
  const advice=numbered ? levelChoices.value.find(o=>o.value===level)?.reason : options.value.unnumbered
  if (advice) toast.show(advice)
  if (paragraph.value) {
    if (base!==props.source || !levelChoices.value.some(o=>o.value===level)) return closeMenu()
    const {edit,cursor}=asHeading(base,paragraph.value,level)
    return reviseBlock(edit,cursor)
  }
  const h = adjusting.value
  closeMenu()
  if (!h || !props.editable || base!==props.source) return
  const from = h.at
  const to = from + 1 + h.command.length + Number(!h.numbered)
  const insert = '\\' + level + (numbered ? '' : '*')
  if (base.slice(from,to) === insert) return paper?.resume()
  const edits=[{from,to,insert}]
  if (h.toc) {
    const {at,end}=h.toc
    const line=base.slice(at,end)
    edits.push({from:at,to:end,insert:numbered ? '' : line.replace('{toc}{'+h.command+'}','{toc}{'+level+'}')})
  }
  emit('boundary')
  if (!props.edit(base,edits)) return
  emit('boundary')
  await nextTick()
  jump(from + insert.length)
}
watch([() => props.source, () => props.editable], () => closeMenu())
const picker = shallowRef<CitationPoint>()
let base = ''
function readReferences(keys = '', from?: number) {
  picker.value = { source:props.source, keys, from }
}
function startChapter() {
  const first=fields.value.find(f=>!f.heading)
  if (first && !isCard(first)) jump(first.from)
}
function openTable(f:Field,cell?:string) {
  const rows = props.editable && readTable(props.source, f)
  if (!rows) return emit('locate', f.from)
  base = props.source
  const title = f.caption && fields.value.find(t=>t.kind === 'meta' && t.caption === f.caption &&
    !t.value.includes('\n') && t.atoms.every(a=>a.formula) && !t.placeholder)
  tableAt.value = { pos: f.from, end:f.to, rows, cell, title }
}
function jump(pos: number, revealObject = false, match='') {
  const { fields, starts } = projection.value
  let i = fields.findIndex(f => f.from <= pos && f.to >= pos && !isCard(f))
  if (match && i<0) {
    const table=fields.find(f=>f.label==='表格' && f.from<=pos && pos<f.to)
    const rows=table && readTable(props.source,table)
    if (table && rows) for (const [r,row] of rows.entries()) {
      const j=row.findIndex(c=>c.from===pos && cellField(c,props.library)?.value.toLowerCase().includes(match.toLowerCase()))
      if (j>=0) {openTable(table,r+':'+j);return true}
    }
    return false
  }
  if (i < 0) i = fields.findIndex(f => isCard(f) && f.from <= pos && f.to > pos)
  if (i < 0) i = fields.findIndex(f => f.to > pos || f.from === pos)
  const field = fields[i]
  if (!field || !paper) return false
  if (isCard(field)) {
    if (revealObject) paper.focus(starts[i], true)
    return false
  }
  const offset = field.offsets.findIndex(n => n >= pos)
  if (match && (field.offsets[offset]!==pos || !field.value.startsWith(match,offset))) return false
  paper.focus(starts[i] + Math.max(0, offset),revealObject,match.length)
  if (match) emit('follow')
  return true
}
const note=ref<{from:number;to:number;before:string;text:string;discard:boolean}>()
function closeNote() {
  const n=note.value
  if (n && n.text!==n.before && !n.discard) n.discard=true
  else note.value=undefined
}
function saveNote(remove:boolean) {
  const {from,to,text}=note.value!
  const insert=remove ? '' : '\\footnote{'+escapeText(text.trim().replace(/\s*\n\s*/g,' '))+'}'
  if (reviseBlock({from,to,insert},from+insert.length,remove?'已删除脚注':undefined)) note.value=undefined
}
const formulaAt = shallowRef<FormulaPoint>()
function saveFormula(tex:string, placement:Placement) {
  const pos = formulaAt.value!
  commitFormula(pos, mathEdit(pos,tex,placement,crypto.randomUUID().slice(0,12)))
}
function removeFormula() {
  const pos = formulaAt.value!
  if (!pos.remove) return
  const {key,from,to} = pos.remove
  if (key && (props.library.links?.includes(key) || texLibrary(pos.source).links?.includes(key)))
    return toast.show('正文还在引用这条公式，请先更换或移除引用。')
  if (key && props.library.incomplete) return toast.show(props.library.incomplete+'，无法确认这条公式是否被引用。')
  commitFormula(pos,{from,to,insert:''})
}
function commitFormula(pos:FormulaPoint,edit:SourceEdit) {
  // Never use a stale offset, or search just for the variable name.
  if (pos.source !== props.source) {
    const before = projectPaper(pos.source, props.fragment, props.library)
    const field = before.fields.find(f => f.from <= edit.from && edit.to <= f.to)
    const match = field && followField(before, projection.value, field)
    const delta = field && match ? match.from - field.from : pos.existing === 'inline'
      ? followInline(pos.source, projection.value, pos.from, pos.to) : undefined
    if (delta === undefined || edit.from === pos.remove?.from)
      return toast.show('原稿已变化，请复制公式后重新打开。',{tone:'warning'})
    edit = {...edit, from:edit.from + delta, to:edit.to + delta}
  }
  emit('boundary')
  if (!props.edit(props.source,[edit])) return
  emit('boundary')
  formulaAt.value = undefined
  void nextTick(() => jump(edit.from + edit.insert.length - (pos.suffix?.length || 0)))
}
const tableAt = ref<{ pos: number; end?:number; rows?: Grid; pasted?:string[][]; cell?:string; title?:Field } | null>(null)
const draftKey='matchtex:table:'+JSON.stringify([props.projectId,props.filePath,props.userId])
const restoredTable=shallowRef<{grid:Grid;caption:string}>()
function keepTable(draft?:{grid:Grid;caption:string}) {
  try {
    if (draft && tableAt.value) sessionStorage.setItem(draftKey,JSON.stringify({base,table:tableAt.value,draft}))
    else sessionStorage.removeItem(draftKey)
  } catch { /* The browser leave prompt stays active even without storage. */ }
}
function clearTable(){
  keepTable()
  restoredTable.value=undefined
  tableAt.value=null
}
function restoreTable(){
  if (!props.editable) return
  try {
    const saved=JSON.parse(sessionStorage.getItem(draftKey)||'null')
    if (!saved?.table || !saved.draft?.grid?.length) return
    base=saved.base
    tableAt.value=saved.table
    restoredTable.value=saved.draft
    toast.show('已找回表格草稿，尚未应用到论文')
  } catch { /* Storage access may be unavailable. */ }
}
function saveTable(source:string, edits:SourceEdit[], paged?:{caption:boolean}) {
  const table=tableAt.value
  if (source !== props.source) {
    const moved=table?.end && relocateTable(source,props.source,table.pos,table.end,edits,fields.value)
    if (!moved) {
      toast.show('原稿已变化，未覆盖新数据。请先复制需要保留的修改。',{tone:'warning'})
      return false
    }
    edits=moved
    source=props.source
  }
  // Package declarations have their own anchor. Resolve them on the exact
  // version being committed, including packages supplied by another editor.
  if (paged) {
    const packages=tablePreamble(source)
    if (!packages) {
      toast.show('文稿布局已变化，无法插入跨页表格。',{tone:'warning'})
      return false
    }
    edits=[...packages(paged.caption),...edits]
  }
  emit('boundary')
  const saved=props.edit(source,edits)
  emit('boundary')
  // Inserting from the toolbar must leave the next keystroke in the paper.
  if (saved && table && !table.rows) void nextTick(() => {
    const i = fields.value.findIndex(f=>f.kind==='object' && f.from>=table.pos && f.label==='表格')
    const after = fields.value[i+1]
    if (i>=0 && after?.kind==='body') jump(after.from)
  })
  return saved
}
function paragraphEnd() {
  const point = paper?.selection()
  if (!point || point.field?.kind !== 'body') return
  const { field, offset } = point
  const end = field.value.indexOf('\n', offset)
  const pos = end < 0 ? field.to : field.offsets[end]
  if (pos >= 0) return pos
}
function table() {
  const body=fields.value.filter(f=>f.kind==='body' && f.label==='正文')
  const pos = paragraphEnd() ?? (body.length===1 && !body[0].value ? body[0].from : undefined)
  if (pos == null) return toast.show('先在正文里点一下，表格会放在这一段后面')
  base = props.source
  tableAt.value = { pos }
}
let replacing: {source:string;from:number;to:number} | undefined
function image(file?: File) {
  replacing = undefined
  const pos = paragraphEnd()
  if (pos == null) return toast.show('先在正文里点一下，图片会放在这一段后面')
  if (!file) return picture.value?.click()
  if (!['image/png','image/jpeg'].includes(file.type)) return toast.show('请使用 PNG 或 JPG 图片')
  const original = props.source
  emit('image', file, snippet => {
    if (!root.value || original !== props.source) return false
    const insert = '\n\n' + snippet.trim().replace('\\caption{图标题}', '\\caption{}') + '\n\n'
    emit('boundary')
    if (!props.edit(original, [{ from: pos, to: pos, insert }])) return false
    emit('boundary')
    void nextTick(() => jump(pos + insert.indexOf('\\caption{') + 9))
    return true
  })
}
function chooseImage(e: Event) {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  const target = replacing
  replacing = undefined
  if (!file) return
  if (!target) return image(file)
  if (!['image/png','image/jpeg'].includes(file.type)) return toast.show('请使用 PNG 或 JPG 图片')
  emit('image',file, (_,path)=>{
    if (!path || !root.value) return false
    emit('boundary')
    const done = props.edit(target.source,[{from:target.from,to:target.to,insert:path}])
    emit('boundary')
    return done
  })
}
const discardSection = ref(false)
function closeSection() {
  const section = sectionAt.value
  if (section && section.title.trim() && !discardSection.value) discardSection.value = true
  else sectionAt.value = null
}
function addSection(append = false) {
  if (projection.value.definitions) return toast.show('请回到正文添加章节')
  discardSection.value = false
  base = props.source
  const point = paper?.selection()
  if (!append && point && !['heading','body'].includes(point.field.kind)) append=true
  const body=projection.value.bodyEnd
  let pos = body
  if (!append && point?.field?.kind === 'body') {
    const {field, offset} = point
    pos = field.offsets[offset]
    if (pos < 0 || field.marks.some(m => m.start < offset && offset < m.end)) return toast.show('请在普通正文中插入标题')
    if (base.slice(base.lastIndexOf('\n',pos-1)+1,pos).includes('\\noindent')) pos = paragraphEnd() ?? field.to
  } else if (!append && point?.field?.heading) {
    const current = point.field.heading
    const next = fields.value.find(f=>f.heading && f.heading.at>current.at &&
      levels.indexOf(f.heading.command)<=levels.indexOf(current.command))
    pos = next?.heading?.at ?? base.length
    if (current.at < body) pos = Math.min(pos,body)
    else if (!next) return toast.show('请在正文里选择插入位置')
    if (pos <= point.field.to) return toast.show('请在正文里选择插入位置')
  } else append = true
  if (projection.value.opaqueTail && pos===body && (append || point?.field.heading)) {
    return toast.show('无法确定正文末尾，请点在正文中，再用工具栏「章节」插入')
  }
  if (pos===base.length && projection.value.unclosed) return toast.show('请在正文里选择插入位置')
  sectionAt.value = {pos,level:'',title:'',append}
  const preferred = !append && point?.field?.heading?.command
  const valid = levelChoices.value
  sectionAt.value.level = (valid.find(o=>o.value===preferred) || valid[0]).value
}
async function createSection() {
  if (!sectionAt.value) return
  const {pos,level,title} = sectionAt.value
  if (!levelChoices.value.some(o=>o.value===level)) {
    return toast.show('前后章节已变化，请重新选择层级')
  }
  const advice=levelChoices.value.find(o=>o.value===level)?.reason
  if (advice) toast.show(advice)
  const before = base.slice(0,pos)
  const gap = !pos || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n'
  const page = pos===projection.value.bodyEnd ? sectionBreak(base.slice(0,pos),level) : ''
  const insert = gap + page + '\\' + level + '{' + escapeText(title.trim()) + '}\n\n'
  if (!props.edit(base,[{from:pos,to:pos,insert}])) return
  sectionAt.value = null
  await nextTick()
  // Blank paragraphs may precede a comment, page break, or the end of the
  // file. Locate the new heading, not the next command at the end of the edit.
  const i = fields.value.findIndex(f => f.heading?.at === pos + gap.length + page.length)
  if (i < 0) return
  const after=fields.value[i+1]
  if (after?.kind==='body') jump(after.from)
  else jump(fields.value[i].to)
}
function cite() {
  const point = paper?.selection()
  const field = point?.field
  if (!point || !field || !['body', 'abstract', 'item'].includes(field.kind) || field.offsets[point.offset] < 0) {
    return readReferences()
  }
  const pos = field.offsets[point.offset]
  const anchor: CitationPoint = { source:props.source, from:pos, prefix:pos === field.from ? field.prefix : '', suffix:field.suffix }
  for (const m of field.value.matchAll(/(?:\[[1-9]\d{0,2}\]|［[1-9]\d{0,2}］|【[1-9]\d{0,2}】)/g)) {
    const left = m.index!, right = left + m[0].length
    if (field.atoms.some(atom=>atom.start<right && atom.end>left)) continue
    if (left <= point.offset && point.offset <= right && field.offsets[left] >= 0 && field.offsets[right] >= 0) {
      anchor.literal = m[0]
      anchor.from = field.offsets[left]
      anchor.to = field.offsets[right]
      break
    }
  }
  picker.value = anchor
}
watch([() => props.source, () => props.library], ([source, library]) => {
  if (projection.value.source !== source || projection.value.library !== library) paper?.update(projectPaper(source, props.fragment, library))
})
watch(() => props.editable, yes => paper?.setAccess(yes))
onMounted(() => {
  restoreTable()
  window.addEventListener('resize',placeMenu)
  document.addEventListener('pointerdown',dismissOutside,true)
  paper = paperView(mount.value!, projection.value, props.fragment, props.editable, {
    append: () => addSection(true),
    projectId: props.projectId, edit: props.edit, update: next => { projection.value = next },
    cursor: (i, pos) => { currentIndex.value=i; emit('cursor', pos) },
    sources:readReferences,
    target:point => { picker.value = point },
    follow: () => emit('follow'),
    agent: () => emit('agent',true),
    menu: showMenu,
    message:(msg,undo) => toast.show(msg,undo ? {actionLabel:'撤销',onAction:undo} : undefined),
    note:(source,from,to,text)=>{
      base=source
      note.value={from,to,before:text,text,discard:false}
    },
    formula:point => { formulaAt.value = point },
    sheet:pasted=>{
      const pos=paragraphEnd()
      if (pos==null) return
      base=props.source
      tableAt.value={pos,pasted}
    },
    replaceImage: ({from,to}) => {
      if (!picture.value) return
      replacing = {source:props.source,from,to}
      picture.value.click()
    },
    card: (f,cell) => {
      if (f.label === '参考文献') return readReferences()
      if (f.kind === 'include') return emit('include', f.path!)
      if (f.picture) return openImage(f)
      openTable(f,cell)
    },
    reject: (msg, pos) => toast.show(msg, { actionLabel: '查看源码', onAction: () => emit('source', pos) }),
    file: image, undo: redo => emit('undo', redo), boundary: () => emit('boundary'),
    composing: active => { composing.value = active },
  })
})
onBeforeUnmount(() => {
  closeMenu()
  window.removeEventListener('resize',placeMenu)
  document.removeEventListener('pointerdown',dismissOutside,true)
  paper?.destroy()
})
defineExpose({ addSection, sections, openSection, paragraphStyle, openStyles, startChapter, focusWriting: () => paper?.resume(), formula: () => paper?.openFormula(), table, jump, cite, image, composing })
</script>

<style scoped>
.image-preview {width:fit-content;max-width:100%}
.image-preview .modal-header {justify-content:flex-end;gap:12px}
.image-frame {padding:16px;display:flex;min-height:0}
.image-frame :deep(canvas) {min-width:0;max-width:86vw;max-height:75dvh;object-fit:contain}
.manuscript :deep(.paper-picture) {cursor:zoom-in}
.sections textarea {height:auto; resize:vertical;line-height:1.65}

.notice {font-size:13px;margin-top:8px;color:var(--warning-text)}
/* Let CodeMirror anchor the actual scroller when compiled numbers resize
   distant lines. Keep the same writing measure at narrow and wide widths. */
.paper-scroll { container-type:inline-size; height:100%; background:var(--bg-surface); }
.paper, .manuscript, .manuscript :deep(.cm-editor) { height:100%; outline:none; background:transparent; }
.paper { --paper-top:30px; --gutter:clamp(16px,7cqi,58px); }
.manuscript :deep(.cm-scroller) { font:16px/1.88 var(--font-sans); overflow:auto; color:var(--text-primary); }
.manuscript :deep(.cm-content) { min-width:0; max-width:calc(min(100%,758px) - 2 * var(--gutter) + 16px); margin:0 auto; caret-color:var(--brand-text); padding:var(--paper-top) 0 35vh; }
.manuscript :deep(.cm-line) { padding:4px 8px; overflow-wrap:anywhere; }
.manuscript :deep(.cm-line[data-gap]) {padding-block:0;line-height:1}
.manuscript :deep(.cm-line[data-hint]) { position:relative; }
.manuscript :deep(.cm-line[data-hint]:not(.ime-active)::after) { content:attr(data-hint); pointer-events:none; color:var(--text-secondary); font-weight:400; position:absolute; bottom:4px; left:8px; max-width:calc(100% - 16px); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.manuscript :deep(.title) { font-size:26px; line-height:1.5; font-weight:650; }
.manuscript :deep(.author) { font-size:14px; color:var(--text-secondary); }
.manuscript :deep(.underline) {text-decoration:underline}
.manuscript :deep(.mono) {font-family:var(--font-mono)}
.manuscript :deep(.abstract), .manuscript :deep(.meta) { font-size:15px; }
.manuscript :deep(.cm-line[data-label]) { position:relative }
.manuscript :deep(.cm-line[data-label]::before) { content:attr(data-label); display:block; margin:12px 0 4px; font-size:14px; font-weight:600; color:var(--brand-text); }
.manuscript :deep(.cm-line[data-detail="inline"]) { --indent:9.5em; padding-left:var(--indent); font-size:15px; color:var(--text-primary); box-shadow:inset 0 -1px var(--border-hairline); }
.manuscript :deep(.cm-line[data-detail="inline"]::before) { position:absolute; left:8px; margin:0; font-size:13px; line-height:29px; font-weight:500; color:var(--text-secondary); }
.manuscript :deep(.cm-line[data-detail="inline"][data-hint]::after) { left:var(--indent); max-width:calc(100% - var(--indent)); }
.manuscript :deep(.cm-line[data-detail]) {transition:background-color var(--dur-fast) var(--ease-out)}
.manuscript :deep(.cm-line[data-detail]:hover) {background:var(--bg-subtle);border-radius:var(--radius-sm)}
.manuscript :deep(.cm-focused .cm-line[data-detail].editing-field) {background:var(--brand-soft);border-radius:var(--radius-sm)}
.manuscript :deep(.cm-focused .cm-line[data-detail].editing-field::before) {color:var(--brand-text)}
.manuscript :deep(.cm-line.item) { padding-left:34px; }
.manuscript :deep(.cm-line.item::before) { display:inline-block; width:26px; margin:0 0 0 -26px; }
.manuscript :deep(.heading[data-number]::before) { content:attr(data-number); margin-right:.55em; color:var(--brand-text); font-variant-numeric:tabular-nums; }
.manuscript :deep(.cm-line.heading) { padding-top:21px; font-size:19px; font-weight:600; line-height:1.6; }
.manuscript :deep(.heading[data-level="2"]) { font-size:17px; }
.manuscript :deep(.heading:is([data-level="3"],[data-level="4"])) { font-size:16px; }
.manuscript :deep(.cm-line:is([data-action],[data-picture])) { cursor:pointer; color:var(--text-secondary); background:var(--bg-subtle); border-radius:8px; padding:9px 12px; border-block:4px solid var(--bg-surface); font-size:13px; }
.manuscript :deep(.cm-line[data-action]::before) { content:attr(data-action); float:right; padding-left:8px; color:var(--brand-text); }
.manuscript :deep(.cm-line:is([data-action],[data-picture]):hover) { background:var(--brand-soft); }
.manuscript :deep(.bold) { font-weight:700; }
.manuscript :deep(.sup) { vertical-align:super; font-size:.75em; line-height:0; }
.manuscript :deep(.sub) { vertical-align:sub; font-size:.75em; line-height:0; }
.manuscript :deep(.strike) { text-decoration:line-through; }
.manuscript :deep(.italic) { font-style:italic; }
.manuscript { isolation:isolate; }
.manuscript :deep(.cm-editor:not(:focus-within) .selection-tools) { visibility:hidden; }
.manuscript :deep(.selection-tools) { display:flex; padding:3px; border-radius:8px; background:var(--bg-elevated); border:1px solid var(--border-hairline); box-shadow:var(--shadow-elevated); }
.manuscript :deep(.selection-more) { position:relative; margin-left:5px; gap:4px; font-weight:550; color:var(--brand-text); }
.manuscript :deep(.selection-more::before) { content:''; position:absolute; left:-3px; height:14px; width:1px; background:var(--border-hairline); }
@media (max-width:400px) { .manuscript :deep(.selection-tools .btn) { padding-inline:5px; } }
.manuscript :deep(.citation) { color:var(--brand-text); font-size:.9em; }
.manuscript :deep(.math-fit) {display:inline-block;max-width:100%;vertical-align:middle;overflow:visible;line-height:1.3;}
.manuscript :deep(.math-fit > .katex) {display:inline-block;white-space:nowrap;}
.manuscript :deep(.math-inline) {cursor:pointer;font-size:16px;border-radius:4px;}
.manuscript :deep(.math-inline:hover), .manuscript :deep(.math-row:hover) {background:var(--brand-soft);color:var(--brand-text)}
.manuscript :deep(.math-row) {display:flex;align-items:center;justify-content:center;gap:12px;background:none;border:none;cursor:pointer;padding:8px;width:100%;border-radius:6px;font-size:17px;color:inherit;}
.manuscript :deep(.math-row .math-fit) {flex:1;min-width:0;text-align:center;}
.manuscript :deep(.math-number) {font-size:13px;color:var(--text-secondary);flex:none;}
.manuscript :deep(.cm-line.object:is(:has(.table-preview),:has(.paper-picture))) {line-height:0}
.manuscript :deep(.cm-line.object[data-action]::before) {line-height:1.5}
.manuscript :deep(.table-preview) {display:block;overflow-x:auto;clear:both;line-height:1.6;width:100%;text-align:center}
.manuscript :deep(.table-preview table) {table-layout:fixed;width:100%;border-collapse:collapse;border-block:1px solid var(--text-secondary);margin:6px 0;color:var(--text-primary);background:var(--bg-surface)}
.manuscript :deep(.table-preview table.wide-table) {table-layout:auto;font-size:13px}
.manuscript :deep(.table-preview .wide-table td) {min-width:78px}
.manuscript :deep(.table-preview .wide-table td > span) {max-width:180px}
.manuscript :deep(.table-preview .wide-table td:first-child:not([colspan])) {position:sticky;left:0;background:var(--bg-surface);box-shadow:1px 0 var(--border-hairline);z-index:1}
.manuscript :deep(.table-preview tr:first-child) {border-bottom:1px solid var(--border-control);font-weight:600}
.manuscript :deep(.table-preview td) {padding:5px 8px;text-align:left;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;line-height:1.6}
.manuscript :deep(.table-preview td > span) {display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;white-space:pre-wrap;overflow:hidden;overflow-wrap:anywhere}
.manuscript :deep(.table-preview .math-inline) {font-size:1em}
.manuscript :deep(.table-preview td:hover) {background:var(--brand-soft)}
.manuscript :deep(.paper-picture) {max-width:100%;max-height:220px;display:block;clear:both;margin:0 auto;object-fit:contain;}
.manuscript :deep(.cm-line[data-display]) {white-space:normal;}
.manuscript :deep(.citation:is([data-link],[data-ref],[data-note])) {cursor:pointer;border-radius:3px}
.manuscript :deep(.citation:is([data-link],[data-ref],[data-note]):hover) {background:var(--brand-soft)}
.manuscript :deep(.adjust-heading) { position:absolute; right:4px; top:21px; border:0; border-radius:6px; cursor:pointer; font:500 12px/18px var(--font-sans); padding:5px 8px; background:transparent; color:var(--text-secondary) }
.manuscript :deep(.adjust-heading::after) { content:''; display:inline-block; width:5px; height:5px; border:solid currentColor; border-width:0 1.5px 1.5px 0; transform:translateY(-3px) rotate(45deg); margin-left:7px }
.manuscript :deep(.heading:has(.adjust-heading)) {position:relative;padding-right:88px}
.manuscript :deep(.heading:has(.adjust-heading.unmarked)) {padding-right:138px}
.manuscript :deep(.adjust-heading:is(:hover,:focus-visible)) {background:var(--brand-soft);color:var(--brand-text)}
.heading-menu { min-width:180px; width:max-content; max-height:calc(100dvh - 20px); }
.heading-menu [role=menuitemradio][aria-checked=true] {color:var(--brand-text);background:var(--brand-soft)}
.heading-menu button:focus-visible {outline-offset:-2px}
.menu-divider {height:1px;background:var(--border-hairline);margin:4px 6px}
.numbering small {display:block;color:var(--text-secondary);margin-top:2px}
.numbering-switch {flex:none;width:30px;height:18px;border-radius:10px;background:var(--text-secondary);transition:background-color var(--dur-fast) var(--ease-out)}
.numbering-switch::before {content:'';display:block;width:14px;height:14px;border-radius:50%;margin:2px;background:var(--on-brand);transition:transform var(--dur-fast) var(--ease-out)}
.numbering[aria-checked=true] .numbering-switch {background:var(--brand-fill)}
.numbering[aria-checked=true] .numbering-switch::before {transform:translateX(12px)}
.heading-menu button:is(:disabled,[aria-disabled=true]) {color:var(--text-secondary);opacity:.68;cursor:default;background:none}
.heading-menu [role=menuitemradio] small {visibility:hidden}
.heading-menu [role=menuitemradio]:is(:hover,:focus-visible) small {visibility:visible}
@media (hover:none) {
  .heading-menu [role=menuitemradio]:focus small {visibility:visible}
}
.heading-menu button.remove {color:var(--danger-text)}
.heading-menu button.remove:hover {background:var(--danger-soft)}
.menu-move {display:flex;gap:4px}
.menu-move button {justify-content:center;gap:5px}
.manuscript :deep([data-controls]) {position:relative}
.manuscript :deep(:is(.object-menu,.replace-image)) {position:absolute;top:5px;z-index:1;cursor:pointer;height:24px;background:transparent;border:0;border-radius:5px;padding:0 6px}
.manuscript :deep(.object-menu) {right:6px;width:30px;color:var(--text-secondary)}
.manuscript :deep(.cm-line[data-picture][data-controls]) {padding-top:32px}
.manuscript :deep(.replace-image) {right:38px;color:var(--brand-text);font:inherit;line-height:1.5}
.manuscript :deep(.object-menu::before) {content:'';display:block;margin:auto;width:3px;height:3px;border-radius:50%;background:currentColor;box-shadow:-5px 0,5px 0}
.manuscript :deep(:is(.object-menu,.replace-image):is(:hover,:focus-visible)) {background:var(--bg-elevated);color:var(--brand-text)}
.manuscript :deep(.cm-line[data-controls][data-action]::before) {margin-right:34px}
.manuscript :deep(.cm-line[data-controls][data-display]) {padding-right:42px}
.manuscript :deep(.cm-line[data-caption]) {background:var(--bg-subtle);border-radius:8px 8px 0 0;border-block:5px solid var(--bg-surface);border-bottom:none}
.manuscript :deep(.object[data-caption=above]),.manuscript :deep(.meta[data-caption=below]) {border-radius:0 0 8px 8px;border-bottom:5px solid var(--bg-surface);border-top:none}
.manuscript :deep(.meta[data-caption]) {position:relative;padding:8px 12px;font-size:14px;text-align:center;line-height:1.65;transition:background-color var(--dur-fast) var(--ease-out)}
.manuscript :deep(.meta[data-caption][data-title]::before) {content:attr(data-title);font-weight:600;color:var(--brand-text);margin-right:8px}
.manuscript :deep(.cm-content[contenteditable=true] .meta[data-caption]:hover),
.manuscript :deep(.cm-focused .meta[data-caption].editing-field) {background:var(--brand-soft)}
.manuscript :deep(.cm-focused .meta[data-caption].editing-field) {box-shadow:inset 0 0 0 1px var(--brand-text)}
.manuscript :deep(.cm-line.meta[data-caption][data-hint]::before),.manuscript :deep(.heading[data-hint][data-number]::before) {content:none}
.manuscript :deep(.cm-line.meta[data-caption][data-hint]:not(.ime-active)::after) {inset:8px 12px;max-width:none;text-align:center}
.manuscript :deep(.cm-focused .cm-line.meta[data-caption][data-hint].editing-field::after) {content:none}
.manuscript :deep(.symbol) { background:var(--bg-subtle); border-radius:4px; color:var(--text-secondary); }
.manuscript :deep(.section-insert) {padding:10px 0;user-select:none}
.manuscript :deep(.add-section::before) {content:'+';font:18px/1 var(--font-sans)}
.empty {display:flex;flex-wrap:wrap;gap:8px;padding:var(--paper-top) var(--gutter);font-size:14px;color:var(--text-secondary)}
.empty p {flex-basis:100%;margin:0 0 4px}
.sections {width:min(420px,94vw);}
.sections .level {display:block; width:100%; margin-top:14px;}
.manuscript :deep(.cm-line:has(.paper-references)) { position:relative; background:none; padding:12px 0 }
.manuscript :deep(.cm-line:has(.paper-references)::before) {position:absolute;right:4px;top:15px;font-size:13px}
.manuscript :deep(.paper-references) {display:block;font-weight:600;color:var(--text-primary);font-size:16px}
.manuscript :deep(.paper-references button) {width:100%;display:flex;gap:8px;color:var(--text-secondary);border:0;border-radius:6px;background:none;font:14px/1.65 var(--font-sans);padding:6px 4px;text-align:left;cursor:pointer;overflow-wrap:anywhere;white-space:normal}
.manuscript :deep(.paper-references button:first-child) {margin-top:8px}
.manuscript :deep(.paper-references button[data-number]::before) {content:attr(data-number);color:var(--brand-text);min-width:2em}
.manuscript :deep(.paper-references button:hover) {background:var(--brand-soft);color:var(--brand-text)}
.manuscript :deep([data-ref]) {cursor:pointer;}
.manuscript :deep([data-ref]:hover) {background:var(--brand-soft);}
@media (max-width: 768px) { .paper { --paper-top:16px; } }
</style>
