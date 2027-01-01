<template>
  <section class="preview" :aria-label="name+'排版示例'">
    <div ref="sheet" class="sheet" :class="{zoom}" role="button" tabindex="0" :aria-label="zoom ? '缩小示例' : '放大示例'"
      @keydown.enter.prevent="zoom=!zoom" @keydown.space.prevent="zoom=!zoom" @click="zoom=!zoom">
      <span v-if="error" role="status">示例暂时无法显示</span>
      <span v-else-if="!canvas" role="status">正在加载示例…</span>
      <div ref="layer" v-show="canvas" class="layer"></div>
    </div>
    <div v-if="count > 1" class="pages tabular">
      <button class="btn btn-ghost btn-icon" aria-label="上一页示例" :disabled="page===1" @click="page--"><ChevronLeft :size="16"/></button>
      {{ page }} / {{ count }}
      <button class="btn btn-ghost btn-icon" aria-label="下一页示例" :disabled="page===count" @click="page++"><ChevronRight :size="16"/></button>
    </div>
  </section>
</template>

<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from 'vue'
import { ChevronLeft, ChevronRight } from 'lucide-vue-next'
import type { PDFDocumentLoadingTask } from 'pdfjs-dist'
const props=defineProps<{code:string; name:string}>()
const sheet=ref<HTMLElement>()
const layer=ref<HTMLElement>()
const page=ref(1)
const count=ref(0)
const canvas=ref(false)
const error=ref(false)
const zoom=ref(false)
let task:PDFDocumentLoadingTask | undefined
async function render(n:number) {
  error.value=false
  try {
    const {openPdf}=await import('../editor/pdf')
    if (!sheet.value) return
    task ??= openPdf('/examples/'+encodeURIComponent(props.code)+'.pdf')
    const doc=await task.promise
    if (!sheet.value) return
    count.value=doc.numPages
    const pdfPage=await doc.getPage(n)
    const viewport=pdfPage.getViewport({scale: 1280/pdfPage.getViewport({scale:1}).width})
    const image=document.createElement('canvas')
    image.width=Math.ceil(viewport.width)
    image.height=Math.ceil(viewport.height)
    image.setAttribute('aria-label',props.name+' 第 '+n+' 页')
    await pdfPage.render({canvasContext:image.getContext('2d')!,viewport}).promise
    if (page.value!==n || !layer.value) return
    layer.value.replaceChildren(image)
    sheet.value.scrollTop=0
    canvas.value=true
  } catch {
    if (page.value===n) {error.value=true;canvas.value=false}
  }
}
onMounted(()=>render(1))
watch(page,n=>{canvas.value=false;void render(n)})
onBeforeUnmount(async () => {
  if (!task) return
  // PDF.js can throw inside its worker if a template is closed during loading.
  await task.promise.catch(() => undefined) // render handles failures
  await task.destroy()
})
</script>

<style scoped>
.preview {min-width:0;min-height:0;display:flex;flex-direction:column;background:var(--bg-pdf-stage);border-left:1px solid var(--border-hairline);color:var(--text-secondary);font-size:13px}
.sheet {flex:1;display:grid;grid-template: minmax(0,1fr) / minmax(0,1fr);place-items:center;min-height:0;overflow:auto;overscroll-behavior:contain;padding:16px;cursor:zoom-in}
.layer {display:contents}
.layer :deep(canvas) {max-width:100%;max-height:100%;background:white;box-shadow:var(--shadow-pdf)}
.sheet.zoom {cursor:zoom-out;align-items:start}
.zoom :deep(canvas) {width:100%;max-height:none}
.pages {display:flex;align-items:center;justify-content:center;gap:12px;height:36px;margin-top:-6px;flex:none}
</style>
