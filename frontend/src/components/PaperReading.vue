<template>
  <div ref="box" class="reading" tabindex="0" :aria-label="raw ? '历史原文' : '历史正文'">
    <pre v-if="raw">{{ source.slice(0,position) }}<span data-point></span>{{ source.slice(position) }}</pre>
    <template v-else-if="paper">
      <div v-for="(f,i) in paper.fields" v-show="f.value || isCard(f)" :key="i" :class="['passage',f.kind]" :data-point="i===closest ? '' : undefined">
        <small v-if="['author','abstract','meta'].includes(f.kind) && f.label">{{ f.label }}</small>
        <span v-if="!isCard(f)" v-passage="f"></span>
        <template v-else-if="f.equations?.length">
          <div v-for="eq in f.equations" :key="eq.from" v-formula="eq.tex" />
        </template>
        <div v-else-if="tables.has(i)" class="table-wrap">
          <table>
            <tr v-for="(row,r) in tables.get(i)" :key="r" :class="{hit:i===closest && r===rowIndex}">
              <template v-for="(c,j) in row" :key="j">
                <td v-if="!c.covered" :colspan="c.colspan" :rowspan="c.rowspan" v-cell="c" />
              </template>
            </tr>
          </table>
        </div>
        <template v-else-if="f.label==='参考文献' && paper.refs.length">
          <p v-for="ref in paper.refs" :key="ref.key">{{ ref.text }}</p>
        </template>
        <small v-else>{{ f.label }}</small>
      </div>
    </template>
    <p v-if="!raw && !paper?.fields.some(f=>f.value || isCard(f))">这一处没有可预览的正文</p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch, nextTick } from 'vue'
import { copyPassage } from '../editor/clipboard'
import { useToast } from '../composables/useToast'
import { projectPaper, isCard } from '../editor/paper'
import type { Field } from '../editor/writing'
import { vFormula, releaseMath } from '../editor/formula'
import { paintCell, paintField } from '../editor/cellView'
import { readTable, type Cell, type Grid } from '../editor/table'

const props=defineProps<{source:string; position:number; raw:boolean}>()
const box=ref<HTMLElement>()
// Offsets refer to the original file, including CRs in imported Windows documents.
const text=computed(()=>props.source.replace(/\r\n/g,'\n'))
const paper=computed(()=>props.raw ? null : projectPaper(text.value,!text.value.includes('\\begin{document}')))
const at=computed(()=>props.source.slice(0,props.position).replace(/\r\n/g,'\n').length)
const closest=computed(()=>{
  const fields=paper.value?.fields || []
  let result=-1,distance=Infinity
  fields.forEach((f,i)=>{
    if (!f.value && !isCard(f)) return
    const d=Math.max(0,f.from-at.value,at.value-f.to)
    if (d<distance) { result=i;distance=d }
  })
  return result
})
const toast=useToast()
const canCopy=computed(()=>{
  const f=paper.value?.fields[closest.value]
  return !!(f?.value && f.from<=at.value && f.to>=at.value && ['body','abstract','item'].includes(f.kind) &&
    f.offsets[0]>=0 && f.offsets[f.value.length]>f.offsets[0])
})
async function copyParagraph(project:string) {
  if (!paper.value || !canCopy.value) return
  try {
    await copyPassage(paper.value,closest.value,project)
    toast.show('已复制标记的段落')
  } catch {toast.show('请选中文字后手动复制',{tone:'warning'})}
}
defineExpose({canCopy,copyParagraph})
const tables=computed(()=>{
  const result=new Map<number,Grid>()
  paper.value?.fields.forEach((f,i)=>{
    const grid=readTable(text.value,f)
    if(grid) result.set(i,grid)
  })
  return result
})
const rowIndex=computed(()=>tables.value.get(closest.value)?.findIndex(row=>row.some(c=>c.to>=at.value)))
function cell(el:HTMLElement,{value}:{value:Cell}) {
  paintCell(el,value,paper.value!.library,false)
}
const vCell={mounted:cell,updated:cell,unmounted:releaseMath}
function passage(el:HTMLElement,{value}:{value:Field}) {
  releaseMath(el)
  el.replaceChildren()
  paintField(el,value)
}
const vPassage={mounted:passage,updated:passage,unmounted:releaseMath}
watch(()=>[props.source,props.position,props.raw],async()=>{
  await nextTick()
  const el=box.value
  if (!el) return
  const anchor=el.querySelector('.hit') || el.querySelector('[data-point]')
  if (!anchor) el.scrollTop=0
  else el.scrollTop+=anchor.getBoundingClientRect().top-el.getBoundingClientRect().top-el.clientHeight*.32
},{immediate:true})
</script>

<style scoped>
.reading {overflow:auto;overscroll-behavior:contain;user-select:text;background:var(--bg-surface);padding:14px 16px;color:var(--text-primary);font-size:14px;line-height:1.85;overflow-wrap:anywhere;min-height:140px;border-radius:var(--radius-md);border:1px solid var(--border-hairline)}
.passage {margin:3px 0;padding:3px 8px;white-space:pre-wrap;border-radius:4px}
.passage[data-point]:not(:has(.hit)),.hit {background:var(--brand-soft);box-shadow:inset 2px 0 var(--brand-fill)}
.title,.heading {font-weight:600;margin-top:12px}
.title {font-size:18px}
small {font-size:12px;color:var(--text-secondary);margin-right:12px}
pre {margin:0;font-size:12px;line-height:1.7;white-space:pre-wrap}
.table-wrap {overflow:auto}
table {border-collapse:collapse;line-height:1.55}
td {min-width:65px;border-block:1px solid var(--border-strong);padding:5px}
.reading :deep(.sup) {vertical-align:super;font-size:.8em;line-height:0}
.reading :deep(.sub) {vertical-align:sub;font-size:.8em;line-height:0}
.reading :deep(.strike) {text-decoration:line-through}
.reading :deep(.underline) {text-decoration:underline}
.reading :deep(.bold) {font-weight:600}
.reading :deep(.italic) {font-style:italic}
</style>
