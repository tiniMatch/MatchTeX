<template>
  <div class="pdf-pane">
    <div v-if="!pageCount" class="pdf-toolbar"><span class="preview-title">成稿预览</span></div>
    <div v-else class="pdf-toolbar">
      <div class="pdf-tool-group">
        <label class="page-indicator tabular" data-tip="输入 PDF 页码，回车跳转">
          <input type="text" inputmode="numeric" aria-label="跳转到 PDF 页" :disabled="!pageCount || loading"
            :size="Math.max(2, String(pageCount).length)" :value="pageInput ?? currentPage"
            @focus="($event.target as HTMLInputElement).select()" @click="($event.target as HTMLInputElement).select()"
            @input="pageInput = ($event.target as HTMLInputElement).value"
            @keydown.enter.prevent="jumpPage" @keydown.esc.prevent="cancelPage" @blur="pageInput = null" />
          / {{ pageCount || '—' }}
        </label>
        <span v-if="status" class="edition" :class="{ current: edition?.current }" :data-tip="edition?.time ? '生成时间 '+edition.time : undefined" role="status">{{ status }}</span>
      </div>
      <div class="pdf-tool-group">
        <button class="btn btn-ghost btn-icon" data-tip="缩小" aria-label="缩小" :disabled="!pageCount || loading" @click="zoomBy(-0.15)">
          <ZoomOut :size="15" :stroke-width="1.75" />
        </button>
        <span class="zoom-label tabular">{{ Math.round(scale * 100) }}%</span>
        <button class="btn btn-ghost btn-icon" data-tip="放大" aria-label="放大" :disabled="!pageCount || loading" @click="zoomBy(0.15)">
          <ZoomIn :size="15" :stroke-width="1.75" />
        </button>
        <button class="btn btn-ghost btn-sm" :disabled="!pageCount || loading" @click="fitWidth">适应宽度</button>
        <button class="btn btn-ghost btn-icon" :disabled="!displayed || edition?.expired"
          data-tip="复制此页链接" :aria-label="`复制 PDF 第 ${currentPage} 页链接`" @click="copyPage">
          <Link2 :size="15" />
        </button>
        <button
          v-if="!proof && buildId && !edition?.expired && edition?.backup !== false"
          class="btn btn-ghost btn-sm backup" :disabled="!edition?.backup"
          data-tip="备份预览版本，含 PDF、源文件和全部资料" aria-label="备份此版（含源码和全部资料）"
          @click="emit('backup')"
        >
          <Archive :size="15" :stroke-width="1.75" /><span>{{ edition?.current===false ? '备份旧版' : '备份此版' }}</span>
        </button>
        <a
          v-if="buildId && !edition?.expired"
          :aria-disabled="!edition"
          class="btn btn-ghost btn-icon"
          :href="edition ? pdfInlineUrl : undefined"
          target="_blank"
          rel="noopener"
          data-tip="在浏览器新标签页打开 PDF"
          aria-label="在浏览器新标签页打开 PDF"
        >
          <ExternalLink :size="15" :stroke-width="1.75" />
        </a>
      </div>
    </div>

    <!-- L4 持久错误条（§3 #11 Banner 平滑展开收起，不因条件卸载吃掉退场动画） -->
    <div
      class="collapsible"
      :data-open="bannerVisible"
      :aria-hidden="!bannerVisible"
    >
      <div class="collapsible-inner">
        <div class="pdf-error-banner" role="alert">
          <AlertCircle :size="15" :stroke-width="1.9" class="err-ic" />
          <span class="pdf-err-text">{{ lastBannerText }}</span>
          <button
            v-if="lastBannerKind === 'compile'"
            class="btn btn-danger-soft btn-sm err-action"
            :tabindex="bannerVisible ? 0 : -1"
            @click="$emit('open-logs')"
          >
            查看日志
          </button>
          <button
            v-else
            class="btn btn-danger-soft btn-sm err-action"
            :tabindex="bannerVisible ? 0 : -1"
            @click="reloadPdf()"
          >
            重试加载
          </button>
        </div>
      </div>
    </div>

    <div ref="stageEl" class="pdf-stage" @scroll="handleScroll">
      <div v-if="!buildId && !loading" class="pdf-empty">
        <FileText :size="44" :stroke-width="1.4" class="empty-ic" />
        <div v-if="compiling || !canEdit || proof" class="empty-title">{{ compiling ? '正在生成预览…' : '尚未生成预览' }}</div>
        <button v-else class="btn btn-tinted btn-sm" @click="$emit('trigger-compile')">
          {{ compileErrorSummary ? '重新排版' : writing ? '生成预览' : '立即编译' }}
        </button>
      </div>

      <div v-else-if="loadError && !pageCount" class="pdf-empty">
        <AlertCircle :size="40" :stroke-width="1.5" class="err-ic" />
        <div class="empty-title">{{ loadError }}</div>
        <button class="btn btn-outline btn-sm" @click="reloadPdf()">重试加载</button>
      </div>

      <div v-else class="pages-col">
        <div
          v-for="p in pageCount"
          :key="p"
          :data-page="p"
          class="pdf-page-card"
          @dblclick="handlePageDblClick(p, $event)"
        >
          <div class="pdf-sheet" :style="sheets[p - 1]" />
          <div
            v-if="highlight && highlight.page === p"
            class="synctex-band"
            :style="{ top: `${highlight.yPx}px` }"
          />
        </div>
      </div>
    </div>
  </div>
  <ActionDialog :open="!!manualLink" mode="prompt" title="复制此页链接"
    description="请手动复制已选中的链接。仅有项目权限的人可打开。"
    :initial-value="manualLink" confirm-text="完成" @confirm="manualLink = ''" @cancel="manualLink = ''" />
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { AlertCircle, Archive, Link2, ExternalLink, FileText, ZoomIn, ZoomOut } from 'lucide-vue-next'
import type * as pdfjsLib from 'pdfjs-dist'
import { openPdf } from '../editor/pdf'
import type { PdfEdition, SyncTexPdfTarget } from '../types'
import ActionDialog from './ActionDialog.vue'
import { useToast } from '../composables/useToast'

const props = defineProps<{
  writing?: boolean
  proof?: string
  projectId: string
  buildId: string | null
  canEdit: boolean
  edition: PdfEdition | null
  compileErrorSummary?: string | null
  compiling?: boolean
}>()

const emit = defineEmits<{
  (e: 'displayed', id: string): void
  (e: 'backup'): void
  (e: 'open-logs'): void
  (e: 'trigger-compile'): void
  (e: 'inverse-sync', payload: { page: number; x: number; y: number }): void
}>()

const stageEl = ref<HTMLElement | null>(null)
const sheets = ref<Array<{ width: string; height: string }>>([])
const pageCount = computed(() => sheets.value.length)
const displayed = computed(() => props.edition?.id)
const status = computed(() => {
  if (props.proof && displayed.value) return displayed.value === props.proof ? '修改稿' : '原稿'
  if (props.edition?.expired) return '此版已清理'
  if (props.edition?.current === false) {
    if (props.compileErrorSummary) return '保留上一版'
    if (props.compiling || loading.value) return '上一版 · 更新中'
    return '预览待更新'
  }
  if (props.edition?.current === null) return '版本未确认'
  if (props.edition?.current && !props.proof) return '最新版'
  return ''
})
const currentPage = ref(1)
const pageInput = ref<string | null>(null)
function cancelPage(e: KeyboardEvent) {
  pageInput.value = null
  ;(e.target as HTMLInputElement).blur()
}
function jumpPage(e: KeyboardEvent) {
  const input = e.target as HTMLInputElement
  const value = input.value.normalize('NFKC').trim()
  const n = Number(value)
  if (!/^\d+$/.test(value) || n < 1 || !cards[n-1]) {
    input.select()
    toast.show('请输入 1 到 ' + pageCount.value + ' 之间的页码')
    return
  }
  if (stageEl.value) stageEl.value.scrollTop = cards[n-1].offsetTop
  handleScroll()
  cancelPage(e)
}

const toast = useToast()
const initialLink = new URLSearchParams(location.search)

const manualLink = ref('')
async function copyPage() {
  if (!displayed.value) return
  const page = currentPage.value
  const path = props.proof && props.proof !== displayed.value ? '/p/' + props.projectId : location.pathname
  const link = new URL(path, location.origin)
  link.searchParams.set('build', displayed.value)
  link.searchParams.set('page', String(page))
  try {
    await navigator.clipboard.writeText(link.href)
    toast.show(`已复制 PDF 第 ${page} 页链接，仅有项目权限的人可打开`)
  } catch {
    manualLink.value = link.href
  }
}

const scale = ref(1.15)
const loading = ref(false)
const loadError = ref('')
const highlight = ref<{ page: number; yPx: number } | null>(null)
const lastBannerText = ref('')
const lastBannerKind = ref<'compile' | 'load'>('compile')

const bannerVisible = computed(() => !!(props.compileErrorSummary || (loadError.value && pageCount.value)))

watch(
  [() => props.compileErrorSummary, loadError, pageCount],
  ([compileErr, pdfErr, pages]) => {
    if (compileErr) {
      lastBannerText.value = compileErr
      lastBannerKind.value = 'compile'
    } else if (pdfErr && pages) {
      lastBannerText.value = pdfErr
      lastBannerKind.value = 'load'
    }
  },
  { immediate: true }
)

let cards: HTMLElement[] = []
let currentPdfDoc: pdfjsLib.PDFDocumentProxy | null = null
let pending: pdfjsLib.PDFDocumentLoadingTask | null = null
let observer: IntersectionObserver | null = null
let renderSeq = 0
let highlightTimer: number | null = null
let shownScale = 1.15
let fitLimit = 1.15 // Zero means the reader picked a manual zoom.
let resizeTimer: number | undefined
let resizeObserver: ResizeObserver

function fittedScale(width: number) {
  const available = stageEl.value?.clientWidth || window.innerWidth
  return Math.max(0.35, Math.min(fitLimit, +((available - 40) / width).toFixed(2)))
}

function buildPdfUrl(id: string) {
  if (id === props.proof) return '/api/projects/' + encodeURIComponent(props.projectId) + '/proofs/' + encodeURIComponent(id) + '/pdf'
  return '/api/projects/' + encodeURIComponent(props.projectId) + '/pdf?build_id=' + encodeURIComponent(id)
}
const pdfInlineUrl = computed(() => displayed.value ? buildPdfUrl(displayed.value) : '')

async function paint(page: pdfjsLib.PDFPageProxy, zoom: number) {
  const canvas = document.createElement('canvas')
  const viewport = page.getViewport({ scale: zoom })
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  canvas.width = Math.ceil(viewport.width * dpr)
  canvas.height = Math.ceil(viewport.height * dpr)
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('无法绘制 PDF')
  ctx.scale(dpr, dpr)
  await page.render({ canvasContext: ctx, viewport }).promise
  canvas.className = 'pdf-canvas'
  return canvas
}

// Keep canvases only near the viewport. Never paint an old request into a new document.
function mountPages(pages: pdfjsLib.PDFPageProxy[], prepared: Map<number, HTMLCanvasElement>, zoom: number) {
  const visible = new Set<Element>()
  const watchPages = new IntersectionObserver(entries => {
    if (watchPages !== observer) return
    for (const entry of entries) {
      const el = entry.target
      const slot = el.firstElementChild!
      if (!entry.isIntersecting) {
        visible.delete(el)
        slot.replaceChildren()
        continue
      }
      visible.add(el)
      if (slot.childElementCount) continue
      const p = Number((el as HTMLElement).dataset.page)
      paint(pages[p - 1], zoom).then(canvas => {
        if (watchPages === observer && visible.has(el)) slot.replaceChildren(canvas)
      }).catch(() => {
        if (watchPages === observer) loadError.value = '部分页面未能显示，请重试'
      })
    }
  }, { root: stageEl.value, rootMargin: '800px 0px' })
  observer = watchPages
  cards = Array.from(stageEl.value!.querySelectorAll<HTMLElement>('.pdf-page-card'))
  cards.forEach((el, i) => {
    const canvas = prepared.get(i + 1)
    const slot = el.firstElementChild!
    if (canvas) slot.replaceChildren(canvas)
    else slot.replaceChildren()
    watchPages.observe(el)
  })
}

// Swap only once the visible replacement pages have been painted off screen.
async function reloadPdf(zoomOnly = false) {
  const id = zoomOnly ? displayed.value : props.buildId
  if (!id) return
  const seq = ++renderSeq
  loading.value = true
  if (!zoomOnly) loadError.value = ''
  let pdf = currentPdfDoc
  try {
    if (!zoomOnly) {
      void pending?.destroy()
      pending = openPdf(buildPdfUrl(id))
      pdf = await pending.promise
      if (seq !== renderSeq) return
      pending = null
    }
    if (!pdf) return
    const pages = await Promise.all(Array.from({ length: pdf.numPages }, (_, i) => pdf!.getPage(i + 1)))
    if (seq !== renderSeq) return
    const stage = stageEl.value!
    if (fitLimit) scale.value = fittedScale(pages[0].getViewport({ scale: 1 }).width)
    const zoom = scale.value
    const sizes = pages.map(page => {
      const vp = page.getViewport({ scale: zoom })
      return { width: vp.width + 'px', height: vp.height + 'px' }
    })
    const prepared = new Map<number, HTMLCanvasElement>()
    // A page number is meaningful only within the edition it was copied from.
    const linked = !currentPdfDoc && initialLink.has('page')
    const page = Number(initialLink.get('page'))
    const jump = linked && initialLink.get('build') === id && Number.isInteger(page) && page >= 1 && page <= pages.length
    // Account for scrolling while a new document was loading.
    while (seq === renderSeq) {
      const focus = jump ? page : Math.min(currentPage.value, pages.length)
      const radius = Math.max(1, Math.ceil(stage.clientHeight / parseFloat(sizes[focus - 1].height)))
      const first = Math.max(1, focus - 1)
      const last = Math.min(pages.length, focus + radius)
      let changed = false
      for (let p = first; p <= last; p++) {
        if (prepared.has(p)) continue
        prepared.set(p, await paint(pages[p - 1], zoom))
        if (seq !== renderSeq) return
        changed = true
      }
      if (!changed) break
    }
    if (seq !== renderSeq) return
    const oldDoc = currentPdfDoc
    // Zoom around the current reading position. A new compile, in contrast,
    // keeps the exact scroll offset even when the document has been reflowed.
    const anchor = zoomOnly && stage.scrollTop > 0 ? cards[currentPage.value - 1] : null
    const center = stage.clientHeight / 2
    const offset = anchor ? (stage.scrollTop + center - anchor.offsetTop) / shownScale : 0
    observer?.disconnect()
    currentPdfDoc = pdf
    shownScale = zoom
    highlight.value = null
    const top = stage.scrollTop
    const left = stage.scrollLeft
    sheets.value = sizes
    await nextTick()
    if (seq !== renderSeq) return
    mountPages(pages, prepared, zoom)
    if (!zoomOnly) emit('displayed', id)
    stage.scrollTop = anchor ? anchor.offsetTop + offset * zoom - center : top
    if (jump) stage.scrollTop = cards[page - 1].offsetTop
    else if (linked) toast.show('页码与当前成稿不匹配，已从首页打开', { tone: 'warning' })
    stage.scrollLeft = left
    handleScroll()
    if (oldDoc && oldDoc !== pdf) void oldDoc.destroy()
  } catch {
    if (seq === renderSeq) {
      scale.value = shownScale
      loadError.value = displayed.value ? '新预览加载失败，仍显示上一版' : 'PDF 加载失败'
    }
  } finally {
    if (seq === renderSeq) {
      loading.value = false
      void pending?.destroy()
      pending = null
    }
    if (pdf && pdf !== currentPdfDoc && !zoomOnly) void pdf.destroy()
  }
}

function handleScroll() {
  const stage = stageEl.value
  if (!stage || !cards.length) return
  // Follow the reading position, touching only the pages crossed by this scroll.
  const y = stage.scrollTop > 0 ? stage.scrollTop + stage.clientHeight / 3 : 0
  let i = Math.min(currentPage.value, cards.length) - 1
  while (i > 0 && cards[i].offsetTop > y) i--
  while (i + 1 < cards.length && cards[i + 1].offsetTop <= y) i++
  currentPage.value = i + 1
}

function handlePageDblClick(page: number, ev: MouseEvent) {
  const canvas = cards[page - 1]?.querySelector('canvas')
  if (!canvas || loading.value) return
  const rect = canvas.getBoundingClientRect()
  const xPt = (ev.clientX - rect.left) / shownScale
  const yPt = (ev.clientY - rect.top) / shownScale
  emit('inverse-sync', { page, x: xPt, y: yPt })
}

// A page break issued by a heading can leave its first SyncTeX hit on
// the preceding page. Use the PDF's own bookmark when it is unambiguous.
async function headingPosition(title: string, number = '') {
  const pdf = currentPdfDoc
  if (!pdf || loading.value) return
  try {
    const compact = (s: string) => s.replace(/\s+/g, '')
    const nodes = [...(await pdf.getOutline() || [])]
    for (const node of nodes) nodes.push(...node.items)
    const hits = nodes.filter(n => compact(n.title) === compact(number + title))
    if (hits.length !== 1 || !hits[0].dest) return
    const d = hits[0].dest
    const dest = typeof d === 'string' ? await pdf.getDestination(d) : d
    if (dest?.[1]?.name !== 'XYZ' || !Number.isFinite(dest[3])) return
    const page = (typeof dest[0] === 'number' ? dest[0] : await pdf.getPageIndex(dest[0])) + 1
    const view = (await pdf.getPage(page)).getViewport({ scale: 1 })
    const [,y] = view.convertToViewportPoint(dest[2] ?? 0, dest[3])
    if (pdf === currentPdfDoc) return {page,y}
  } catch { /* The outline is optional. Use SyncTeX for other PDFs. */ }
}

function scrollToSyncTarget(target: Pick<SyncTexPdfTarget, 'page' | 'y'>, follow = false) {
  const el = cards[target.page - 1]
  if (!el || !stageEl.value) return
  const yPx = target.y * shownScale
  const relative = el.offsetTop + yPx - stageEl.value.scrollTop
  if (follow && relative > 20 && relative < stageEl.value.clientHeight - 30) return
  const targetTop = el.offsetTop + Math.max(0, yPx - 140)
  stageEl.value.scrollTo({ top: targetTop, behavior: Math.abs(currentPage.value - target.page) > 3 ? 'instant' : 'smooth' })
  currentPage.value = target.page

  highlight.value = { page: target.page, yPx: Math.max(0, yPx - 12) }
  if (highlightTimer) window.clearTimeout(highlightTimer)
  highlightTimer = window.setTimeout(() => {
    highlight.value = null
  }, 2400)
}

function zoomBy(delta: number) {
  fitLimit = 0
  scale.value = Math.max(0.35, Math.min(2.4, +(shownScale + delta).toFixed(2)))
  if (scale.value !== shownScale) void reloadPdf(true)
}

function fitWidth() {
  fitLimit = 2.2
  resizeToFit()
}

function resizeToFit() {
  if (!fitLimit || loading.value || !stageEl.value?.clientWidth || !sheets.value.length) return
  const width = parseFloat(sheets.value[0].width) / shownScale
  if (fittedScale(width) !== shownScale) void reloadPdf(true)
}

onMounted(() => {
  resizeObserver = new ResizeObserver(() => {
    window.clearTimeout(resizeTimer)
    resizeTimer = window.setTimeout(resizeToFit, 100)
  })
  resizeObserver.observe(stageEl.value!)
})

defineExpose({ scrollToSyncTarget, headingPosition, currentPage })

watch(
  () => props.buildId,
  (id) => {
    if (id) reloadPdf()
  },
  { immediate: true }
)

onBeforeUnmount(() => {
  window.clearTimeout(resizeTimer)
  resizeObserver.disconnect()
  if (highlightTimer) window.clearTimeout(highlightTimer)
  ++renderSeq
  observer?.disconnect()
  observer = null
  void pending?.destroy()
  currentPdfDoc?.destroy()
})
</script>

<style scoped>
.pdf-pane {
  container-type: inline-size;
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--bg-pdf-stage);
}

.pdf-tool-group a[aria-disabled="true"] { opacity: .4; pointer-events: none; }
.edition.current { color: var(--text-secondary); }
.edition { font-size: 12px; color: var(--warning-text); white-space: nowrap; }
.preview-title {padding-left:6px;font-size:13px;font-weight:550;color:var(--text-secondary)}
.pdf-toolbar {
  flex: none;
  flex-wrap: wrap;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 36px;
  padding: 4px 10px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-hairline);
}

.pdf-tool-group {
  display: flex;
  align-items: center;
  gap: 6px;
}

.page-indicator {
  border: 0;
  padding: 3px 0;
  background: transparent;
  border-radius: 5px;
}
.page-indicator input { width: 3.6ch; border:0; border-bottom:1px solid var(--border-control); padding:2px 0; background:transparent; color:var(--text-primary); font:inherit; text-align:center; }
.page-indicator input:hover, .page-indicator input:focus { background:var(--bg-subtle); border-color:var(--brand-text); }
.page-indicator { white-space:nowrap; }

.page-indicator,
.zoom-label {
  font-size: 12.5px;
  color: var(--text-secondary);
  min-width: 44px;
  text-align: center;
}

@container (max-width: 410px) {
  .pdf-toolbar { padding-inline: 6px; gap: 4px; }
  .pdf-tool-group { gap: 2px; }
  .page-indicator, .zoom-label { min-width: 36px; }
}

@container (max-width: 370px) {
  .pdf-toolbar { padding-inline: 4px; }
  .pdf-tool-group { gap: 0; }
  .btn-sm { padding-inline: 4px; }
  .edition { margin-left: 3px; }
}

.pdf-error-banner {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 12px;
  background: var(--danger-soft);
  border-bottom: 1px solid var(--border-hairline);
  color: var(--danger-text);
  font-size: 12.5px;
  line-height: 1.45;
}

.pdf-err-text {
  flex: 1;
  min-width: 0;
  word-break: break-word;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.err-action {
  flex-shrink: 0;
}

.err-ic {
  color: var(--danger-text);
  flex-shrink: 0;
  margin-top: 2px;
}

.pdf-stage {
  position: relative;
  overflow-anchor: none;
  flex: 1;
  overflow: auto;
  padding: 18px 14px 36px;
}

.pages-col {
  min-width: 100%;
  width: max-content;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
}

.pdf-page-card {
  position: relative;
  background: #FFFFFF;
  box-shadow: var(--shadow-pdf);
  border-radius: 2px;
  overflow: hidden;
  cursor: crosshair;
}

.pdf-sheet :deep(canvas) {
  width: 100%;
  height: 100%;
  display: block;
}

.synctex-band {
  position: absolute;
  left: 0;
  right: 0;
  height: 24px;
  background: var(--brand-soft);
  border-top: 1.5px solid var(--brand-text);
  border-bottom: 1.5px solid var(--brand-text);
  pointer-events: none;
  animation: band-fade 2.4s ease forwards;
}

@keyframes band-fade {
  0% { opacity: 0.95; }
  65% { opacity: 0.75; }
  100% { opacity: 0; }
}

.pdf-empty {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  color: var(--text-secondary);
}

.empty-ic {
  color: var(--text-tertiary);
}

.empty-title {
  font-size: 14px;
  font-weight: 500;
}
.backup {gap:4px;padding-inline:5px}
</style>
