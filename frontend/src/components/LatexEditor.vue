<template>
  <div class="editor-shell" @paste="handlePaste">
    <div v-if="choices && !choices.long" class="document-issue" role="alert">
      <span>同一处有两份修改</span>
      <button type="button" class="btn btn-outline btn-sm" @click="reopen('mine')">保留我的「{{ choices.mine }}」</button>
      <button type="button" class="btn btn-outline btn-sm" @click="reopen('other')">采用已保存的「{{ choices.other }}」</button>
    </div>
    <div v-else-if="connectionIssue" class="document-issue" role="status">
      <span>{{ connectionIssue }}</span>
      <template v-if="session?.dirty">
        <button type="button" class="btn btn-primary btn-sm" @click="review=true">查看草稿</button>
        <button type="button" class="btn btn-outline btn-sm" @click="session.downloadDraft()">下载草稿</button>
      </template>
      <button v-else type="button" class="btn btn-outline btn-sm" @click="reopen()">重新打开</button>
    </div>
    <Teleport to="body">
      <Transition name="fade">
        <div v-if="review && comparison" class="modal-backdrop" @click.self="review=false">
          <section class="modal-panel modal-lg draft-review" role="dialog" aria-modal="true" aria-label="查看草稿" v-dialog-focus="()=>review=false">
            <header class="modal-header">
              <h2 class="modal-title">{{ comparison.other===undefined ? '本页草稿' : '对比修改' }}</h2>
              <button class="btn btn-ghost btn-sm" @click="rawReview=!rawReview">{{ rawReview?'看正文':'看源码' }}</button>
              <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="review=false"><X :size="17"/></button>
            </header>
            <div class="modal-body draft-pair">
              <section><h3>我的草稿</h3>
                <PaperReading :source="comparison.mine" :position="comparison.position" :raw="rawReview"/>
              </section>
              <section v-if="comparison.other!==undefined"><h3>已保存的版本</h3>
                <PaperReading :source="comparison.other" :position="comparison.position" :raw="rawReview"/>
              </section>
            </div>
            <footer class="modal-footer">
              <button class="btn btn-ghost" @click="session?.downloadDraft()">下载草稿</button>
              <button v-if="choices?.long" class="btn btn-outline" @click="reopen('mine')">采用我的修改</button>
              <button class="btn btn-primary" @click="reopen('other')">留存草稿并打开已保存版</button>
            </footer>
          </section>
        </div>
      </Transition>
    </Teleport>
    <WritingPane :user-id="userId" :file-path="filePath" v-if="writing && ready" ref="paper" :source="content" :fragment="!!fragment"
      :editable="canEdit && !connectionIssue" :library="library" :reference-notes="referenceNotes" :project-id="projectId" :edit="editProse"
      @agent="emit('agent', $event)" @handoff="emit('handoff', $event)"
      @image="(file, insert) => emit('paste-image', file, insert)" @source="openSource" @cursor="setPoint" @follow="emit('follow')" @locate="(pos: number) => { setPoint(pos); emit('locate') }" @include="emit('include', $event)" @undo="undoWriting" @boundary="history?.stopCapturing()" />
    <Transition name="fade">
    </Transition>
    <div v-show="!writing" ref="mountEl" class="cm-host" />
  </div>
</template>

<script setup lang="ts">
import type { Library } from '../editor/references'
import WritingPane from './WritingPane.vue'
import type { SourceEdit } from '../editor/writing'
import PaperReading from './PaperReading.vue'
import { X } from 'lucide-vue-next'
import { useToast } from '../composables/useToast'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { EditorState, Compartment, Prec } from '@codemirror/state'
import { EditorView, keymap } from '@codemirror/view'
import { basicSetup } from 'codemirror'
import { indentWithTab } from '@codemirror/commands'
import * as Y from 'yjs'
import { openCollabSession, type CollabSession } from '../editor/collabSession'
import { yCollab, yUndoManagerKeymap } from 'y-codemirror.next'
import { latexAutocompletion, latexStreamLanguage, matchtexHighlightStyle } from '../editor/latexLanguage'

const props = defineProps<{
  writing?: boolean
  fragment?: boolean
  projectId: string
  filePath: string
  userName: string
  userId: number
  canEdit: boolean
  fontSize: number
  wordWrap: boolean
  bibKeys?: string[]
  library: Library
  referenceNotes?: string[]
}>()

const emit = defineEmits<{
  (e: 'main'): void
  (e: 'follow'): void
  (e: 'agent', fromSelection: boolean): void
  (e: 'handoff', location: string): void
  (e: 'locate'): void
  (e: 'source'): void
  (e: 'include', path: string): void
  (e: 'written'): void
  (e: 'file-invalidated'): void
  (e: 'cursor', info: { line: number; col: number }): void
  (e: 'sync-status', status: 'connecting' | 'synced' | 'offline'): void
  (e: 'modified'): void
  (e: 'content-change', content: string): void
  (e: 'paste-image', file: File, insert: (snippet: string, path: string) => boolean): void
}>()

const paper = ref<InstanceType<typeof WritingPane>>()
const content = ref('')
const ready = ref(false)
const toast = useToast()
const canUndo = ref(false)
const canRedo = ref(false)
let history: Y.UndoManager | null = null
const mountEl = ref<HTMLElement | null>(null)

let view: EditorView | null = null
let session: CollabSession | null = null
let sequence = 0
let detach = () => {}
const connectionIssue = ref('')
const accessCompartment = new Compartment()
const fontCompartment = new Compartment()
const wrapCompartment = new Compartment()

const PEER_COLORS = [
  { color: '#23477B', light: 'rgba(35, 71, 123, 0.16)' },
  { color: '#B85A1E', light: 'rgba(184, 90, 30, 0.16)' },
  { color: '#1B7A4A', light: 'rgba(27, 122, 74, 0.16)' },
  { color: '#7A3E9D', light: 'rgba(122, 62, 157, 0.16)' },
  { color: '#9A5B00', light: 'rgba(154, 91, 0, 0.16)' },
]

function buildTheme(fontSize: number) {
  return EditorView.theme({
    '&': {
      height: '100%',
      backgroundColor: 'var(--bg-surface)',
      color: 'var(--text-primary)',
      fontSize: `${fontSize}px`,
      fontFamily: 'var(--font-mono)',
    },
    '.cm-scroller': {
      overflow: 'auto',
      lineHeight: '1.62',
      fontFamily: 'var(--font-mono)',
    },
    '.cm-content': {
      padding: '12px 12px 64px 6px',
      minHeight: '100%',
      caretColor: 'var(--brand-text)',
    },
    '.cm-gutters': {
      backgroundColor: 'var(--bg-surface)',
      color: 'var(--text-tertiary)',
      borderRight: '1px solid var(--border-hairline)',
      paddingRight: '6px',
      paddingLeft: '4px',
      fontVariantNumeric: 'tabular-nums',
    },
    '.cm-activeLine': {
      backgroundColor: 'var(--bg-subtle)',
    },
    '.cm-activeLineGutter': {
      backgroundColor: 'transparent',
      color: 'var(--text-primary)',
      fontWeight: '600',
    },
    '.cm-selectionBackground, ::selection': {
      backgroundColor: 'var(--brand-soft) !important',
    },
    '.cm-cursor': {
      borderLeftColor: 'var(--brand-text)',
      borderLeftWidth: '2px',
    },
    '.cm-tooltip': {
      backgroundColor: 'var(--bg-elevated)',
      border: '1px solid var(--border-strong)',
      borderRadius: '8px',
      boxShadow: 'var(--shadow-elevated)',
      color: 'var(--text-primary)',
    },
    '.cm-tooltip-autocomplete ul li[aria-selected]': {
      backgroundColor: 'var(--brand-soft)',
      color: 'var(--brand-text)',
    },
    '.cm-ySelectionInfo': {
      padding: '1px 5px',
      borderRadius: '4px',
      fontSize: '11px',
      fontFamily: 'var(--font-sans)',
      fontWeight: '500',
      opacity: '0.95',
    },
  })
}

type Location = number | 'chapter' | {pos:number;match:string}
let pendingLine: Location | null = null

function teardown(keepPaper = false) {
  // Replacing the current file reconnects its Yjs session. Keep the writing
  // surface mounted so an unfinished table, equation or citation survives.
  if (!keepPaper) ready.value = false
  history = null
  canUndo.value = canRedo.value = false
  pendingLine = null
  sequence++
  detach()
  detach = () => {}
  view?.destroy()
  view = null
  session?.release(session.address.projectId===props.projectId && session.address.filePath!==props.filePath)
  session = null
}

function access(editable: boolean) {
  return [EditorState.readOnly.of(!editable), EditorView.editable.of(editable)]
}

async function setupEditor(resume?: { line: number; column: number; top: number; left: number; text: string }) {
  teardown(!!resume && props.writing)
  const seq = sequence
  connectionIssue.value = ''
  review.value=false
  rawReview.value=false
  if (!mountEl.value || !props.filePath) return
  emit('sync-status', 'connecting')
  let opened: CollabSession
  try {
    const requested = await openCollabSession({
      projectId: props.projectId, filePath: props.filePath, userId: props.userId,
      canEdit: props.canEdit,
    }, () => seq === sequence)
    if (!requested) return
    opened = requested
  } catch (e) {
    if (seq === sequence) {
      connectionIssue.value = e instanceof TypeError ? '网络中断，未能打开这一部分。' : e instanceof Error ? e.message : '无法打开文件'
      emit('sync-status', 'offline')
    }
    return
  }
  if (seq !== sequence) {
    if (opened !== session) opened.release()
    return
  }
  session = opened
  const { provider, text: ytext } = opened
  const undoManager = opened.history
  history = undoManager
  function updateHistory() {
    canUndo.value = undoManager.canUndo()
    canRedo.value = undoManager.canRedo()
  }
  updateHistory()
  undoManager.on('stack-item-added',updateHistory)
  undoManager.on('stack-item-popped',updateHistory)
  undoManager.on('stack-cleared',updateHistory)
  const palette = PEER_COLORS[props.userId % PEER_COLORS.length]
  provider.awareness.setLocalStateField('user', {
    name: props.userName || '本机用户',
    color: palette.color,
    colorLight: palette.light,
  })

  const statusChanged = (ev: { status: string }) => {
    if (ev.status === 'disconnected') emit('sync-status', 'offline')
    else if (ev.status === 'connecting') emit('sync-status', 'connecting')
  }
  const textChanged = () => {
    content.value = ytext.toString()
    emit('content-change', content.value)
  }
  const synced = (ok: boolean) => {
    if (ok) {
      view?.dispatch({ effects: accessCompartment.reconfigure(access(props.canEdit && !opened.conflict)) })
      emit('sync-status', opened.conflict?'offline':'synced')
      textChanged()
      const firstOpen = !ready.value
      ready.value = true
      if (pendingLine !== null) jumpToLine(pendingLine)
      else if (props.writing && !resume && firstOpen) {
        void nextTick(() => {
          // The project list can still own focus during the page transition.
          const active = document.activeElement
          if (!props.fragment && seq === sequence && !matchMedia('(pointer: coarse)').matches &&
              (active === document.body || active?.closest('.dash-page'))) paper.value?.jump(0)
        })
      }
      else if (resume && view) {
        const { line, column, top, left } = resume
        const doc = view.state.doc
        let row = doc.line(Math.min(line, doc.lines))
        if (resume.text.trim() && row.text !== resume.text) {
          const text = '\n'+doc.toString()+'\n'
          const exact = '\n'+resume.text+'\n'
          const found = text.indexOf(exact)
          if (found >= 0 && found === text.lastIndexOf(exact)) row = doc.lineAt(found)
        }
        const anchor = Math.min(row.from + column, row.to)
        view.dispatch({ selection: { anchor } })
        if (props.writing) void nextTick(() => {
          if (!document.querySelector('[role="dialog"]') && !paper.value?.composing) paper.value?.jump(anchor)
        })
        else view.requestMeasure({ read: () => null, write: (_, editor) => editor.scrollDOM.scrollTo(left, top) })
      }
      resume = undefined
    }
  }
  const invalidated = () => {
    if (!opened.conflict) return
    connectionIssue.value = opened.conflict
    view?.dispatch({ effects: accessCompartment.reconfigure(access(false)) })
    emit('sync-status', 'offline')
    emit('file-invalidated')
    // y-websocket emits connection-close before resetting its socket. Dispose
    // after that callback returns to avoid re-entering its disconnect handler.
    if (!opened.dirty && opened.conflict === '文件已被替换或恢复' && view) {
      const head = view.state.selection.main.head
      const line = view.state.doc.lineAt(head)
      const position = { line: line.number, column: head - line.from, text: line.text,
        top: view.scrollDOM.scrollTop, left: view.scrollDOM.scrollLeft }
      queueMicrotask(() => { if (sequence === seq) void setupEditor(position) })
    }
  }
  const unwatch=watch(()=>opened.conflict,issue=>{if(issue && provider.synced) invalidated()},{immediate:true})
  provider.on('status', statusChanged)
  provider.on('sync', synced)
  provider.on('connection-close', invalidated)
  const modified = () => {
    textChanged()
    if (ready.value || opened.dirty) emit('modified')
  }
  ytext.observe(modified)
  detach = () => {
    unwatch()
    provider.off('status', statusChanged)
    provider.off('sync', synced)
    provider.off('connection-close', invalidated)
    ytext.unobserve(modified)
    undoManager.stopCapturing()
    undoManager.off('stack-item-added',updateHistory)
    undoManager.off('stack-item-popped',updateHistory)
    undoManager.off('stack-cleared',updateHistory)
  }

  const state = EditorState.create({
    doc: ytext.toString(),
    extensions: [
      basicSetup,
      latexStreamLanguage,
      matchtexHighlightStyle,
      latexAutocompletion(() => props.bibKeys || []),
      keymap.of([indentWithTab]),
      Prec.highest(keymap.of(['b', 'i'].map(key => ({
        key: 'Mod-' + key,
        run: () => {
          wrapSelection(key === 'b' ? '\\textbf{' : '\\textit{', '}')
          return true
        },
      })))),
      yCollab(ytext, provider.awareness, { undoManager }),
      Prec.highest(keymap.of(yUndoManagerKeymap)),
      accessCompartment.of(access(props.canEdit && (provider.synced || opened.dirty) && !opened.conflict)),
      fontCompartment.of(buildTheme(props.fontSize)),
      wrapCompartment.of(props.wordWrap ? EditorView.lineWrapping : []),
      EditorView.updateListener.of((update) => {
        if (update.selectionSet || update.docChanged) {
          const head = update.state.selection.main.head
          const line = update.state.doc.lineAt(head)
          emit('cursor', { line: line.number, col: head - line.from + 1 })
        }
      }),
    ],
  })

  view = new EditorView({
    state,
    parent: mountEl.value,
  })
  textChanged()
  if (opened.conflict) invalidated()
  else if (provider.synced) synced(true)
  else if (opened.dirty && !provider.wsconnected) emit('sync-status', 'offline')
}

const review=ref(false)
const rawReview=ref(false)
const comparison=computed(()=>review.value && session?.dirty && session.comparison)
const choices=computed(()=>connectionIssue.value ? session?.choices : undefined)
function reopen(pick?:'mine'|'other') {
  if (session) {
    if (session.dirty && !pick) return
    if (!session.resolve(pick==='mine')) return
    const old = session
    teardown()
    old.destroy()
  }
  void setupEditor()
}

function canCompile() {
  return !!session && session.provider.synced && !session.conflict && !connectionIssue.value
}

function isEditorAlignedWithDoc() {
  if (!view || !session) return true
  return view.state.doc.toString() === session.text.toString()
}

function editProse(expected: string, changes: SourceEdit[]) {
  if (!view || view.state.readOnly || expected !== view.state.doc.toString() || !isEditorAlignedWithDoc()) {
    toast.show('原稿已变化，本次修改未保存。请复制改动后重新打开。', { tone: 'warning' })
    return false
  }
  const discrete = changes.length > 1 || /^\s*\\(?:chapter|(?:sub){0,2}section)\b/.test(changes[0].insert)
  if (discrete) history?.stopCapturing()
  view.dispatch({ changes, userEvent: 'input.type' })
  if (discrete) history?.stopCapturing()
  emit('written')
  return true
}

function undoWriting(redo: boolean) {
  if (!view || view.state.readOnly || !history) return
  if (redo ? history.redo() : history.undo()) emit('written')
}

function setPoint(pos: number) {
  if (!view || pos > view.state.doc.length) return
  const line = view.state.doc.lineAt(pos)
  if (view.state.selection.main.head !== pos) view.dispatch({ selection: { anchor: pos } })
  emit('cursor', { line: line.number, col: pos - line.from + 1 })
}

function openSource(pos: number) {
  setPoint(pos)
  emit('source')
}

watch(() => props.writing, async writing => {
  await nextTick()
  if (!view) return
  const pos = view.state.selection.main.head
  if (writing) paper.value?.jump(pos, true)
  else {
    view.requestMeasure()
    view.focus()
    view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'center' }) })
  }
})

function handlePaste(ev: ClipboardEvent) {
  if (props.writing) return
  if (!props.canEdit) return
  const items = ev.clipboardData?.items
  if (!items) return
  for (const item of Array.from(items)) {
    if (item.type.startsWith('image/')) {
      const file = item.getAsFile()
      if (file && session && view) {
        ev.preventDefault()
        const original = session
        const position = Y.createRelativePositionFromTypeIndex(original.text, view.state.selection.main.to, -1)
        emit('paste-image', file, snippet => {
          if (!view || session !== original || view.state.readOnly) return false
          const point = Y.createAbsolutePositionFromRelativePosition(position, original.doc)
          if (!point) return false
          view.dispatch({ changes: { from: point.index, insert: snippet } })
          return true
        })
        return
      }
    }
  }
}

function wrapSelection(before: string, after: string) {
  if (!view || view.state.readOnly) return
  const { from, to } = view.state.selection.main
  const text = view.state.sliceDoc(from, to)
  view.dispatch({
    changes: { from, to, insert: before + text + after },
    selection: { anchor: from + before.length + text.length },
    scrollIntoView: true,
  })
  view.focus()
}

function insertSnippet(snippet: string) {
  if (!view || view.state.readOnly) return
  const sel = view.state.selection.main
  view.dispatch({
    changes: { from: sel.to, insert: snippet },
    selection: { anchor: sel.to + snippet.length },
    scrollIntoView: true,
  })
  view.focus()
}

function jumpToLine(lineNo: Location) {
  if (!view || !session?.provider.synced) {
    pendingLine = lineNo
    return
  }
  pendingLine = null
  if (typeof lineNo!=='number') {
    const seq=sequence
    void nextTick(()=>{
      if (seq!==sequence) return
      if (lineNo==='chapter') return paper.value?.startChapter()
      if (!paper.value?.jump(lineNo.pos,true,lineNo.match))
        toast.show('这段文字已变化，请重新查找')
    })
    return
  }
  const clamped = Math.max(1, Math.min(lineNo, view.state.doc.lines))
  const line = view.state.doc.line(clamped)
  if (props.writing) {
    void nextTick(() => {
      if (props.writing) paper.value?.jump(line.from, true)
    })
    return
  }
  view.focus()
  view.dispatch({
    selection: { anchor: line.from },
    effects: EditorView.scrollIntoView(line.from, { y: 'center' }),
  })
  const seq = sequence
  requestAnimationFrame(() => {
    if (!view || seq !== sequence) return
    const coords = view.coordsAtPos(line.from)
    if (coords) {
      const scroller = view.scrollDOM
      const rect = scroller.getBoundingClientRect()
      const offset = coords.top - rect.top - rect.height / 3
      if (Math.abs(offset) > 40) {
        scroller.scrollTop += offset
      }
    }
  })
}

function getCursorLocation() {
  if (!view) return { line: 1, col: 1, offset:0 }
  const head = view.state.selection.main.head
  const line = view.state.doc.lineAt(head)
  return { line: line.number, col: head - line.from + 1, offset:head }
}

defineExpose({ addSection:()=>paper.value?.addSection(), get paragraphStyle(){return paper.value?.paragraphStyle}, openStyles:(button:HTMLElement)=>paper.value?.openStyles(button), canUndo, canRedo, undoWriting, formula: () => paper.value?.formula(), table: () => paper.value?.table(), image: () => paper.value?.image(), cite: () => paper.value?.cite(),
  get sections() { return paper.value?.sections },
  openSection:(at:number,button:HTMLElement)=>paper.value?.openSection(at,button),
  focusWriting: () => paper.value?.focusWriting(),
  composing: () => !!paper.value?.composing || !!view?.composing,
  wrapSelection, insertSnippet, jumpToLine, getCursorLocation, canCompile, isEditorAlignedWithDoc })

watch(
  () => [props.projectId, props.filePath, props.canEdit],
  () => setupEditor()
)

watch(
  () => props.fontSize,
  (sz) => {
    view?.dispatch({ effects: fontCompartment.reconfigure(buildTheme(sz)) })
  }
)

watch(
  () => props.wordWrap,
  (wrap) => {
    view?.dispatch({
      effects: wrapCompartment.reconfigure(wrap ? EditorView.lineWrapping : []),
    })
  }
)

onMounted(() => setupEditor())
onBeforeUnmount(() => teardown())
</script>

<style scoped>
.editor-shell {
  height: 100%;
  width: 100%;
  overflow: hidden;
  background: var(--bg-surface);
  display: flex;
  flex-direction: column;
}

.draft-review {width:min(1020px,96vw)}
.draft-review h2 {flex:1}
.draft-pair {display:flex;flex-wrap:wrap;gap:16px}
.draft-pair section {flex:1 1 320px;min-width:0}
.draft-pair h3 {font-size:13px;margin-bottom:8px}
.draft-pair .reading {height:48vh}
.draft-review footer {flex-wrap:wrap}
@media(max-width:740px){.draft-pair .reading{height:25vh}}
.document-issue { background:var(--brand-soft);color:var(--brand-text);font-size:13px;flex-wrap:wrap;display: flex; align-items: center; gap: 8px; padding: 6px 12px; }
.cm-host {
  flex: 1;
  min-height: 0;
  width: 100%;
}
</style>
