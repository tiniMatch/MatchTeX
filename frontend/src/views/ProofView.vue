<template>
  <main class="review">
    <header>
      <RouterLink class="btn btn-ghost btn-sm" :to="editor"><ChevronLeft :size="16" />返回</RouterLink>
      <strong class="truncate">{{ review?.title }}</strong>
      <button v-if="review" class="btn btn-ghost btn-sm toggle" @click="showChanges = !showChanges">
        {{ showChanges ? '看修改稿' : '看改动' }}
      </button>
      <div v-if="review?.original_build" class="compare" role="group" aria-label="比较成稿">
        <button type="button" :aria-pressed="edition?.id === review.original_build" @click="show(review.original_build)">原稿</button>
        <button type="button" :aria-pressed="edition?.id === proof" @click="show(proof)">修改稿</button>
      </div>
      <button v-if="review" class="btn btn-primary btn-sm" :disabled="edition?.id !== proof || requested !== proof || applying || !!error" @click="apply">
        {{ applying ? '正在采用…' : '采用修改' }}
      </button>
    </header>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <section v-if="review" :class="{ changes: showChanges }">
      <aside>
        <h2>修改稿<span>原稿未变</span></h2>
        <p>{{ review.changes.length ? '采用后将同时更新论文和 PDF，可从历史版本恢复。' : '原稿没有改动，采用后只更新 PDF。' }}</p>
        <p v-for="note in review.reference_notes" :key="note" class="reference-note">{{ note }}</p>
        <details v-if="review.issues.length" class="issues" open>
          <summary>有 {{ review.issues.length }} 条排版提示</summary>
          <p v-for="(issue, i) in review.issues" :key="i">{{ issue.message }}</p>
        </details>
        <details v-else-if="review.warnings">
          <summary>查看 {{ review.warnings }} 条排版提示</summary>
          <p v-for="(message, i) in review.messages" :key="i">{{ message }}</p>
          <p v-if="review.warnings > review.messages.length">仅列出前 {{ review.messages.length }} 条。</p>
        </details>
        <div v-if="documents.length" class="changes-head">
          <h3>改动详情</h3>
          <button class="btn btn-ghost btn-xs" :aria-pressed="raw" @click="raw=!raw">{{ raw ? '看文字' : '看源码' }}</button>
        </div>
        <details v-for="file in shown" :key="file.path"
          :open="documents.length === 1 && !!file.lines && file.lines.length <= 24">
          <summary>{{ file.path }}<span v-if="file.added">新增</span></summary>
          <p v-if="!file.lines">仅显示文件名，请向 Agent 确认具体内容。</p>
          <template v-else>
            <div v-for="(line, i) in file.lines" :key="i" class="line" :class="{ old: !line.after, mono:raw }">
              <button v-if="line.after" :id="file.path + ':' + line.after" data-tip="在修改稿中定位" @click="locate(file.path, line.after)">{{ raw ? '+ '+line.after : '改为' }}<MapPin v-if="!raw" :size="11"/></button>
              <span v-else>{{ raw ? '− '+line.before : '原文' }}</span>
              <div v-if="!line.text.trim()" class="blank">空行</div>
              <div v-else-if="line.focus">{{ line.text.slice(0, line.focus.a) }}<mark>{{ line.text.slice(line.focus.a, line.focus.b) }}</mark>{{ line.text.slice(line.focus.b) }}</div>
              <div v-else>{{ line.text }}</div>
            </div>
          </template>
        </details>
        <details v-if="pictures.length">
          <summary>图片 · {{ pictures.length }}</summary>
          <p v-for="file in pictures" :key="file.path">{{ file.added ? '新增' : '更新' }} · {{ file.path }}</p>
        </details>
      </aside>
      <PdfPreview ref="pdf" :proof="proof" :project-id="id" :build-id="requested" :edition="edition"
        :can-edit="false" @displayed="edition = { id: $event }" @inverse-sync="source" />
    </section>
    <p v-else-if="!error" role="status">正在打开修改稿…</p>
  </main>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ChevronLeft, MapPin } from 'lucide-vue-next'
import { changedRange } from '../editor/writing'
import { api, ApiError } from '../api'
import type { PdfEdition } from '../types'
import { useToast } from '../composables/useToast'
import PdfPreview from '../components/PdfPreview.vue'

const route = useRoute()
const router = useRouter()
const id = String(route.params.id)
const proof = String(route.params.proof)
const requested = ref(proof)
function show(build: string) {
  requested.value = build
  showChanges.value = false
}
const editor = '/p/' + id
const toast = useToast()
const review = ref<Awaited<ReturnType<typeof api.reviewProof>>>()
const imagePath = /\.(?:png|jpe?g|webp|gif|tiff?)$/i
const pictures = computed(() => review.value?.changes.filter(file => imagePath.test(file.path)) || [])
const documents = computed(() => review.value?.changes.filter(file => !imagePath.test(file.path)) || [])
const pdf = ref<InstanceType<typeof PdfPreview>>()
const edition = ref<PdfEdition | null>(null)
const error = ref('')
const applying = ref(false)
const showChanges = ref(false)

const raw=ref(false)
// Condense a pair only when the command is unchanged. Formatting changes
// must never become two identical sentences in the review.
const shown=computed(()=>documents.value.map(file=>{
  const lines=file.lines?.map(line=>({...line}))
  if (!lines) return file
  for (let i=1;i<lines.length;i++) {
    const old=lines[i-1], next=lines[i]
    if (!old.before || old.before!==next.after) continue
    if (!raw.value && file.path.endsWith('.tex')) {
      const command=/^\s*\\(title|author|date|chapter|section|subsection|subsubsection|caption)\*?\{([^{}\\]+)\}$/
      const l=command.exec(old.text), r=command.exec(next.text)
      if (l && r && old.text.slice(0,old.text.indexOf('{'))===next.text.slice(0,next.text.indexOf('{'))) {
        old.text=l[2]
        next.text=r[2]
      }
    }
    const {a,b,c}=changedRange(old.text,next.text)
    if (a || b<old.text.length) {
      old.focus={a,b}
      next.focus={a,b:c}
    }
  }
  return {...file,lines}
}))
api.reviewProof(id, proof).then(data => {
  review.value = data
}).catch(e => error.value = e.message)

async function locate(file: string, line: number) {
  try {
    if (edition.value?.id !== proof || requested.value !== proof) {
      toast.show('切到修改稿后可定位改动')
      return
    }
    const [hit] = await api.synctexForward(id, proof, file, line)
    if (hit && edition.value?.id === proof) {
      showChanges.value = false
      await nextTick()
      pdf.value?.scrollToSyncTarget(hit)
      return
    }
  } catch {}
  toast.show('此行没有对应的排版位置')
}

async function source(point: { page: number; x: number; y: number }) {
  try {
    if (edition.value?.id !== proof) return toast.show('在修改稿上双击可定位改动')
    const hit = await api.synctexInverse(id, proof, point.page, point.x, point.y)
    if (hit) {
      const button = document.getElementById(hit.file + ':' + hit.line)
      if (!button) return toast.show(hit.file + ' · 第 ' + hit.line + ' 行')
      showChanges.value = true
      button.closest('details')!.open = true
      await nextTick()
      button.focus()
      button.scrollIntoView({ block: 'center' })
      return
    }
  } catch {}
  toast.show('此处没有对应的源文件位置')
}

async function apply() {
  applying.value = true
  try {
    await api.applyProof(id, proof)
    toast.show('已采用修改', { tone: 'success' })
    await router.replace(editor + '?mode=write')
  } catch (e) {
    if (e instanceof ApiError && [404, 409].includes(e.status)) error.value = e.message
    else toast.show((e as Error).message, { tone: 'danger' })
  } finally {
    applying.value = false
  }
}
</script>

<style scoped>
.compare { display:flex; gap:2px; padding:3px; background:var(--bg-subtle); border-radius:8px; }
.compare button { padding:5px 10px; border:0; border-radius:6px; background:none; font:500 13px var(--font-sans); color:var(--text-secondary); cursor:pointer; }
.compare button[aria-pressed=true] { background:var(--bg-surface); color:var(--brand-text); box-shadow:0 1px 3px #0001; }
.changes-head {display:flex;align-items:center;justify-content:space-between;margin-top:20px}
h3 { margin:0; font-size:13px; color:var(--text-secondary); }
.reference-note { color:var(--warning-text); overflow-wrap:anywhere; }
.review { display: flex; flex-direction: column; height: 100%; background: var(--bg-surface); }
header { display: flex; align-items: center; gap: 12px; padding: 10px 16px; border-bottom: 1px solid var(--border-hairline); }
strong { font-size: 14px; flex: 1; }
section { flex: 1; display: grid; grid-template-columns: clamp(300px, 34vw, 520px) minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); min-height: 0; }
aside { overflow: auto; padding: 22px 18px; border-right: 1px solid var(--border-hairline); overflow-wrap: anywhere; }
h2 { margin: 0; font-size: 18px; }
h2 span, summary span { font: 12px var(--font-sans); color: var(--brand-text); background: var(--brand-soft); margin-left: 10px; padding: 3px 6px; border-radius: 4px; }
p { margin: 8px 0 16px; color: var(--text-secondary); font-size: 13px; line-height: 1.65; }
.review > p { padding: 8px 20px; margin: 0; }
.error { background: var(--danger-soft); color: var(--danger-text); }
details { margin-bottom: 14px; font-size: 13px; }
summary { padding: 9px 0; font-weight: 600; cursor: pointer; }
.issues { color: var(--warning-text); }
.blank {color:var(--text-secondary);font-size:12px}
.line:not(.mono) {font:14px/1.8 var(--font-sans);padding-block:8px}
.line button svg {margin-inline:2px}
.line { font-family: var(--font-mono); display: grid; grid-template-columns: 62px minmax(0,1fr); white-space: pre-wrap; line-height: 1.6; font-size: 12px; padding: 5px 8px 5px 0; background: var(--success-soft); }
.line mark { background: color-mix(in srgb, var(--success-text) 21%, transparent); color: inherit; font-weight: 650; }
.line.old mark { background: color-mix(in srgb, var(--danger-text) 20%, transparent); }
.line.old { background: var(--danger-soft); }
.line span, .line button { text-align: center; padding:2px; font-size:12px; color: var(--danger-text); align-self: start; }
.line button { border: none; background: transparent; cursor: pointer; color: var(--success-text); font-family:inherit; }
.line button:hover { text-decoration: underline; text-underline-offset: 3px; }
.line button:focus { outline: 2px solid var(--brand-text); }
.toggle { display: none; }
@media (max-width: 720px) {
  header { padding: 8px; gap: 3px; }
  .compare button { padding-inline:6px; }
  strong { min-width:0; }
  .toggle { display: inline-flex; }
  section { grid-template-columns: minmax(0, 1fr); }
  section:not(.changes) aside, .changes :deep(.pdf-pane) { display: none; }
}
</style>
