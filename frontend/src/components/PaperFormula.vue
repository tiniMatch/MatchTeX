<template>
  <div class="modal-backdrop" :style="{bottom:keyboardHeight+'px'}" @click.self="cancel">
    <section class="modal-panel equation" :class="{wide:point.tex.length>55, typing:keyboardHeight>0}" role="dialog" :data-unsaved="value!==initial" :aria-label="title" v-dialog-focus="cancel"
      @keydown.capture="shortcut">
      <header class="modal-header">
        <h2 class="modal-title">{{ title }}</h2>
        <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="cancel"><X :size="17" /></button>
      </header>
      <div class="modal-body">
        <p v-if="point.selection" class="original">原文　{{ point.selection }}</p>
        <div class="options">
          <div class="switch">
            <button v-for="mode in ['可视化','LaTeX']" :key="mode" :aria-pressed="raw === (mode==='LaTeX')"
              @click="switchMode(mode==='LaTeX')">{{ mode }}</button>
          </div>
          <button class="btn btn-ghost btn-sm" :disabled="!value" @click="copy"><Copy :size="14" />复制 LaTeX</button>
        </div>
        <div v-show="!raw" class="visual" @paste.capture="paste">
          <div class="structures">
            <button v-for="[label,symbol,pattern] in tools" :key="label" type="button" :aria-label="label"
              class="btn btn-ghost" :disabled="loading" :data-tip="label" @mousedown.prevent @click="insert(pattern)"><span v-formula="symbol" /></button>
          </div>
          <div ref="mount" class="field" :aria-busy="loading">
            <span v-if="loading && value" v-formula="value" class="pending" />
          </div>
          <div class="math-context">
            <button v-if="depth" type="button" class="btn btn-ghost btn-sm" @mousedown.prevent @click="leaveGroup">
              <span>{{ branch }}{{ depth>1 ? ' · 第 '+depth+' 层' : '' }}</span>
              <CornerRightUp :size="14" />{{ depth>1 ? '返回上层' : '回到主式' }}<kbd v-if="spaceExits">空格</kbd>
            </button>
          </div>
        </div>
        <textarea v-if="raw || loading" class="field-input mono" :class="{waiting: !raw}" v-model="value"
          ref="input" spellcheck="false" rows="3" aria-label="LaTeX 公式" placeholder="输入或粘贴 LaTeX 公式"
          @compositionstart="raw=true" @beforeinput="raw=true" @paste="raw=true; paste($event)" />
        <template v-if="raw">
          <div v-if="value" class="preview" v-formula="previewMath({tex:value,aligned:point.aligned})" />
        </template>
        <div v-if="!point.existing && point.block" class="place">
          <label><input type="radio" :checked="placement==='inline'" @change="placement='inline'">行内</label>
          <label><input type="radio" :checked="placement!=='inline'" @change="placement='numbered'">独立成行</label>
          <label v-if="placement!=='inline'"><input type="checkbox" :checked="placement==='numbered'"
            @change="placement=placement==='numbered'?'display':'numbered'">自动编号</label>
        </div>
        <p role="alert" v-if="message || issue && value">{{ message || issue }}</p>
      </div>
      <footer class="modal-footer">
        <button v-if="point.remove" class="btn btn-ghost remove" @click="remove">{{ removing ? '确认删除' : '删除公式' }}</button>
        <button class="btn btn-secondary" @click="cancel">取消</button>
        <button class="btn btn-primary" @click="save" :disabled="!!issue || unchanged">{{ point.existing ? '保存修改' : point.selection ? '替换所选文字' : '插入公式' }}</button>
      </footer>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onBeforeUnmount, ref, watch } from 'vue'
import type { MathfieldElement } from 'mathlive'
import { Copy, CornerRightUp, X } from 'lucide-vue-next'
import { visualLatex, mathIssue, previewMath, unwrapMath, type FormulaPoint, type Placement } from '../editor/math'
import { vFormula } from '../editor/formula'
import { useToast } from '../composables/useToast'

const props = defineProps<{point:Pick<FormulaPoint,'selection'|'tex'|'existing'|'block'|'placement'|'aligned'|'remove'>}>()
const emit = defineEmits<{close:[]; remove:[]; save:[tex:string,placement:Placement]}>()
const toast = useToast()
const title = props.point.existing ? '编辑公式' : props.point.selection ? '转为公式' : '插入公式'
const placement = ref<Placement>(props.point.placement || 'inline')
const mount = ref<HTMLElement>()
const input = ref<HTMLTextAreaElement>()
const initial = ref(props.point.tex)
const value = ref(initial.value)
const raw = ref(!!props.point.aligned || /(?<!\\)%/.test(value.value))
const loading = ref(!raw.value)
const message = ref('')
const issue = computed(()=>mathIssue(value.value,props.point.aligned))
const unchanged = computed(()=>!!props.point.existing && value.value === props.point.tex)
const tools = [
  ['分数','\\frac{a}{b}','\\frac{#@}{#?}'], ['根号','\\sqrt{x}','\\sqrt{#@}'],
  ['上标','x^2','^{#?}'], ['下标','x_i','_{#?}'], ['求和','\\sum','\\sum_{#?}^{#?}'],
  ['积分','\\int','\\int_{#?}^{#?}'], ['极限','\\lim','\\lim_{#?\\to#?}'],
  ['矩阵','\\begin{bmatrix}a&b\\\\c&d\\end{bmatrix}','\\begin{bmatrix}#?&#?\\\\#?&#?\\end{bmatrix}'],
  ['圆周率','\\pi','\\pi'], ['正负号','\\pm','\\pm'], ['乘号','\\times','\\times'], ['不等于','\\ne','\\ne'],
]
let field: MathfieldElement | undefined
const depth=ref(0)
const branch=ref('')
const spaceExits=ref(false)
// Use MathLive's caret tree, not a guess based on what the author typed.
// At the end of a branch the next position is its parent.
function showContext(m:MathfieldElement) {
  depth.value=m.getElementInfo(m.position)?.depth ?? 0
  if (!depth.value) return
  const next=m.getElementInfo(m.position+1)
  const parent=next?.depth===depth.value-1 ? next.latex : ''
  branch.value=parent?.startsWith('_') && !parent.includes('^') ? '下标'
    : parent?.startsWith('^') && !parent.includes('_') ? '上标' : '子式'
  spaceExits.value=m.mode==='math' && next?.mode!=='text' && m.getElementInfo(m.position-1)?.mode!=='text'
}
// MathLive defers programmatic focus by 60 ms. Give its editable
// keyboard surface focus now, before the next real keystroke.
function focusFormula() {
  const sink=field?.shadowRoot?.querySelector<HTMLElement>('[part~="keyboard-sink"]')
  if (sink) sink.focus({preventScroll:true})
  else field?.focus()
}
function leaveGroup() {
  focusFormula()
  field?.executeCommand('moveAfterParent')
}
const keyboardHeight = ref(0)
function resizeKeyboard() {
  keyboardHeight.value = window.mathVirtualKeyboard.boundingRect.height
}
onBeforeUnmount(()=>{
  if (!field) return
  window.mathVirtualKeyboard.removeEventListener('geometrychange',resizeKeyboard)
  window.mathVirtualKeyboard.hide()
})
let discard = false
const removing = ref(false)
function remove() {
  if (removing.value) emit('remove')
  else removing.value = true
}
watch(value,()=>{ message.value=''; discard=false; removing.value=false })

// Keep the original LaTeX until the user actually changes the visual field.
// MathLive can normalise whitespace, commands and braces simply by reading it.
let originalVisual = ''
function bindInput(m: MathfieldElement) {
  // MathLive removes a selection at compositionstart, before the IME commits.
  let pending: { tex:string; selection:typeof m.selection } | undefined
  m.addEventListener('compositionstart', event => {
    pending = {tex:m.value, selection:m.selection}
    // A painted selection has no caret. Position the IME at its first
    // symbol before MathLive deletes the selection and loses its bounds.
    const [a,b]=pending.selection.ranges[0]
    if (a===b) return
    const rect=m.getElementInfo(Math.min(a,b)+1)?.bounds
    const sink=event.composedPath()[0]
    if (rect && sink instanceof HTMLElement && sink.part.contains('keyboard-sink')) {
      sink.style.left=rect.left+'px'
      sink.style.top=rect.top+'px'
    }
  }, true)
  m.addEventListener('compositionend', event => {
    if (pending && !event.data) {
      if (m.value !== pending.tex) m.setValue(pending.tex,{silenceNotifications:true})
      m.selection = pending.selection
    }
    pending = undefined
    sync()
  })
  function sync() {
    if (pending || raw.value) return
    value.value = m.value === originalVisual ? initial.value : visualLatex(m.value,props.point.tex)
  }
  m.addEventListener('input',sync)
  m.addEventListener('selection-change',()=>showContext(m))
}

async function visual() {
  if (!mount.value || raw.value) return
  let takeFocus = true
  if (!field) {
    loading.value = true
    await nextTick()
    input.value?.focus({preventScroll:true})
    try {
      const selection=props.point.selection && !props.point.tex ? props.point.selection : undefined
      const [{ MathfieldElement },,katex] = await Promise.all([
        import('mathlive'), import('mathlive/fonts.css'), selection ? import('katex') : undefined
      ])
      if (!mount.value || raw.value || field) return
      takeFocus = document.activeElement === input.value
      MathfieldElement.fontsDirectory = null
      MathfieldElement.soundsDirectory = null
      MathfieldElement.locale = 'zh-CN'
      field = new MathfieldElement()
      window.mathVirtualKeyboard.addEventListener('geometrychange',resizeKeyboard)
      field.mathVirtualKeyboardPolicy = 'manual'
      field.setAttribute('aria-label','公式内容')
      field.setAttribute('placeholder','x^2+y^2')
      mount.value.append(field)
      // Literal variable names must not become operators (xx, oo, ...).
      field.inlineShortcuts = Object.fromEntries(Object.entries(field.inlineShortcuts).filter(([key])=>!/[a-z]/i.test(key)))
      if (selection && katex && !value.value) {
        // MathLive merges consecutive scripts on import. Validate the
        // original selection first. Explicit LaTeX never takes this path.
        try {
          const options={output:'mathml',throwOnError:true,maxExpand:300,strict:'ignore'} as const
          katex.renderToString(selection,options)
          let tex=selection
          if (/[^\x20-\x7e]/.test(selection)) {
            field.setValue(selection,{silenceNotifications:true,mode:'math',format:'latex'})
            tex=field.getValue('latex-expanded')
            if (field.errors.length || /[^\x20-\x7e]|\\[^a-zA-Z]/.test(tex) || mathIssue(tex)) throw new Error()
            katex.renderToString(tex,options)
          }
          initial.value=value.value=tex
        } catch {
          message.value='无法可靠转换，请按原文输入公式。'
        }
      }
      bindInput(field)
      loading.value = false
    } catch {
      message.value = '可视化编辑器未能加载，仍可输入 LaTeX。'
      return switchMode(true)
    }
  }
  field.setValue(value.value,{silenceNotifications:true,mode:'math',format:'latex'})
  if (value.value === initial.value) originalVisual = field.value
  if (field.errors.length || props.point.aligned || /(?<!\\)%/.test(value.value)) {
    message.value='此公式包含特殊排版，请在 LaTeX 中修改。'
    return switchMode(true)
  }
  if (props.point.existing) field.position = 0
  showContext(field)
  await nextTick()
  if (takeFocus && mount.value && !raw.value) focusFormula()
}
function switchMode(code:boolean) {
  if (field && code) window.mathVirtualKeyboard.hide()
  if (code) loading.value = false
  raw.value = code
  if (!code) message.value=''
  void nextTick(()=>{ if (code) input.value?.focus(); else void visual() })
}
onMounted(()=>switchMode(raw.value))
function insert(pattern:string) {
  focusFormula()
  field?.insert(pattern,{format:'latex',selectionMode:'placeholder'})
}
function paste(e:ClipboardEvent) {
  const text = e.clipboardData?.getData('text/plain')
  if (!text) return
  const parsed = unwrapMath(text)
  if (!parsed && (raw.value || !text.includes('\\'))) return
  e.preventDefault()
  e.stopPropagation()
  const tex = parsed?.tex || text.trim()
  if (!props.point.existing && props.point.block && parsed && !value.value) placement.value=parsed.placement
  if (raw.value && input.value) {
    const el = input.value
    el.setRangeText(tex,el.selectionStart,el.selectionEnd,'end')
    value.value = el.value
  } else if (!value.value || field?.getValue(field.selection) === field?.value) {
    value.value=tex
    void visual()
  } else field?.insert(tex,{format:'latex',mode:'math'})
}
async function copy() {
  try { await navigator.clipboard.writeText(value.value); toast.show('已复制公式') }
  catch { switchMode(true); await nextTick(); input.value?.select() }
}
function shortcut(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (!raw.value && field?.mode === 'latex') return
    event.preventDefault()
    if (keyboardHeight.value) {
      window.mathVirtualKeyboard.hide()
      return
    }
    event.stopPropagation()
    cancel()
  } else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
    event.preventDefault()
    event.stopPropagation()
    if (!event.repeat) save()
  }
}
function save() {
  if (issue.value || unchanged.value) return
  emit('save',value.value,placement.value)
}
function cancel() {
  if (!discard && value.value !== initial.value) {
    discard = true
    message.value='公式尚未保存。再次取消将放弃修改。'
  } else emit('close')
}
</script>

<style scoped>
.equation { width:min(580px,96vw); max-height:100%; }
.equation.wide {width:min(940px,96vw)}
.equation.wide .field :deep(math-field) {font-size:20px}
.remove {margin-right:auto;color:var(--danger-text)}
.options,.place,.structures,.switch {display:flex;align-items:center;}
.original {font-size:14px;color:var(--text-secondary);margin:0 0 12px;white-space:pre-wrap;overflow-wrap:anywhere;max-height:6em;overflow:auto}
.options {justify-content:space-between;margin-bottom:14px}
.switch {padding:3px;gap:2px;border-radius:8px;background:var(--bg-subtle)}
.switch button {border:0;cursor:pointer;padding:5px 12px;font-size:13px;border-radius:6px;background:none;color:var(--text-secondary)}
.switch button[aria-pressed=true] {background:var(--bg-elevated);color:var(--brand-text);box-shadow:0 1px 4px #0001}
.visual {border:1px solid var(--border-control);border-radius:9px;overflow:hidden}
.visual:focus-within {border-color:var(--brand-text)}
.structures {gap:1px;flex-wrap:wrap;padding:4px;background:var(--bg-subtle)}
.structures button {flex:1;padding:0;min-width:36px;height:42px;font-size:17px}
.structures button[aria-label="矩阵"] {font-size:12px}
.math-context {height:32px;display:flex;align-items:flex-start;padding-inline:8px}
.math-context button {font-size:12px;gap:5px;color:var(--brand-text);height:26px}
.math-context button span {font-weight:600;margin-right:4px}
.math-context kbd {font:inherit;font-size:11px;border:1px solid var(--border-control);border-radius:4px;padding:0 4px;color:var(--text-secondary)}
.field {height:104px;padding:5px 12px;display:flex;align-items:safe center;overflow:hidden auto}
.pending {font-size:20px;color:var(--text-secondary)}
.waiting {position:absolute;opacity:0;width:1px;height:1px;pointer-events:none}

.field :deep(math-field) {display:block;flex:none;width:100%;min-height:66px;padding:12px 2px;color:var(--text-primary);background:none;border:none;outline:none;font-size:24px;--caret-color:var(--brand-text);--contains-highlight-background-color:var(--brand-soft);--selection-background-color:var(--brand-soft)}
.field :deep(math-field)::part(menu-toggle) {display:none}
.place {gap:16px;flex-wrap:wrap;margin-top:15px;font-size:13px}
.place label {display:flex;gap:6px;align-items:center}
textarea {resize:vertical;line-height:1.6}
.preview {font-size:21px;text-align:center;overflow:auto;padding:16px 6px 5px}
[role=alert] {font-size:13px;line-height:1.5;color:var(--warning-text);margin-top:12px}
@media (max-height:600px) {
  .typing :is(.modal-header,.options,.structures,.place,.modal-footer) {display:none}
  .typing .modal-body {padding:4px}
  .typing .field {height:54px;padding:0 4px}
  .typing .field :deep(math-field) {min-height:40px;padding:2px;font-size:20px}
  .typing .math-context:empty {display:none}
}
@media (max-width:560px) {
  .structures button {flex-basis:15%;height:36px}
  .modal-header,.modal-body,.modal-footer {padding:12px 14px}
  .options {margin-bottom:10px}
  .field {padding:4px 6px;height:90px}
  .field :deep(math-field) {font-size:20px}
}
</style>
