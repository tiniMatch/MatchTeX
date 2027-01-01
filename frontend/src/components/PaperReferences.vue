<template>
  <div class="modal-backdrop" @click.self="close">
    <section class="modal-panel sources" v-dialog-focus="close" role="dialog" aria-modal="true" :aria-label="title">
      <header class="modal-header">
        <h2 class="modal-title">{{ title }}</h2>
        <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="close"><X :size="17" /></button>
      </header>
      <div v-if="!inspecting" class="tools">
        <div v-if="!range && !point.literal && !point.link && tabs.length>1" class="bar tabs">
          <button class="btn btn-sm" v-for="tab in tabs" :key="tab" :aria-pressed="category===tab"
            :class="category===tab ? 'btn-tinted' : 'btn-ghost'" @click="selectCategory(tab)">{{ tab==='式' ? '公式' : tab }}</button>
        </div>
        <div class="bar">
          <input class="field-input" data-initial-focus v-model="query" type="search" @keydown.enter="enterSearch"
            :aria-label="bibliography ? '查找文献' : '查找图表或公式'" :placeholder="bibliography ? '搜索论文中的文献' : '搜索标题或编号'" />
        </div>
      </div>
      <div class="modal-body">
          <p v-if="point.literal" class="warning">仅替换手写的 {{ point.literal }}。请按原文选择出处。</p>
          <p v-if="duplicates.length" class="warning">有重复标识，暂不列出 {{ duplicates.join('、') }}</p>
          <p v-if="library.incomplete" class="warning">{{ library.incomplete }}</p>
          <p v-if="missing.length" class="warning">原引用有 {{ missing.length }} 个出处未找到，请先核对文献表。</p>
          <template v-if="!bibliography">
            <button v-if="point.link && editable" class="btn btn-ghost btn-sm" @click="removeLink">移除这处引用</button>
            <p v-if="!targets.length">没有找到匹配的条目</p>
            <div v-for="t in targets" :key="t.key" class="ref-row" :class="{selected:t.key===point.link?.key}">
              <button class="pick" @click="insert(t.key,t.kind)"><b>{{ t.kind }} {{ library.numbers?.[t.key] || t.number }}</b>
                <span v-if="t.kind==='式'" v-formula="t.text" class="formula" /><template v-else>{{ t.text || t.key }}</template></button>
            </div>
          </template>
          <template v-else>
            <template v-if="!inspecting && !range && !query">
              <p v-for="note in notices" :key="note" class="warning">{{ note }}</p>
            </template>
            <div class="bar" v-if="!inspecting && references.length">
              <p>{{ multiple ? '按选中顺序引用' : range ? '只替换这里的出处，保留原样式和页码' : canCite ? '共 '+references.length+' 条' : '在正文中放置光标即可插入引用' }}</p>
              <button v-if="canCite && (!range || original.length===1)" class="btn btn-ghost btn-sm" @click="toggleMultiple">{{ multiple ? '单选' : '组合引用' }}</button>
            </div>
            <div v-for="r in references" :key="r.key" class="ref-row" :class="{selected:!inspecting && selected.includes(r.key)}">
              <b v-if="multiple" class="select-tag">{{selected.includes(r.key) ? selected.indexOf(r.key)+1 : ''}}</b>
              <b v-else-if="number(r.key)">[{{number(r.key)}}]</b>
              <div class="details">
                <button v-if="canCite && !inspecting" class="pick" @click="choose(r.key)">{{ refText(r.text) || '缺少题录信息' }}</button>
                <p v-else>{{ refText(r.text) || '缺少题录信息' }}</p>
                <div class="actions">
                  <button v-if="usage.get(r.key) && !multiple" :aria-expanded="expanded===r.key" @click="expanded=expanded===r.key ? '' : r.key">引用 {{usage.get(r.key)}} 次</button>
                  <span v-else-if="!library.incomplete && !usage.has('*') && !usage.has(r.key)">未引用</span>
                  <a v-if="r.url || sourceUrl(r.text)" :href="r.url || sourceUrl(r.text)" target="_blank" rel="noopener noreferrer">查看来源</a>
                  <button v-if="editable && !multiple" @click="openOriginal(r.key)">查看原稿</button>
                </div>
                <div v-if="expanded===r.key && !multiple" class="locations">
                  <button v-for="(loc,i) in locations" :key="i" @click="emit('close');loc.open()">{{loc.text}}</button>
                  <p v-if="locations.length!==(usage.get(r.key)||0)">部分引用位于表格或自定义排版中。</p>
                </div>
              </div>
              <button v-if="!inspecting && canCite && !multiple" class="btn btn-tinted btn-sm choose" @click="choose(r.key)">{{range ? '替换' : '引用'}}</button>
              <button v-if="multiple" class="btn btn-sm btn-ghost" @click="choose(r.key)">{{selected.includes(r.key) ? '取消' : '选择'}}</button>
            </div>
            <div v-if="!references.length && !inspecting && !library.incomplete" class="empty">
              <p v-if="query.trim()">论文中没找到匹配的文献。需要添加新文献？可以直接发给你的 AI。</p>
              <button v-else-if="manualList" class="btn btn-tinted" @click="emit('close'); emit('jump',manualList.to)">前往手写文献</button>
              <p v-else>{{emptyHint}}</p>
            </div>
          </template>
      </div>
      <footer class="modal-footer" v-if="multiple || inspecting && editable && range">
        <template v-if="inspecting">
          <button class="btn btn-ghost danger" @click="removeCitation">移除这处引用</button>
          <button class="btn btn-primary" @click="changeGroup">{{original.length>1 ? '调整组合引用' : '更换这处引用'}}</button>
        </template>
        <template v-else-if="multiple">
          <button class="btn btn-primary" :disabled="!selected.length || !!missing.length" @click="insert(selected.join(','))">
            {{ range ? '更新引用' : '插入引用' }}（{{ selected.length }}）</button>
        </template>
      </footer>
    </section>
  </div>
</template>
<script setup lang="ts">
import { vFormula } from '../editor/formula'
import { computed, ref } from 'vue'
import { X } from 'lucide-vue-next'
import { documentTail } from '../editor/structure'
import { printedNumber, databases, citationRange, citationSource, citeStyle, targetSource, texLibrary, refText, sourceUrl, uniqueKeys, type CitationPoint, type Library } from '../editor/references'
import { englishPaper, targetName } from '../editor/references'
import { unlabelledTargets, type Field, type SourceEdit } from '../editor/writing'

const props = defineProps<{
  point: CitationPoint; fields: Field[]; editable: boolean; library: Library; notes?: string[]
  edit: (expected: string, changes: SourceEdit[]) => boolean
}>()
const emit = defineEmits<{ close: []; jump:[pos:number]; boundary:[] }>()
const { source, keys, from } = props.point
const original = keys?.split(',').map(k=>k.trim()).filter(Boolean) || []
const range = keys && from !== undefined ? citationRange(source,from,keys,true) : undefined
const inspecting=ref(!!keys)
const canCite=computed(()=>props.editable && from!==undefined && (!keys || !!range))
const selected=ref(original.slice())
const multiple=ref(false)
const query=ref(props.point.direct || '')
const local = texLibrary(source)
const english = props.library.english ?? englishPaper(source)
const unlabelled = from === undefined ? [] : unlabelledTargets(source,props.fields).map(t => ({
  ...t, key:(t.kind === '式' ? 'eq:' : t.kind === '表' ? 'tab:' : t.kind==='章节' ? 'sec:' : 'fig:')+crypto.randomUUID().replaceAll('-','').slice(0,12)
}))
const manualList = computed(() => !props.library.refs.length && !local.refs.length && !databases(source).length && documentTail(source).heading)
const emptyHint = computed(() => {
  if (databases(source).length) return '请用自己的 AI 或源码在原文献库添加条目。'
  return '还没有文献。可请自己的 AI 整理文献，或在源码中添加。'
})
const style = citeStyle(local,props.library)
const title = computed(() => props.point.link ? '更换引用' :
  inspecting.value ? '这处引用' : range ? '更换引用' : category.value==='文献' ? '参考文献' : '插入引用')
const records = computed(() => {
  const refs = uniqueKeys([...local.refs,...props.library.refs])
  const targets = uniqueKeys([...local.targets,...unlabelled,...props.library.targets])
  return {refs:refs.records,targets:targets.records.filter(t=>!('hidden' in t && t.hidden) || t.key===props.point.link?.key),duplicates:[...refs.duplicates,...targets.duplicates]}
})
const duplicates = computed(() => records.value.duplicates)
const missing = computed(() => selected.value.filter(k => !records.value.refs.some(r => r.key === k)))
const category = ref<string>(props.point.link?.kind || '文献')
const bibliography = computed(()=>!props.point.link && category.value === '文献')
const tabs = computed(() => canCite.value ? ['文献',...new Set(records.value.targets.map(t=>t.kind))] : ['文献'])
function selectCategory(tab:string) {
  if (category.value === tab) return
  query.value=''
  multiple.value=false
  selected.value=[]
  category.value=tab
}
function matches(text:string) {
  return query.value.trim().toLowerCase().split(/\s+/).every(q => text.toLowerCase().includes(q))
}
const number=(key:string)=>printedNumber(props.library.printedCites,key)
const references=computed(()=>records.value.refs.filter(r=>inspecting.value ? original.includes(r.key) :
  matches([refText(r.text),r.key,r.label,r.url||sourceUrl(r.text),number(r.key) && '['+number(r.key)+']'].join(' ')))
  .sort((a,b)=> inspecting.value ? original.indexOf(a.key)-original.indexOf(b.key) :
    Number(original.includes(b.key))-Number(original.includes(a.key)) || (number(a.key)??Infinity)-(number(b.key)??Infinity)))
const targets = computed(() => records.value.targets.filter(t=> category.value === t.kind &&
  matches(t.kind + (props.library.numbers?.[t.key] || t.number || '') + ' ' + t.text + ' ' + t.key)))
const expanded=ref('')
const locations=computed(()=>expanded.value ? props.library.occurrences?.(expanded.value) || [] : [])
const usage=computed(()=>{
  const counts=new Map<string,number>()
  for (const k of [...local.citations||[],...props.library.citations||[]]) counts.set(k,(counts.get(k)||0)+1)
  return counts
})
const notices=computed(()=>props.notes?.filter(note=>!note.startsWith('没有找到 ')))
function close() { emit('close') }
function changeGroup() {
  inspecting.value=false
  multiple.value=original.length>1
  query.value=''
}
function toggleMultiple() {
  multiple.value=!multiple.value
  selected.value=original.slice()
}
function enterSearch(e:KeyboardEvent) {
  if (e.isComposing || e.keyCode===229 || references.value.length!==1 || !canCite.value || !bibliography.value || !query.value.trim()) return
  e.preventDefault()
  choose(references.value[0].key)
}
function choose(key:string) {
  if (!multiple.value) return insert(key)
  const index=selected.value.indexOf(key)
  if (index<0) selected.value.push(key)
  else selected.value.splice(index,1)
}
function openOriginal(key:string) {
  emit('close')
  props.library.openReference?.(key)
}
function commit(changes: SourceEdit[], cursor?: number) {
  emit('boundary')
  if (!props.edit(source, changes.sort((a,b)=>a.from-b.from))) return false
  emit('boundary')
  emit('close')
  if (cursor !== undefined) emit('jump',cursor)
  return true
}
function removeLink() {
  const {link,from,to}=props.point
  if (!link || from===undefined || to===undefined) return
  const m=/\\(?:eq)?ref\{$/.exec(source.slice(0,from))
  if (!m || source.slice(from,to)!==link.key || source[to]!=='}') return
  const pos=m.index
  const before=source.slice(0,pos)
  const wrapped=link.kind==='式' && before.endsWith('式（') && source[to+1]==='）'
  const prefix=[link.kind+'~',targetName(link.kind,true)+'~'].find(s=>before.endsWith(s))
  const start=pos-(wrapped ? 2 : prefix?.length ?? (link.kind==='式' && before.endsWith('式') ? 1 : 0))
  commit([{from:start,to:to+1+Number(wrapped),insert:''}],start)
}
function removeCitation() {
  if (range) commit([{from:range.outerFrom,to:range.outerTo,insert:''}],range.outerFrom)
}
function insert(key:string,kind?:string) {
  if (!canCite.value || from===undefined) return
  const changes: SourceEdit[]=[]
  const raw = kind ? targetSource(kind,key,local.equationStyle || props.library.equationStyle,english) : citationSource(style,key)
  if (props.point.link?.key === key) return close()
  const insert = range || props.point.link ? key : (props.point.prefix || '') + raw + (props.point.suffix || '')
  changes.push({from:range?.from ?? from,to:range?.to ?? props.point.to ?? from,insert})
  let cursor = range ? range.outerTo + key.length - (range.to - range.from) : from + insert.length - (props.point.suffix?.length || 0)
  const target = unlabelled.find(t=>t.key===key)
  if (target) {
    const label = '\\label{'+key+'}'
    changes.push({from:target.at,to:target.at,insert:label})
    if (target.at < from) cursor += label.length
  }
  commit(changes,cursor)
}
</script>
<style scoped>
.sources {width:min(610px,95vw);max-height:min(740px,90dvh)}
.modal-body {overflow:auto;min-height:0;padding-top:14px}
.tools {padding:12px 20px 0}
.tools .field-input {flex:1;min-width:0}
.bar,.ref-row,.actions {display:flex;align-items:center;gap:8px}
.tabs {flex-wrap:wrap;gap:4px;margin-bottom:10px}
.select-tag {min-width:1em;text-align:center}
.bar p {flex:1}
.sources p,.actions {font-size:13px;color:var(--text-secondary);line-height:1.65}
.sources .warning {color:var(--warning-text)}
.empty {text-align:center;padding:24px}
.ref-row {padding:13px 2px;align-items:flex-start}
.ref-row+.ref-row {border-top:1px solid var(--border-hairline)}
.ref-row b {font-size:13px;font-weight:500;color:var(--brand-text);line-height:1.8}
.ref-row .pick,.details p {display:block;width:100%;padding:0;border:0;background:none;text-align:left;font:14px/1.65 var(--font-sans);color:var(--text-primary);overflow-wrap:anywhere}
.ref-row .pick {cursor:pointer}
.ref-row .pick b {margin-right:10px}
.details {flex:1;min-width:0}
.actions {margin-top:4px;gap:14px;flex-wrap:wrap;font-size:12px}
.actions a,.actions button {border:none;background:none;cursor:pointer;padding:0;color:var(--brand-text);font:inherit}
.locations {margin-top:8px}
.locations button {width:100%;background:var(--bg-subtle);border:0;border-radius:6px;display:block;text-align:left;font:13px/1.5 var(--font-sans);padding:7px 9px;margin-top:4px;color:var(--text-secondary);cursor:pointer;overflow-wrap:anywhere}
.locations button:hover {background:var(--brand-soft);color:var(--brand-text)}
.actions :is(button,a):hover {text-decoration:underline}
.ref-row.selected .pick,.ref-row .pick:hover {color:var(--brand-text)}
.ref-row .formula {font-size:16px;vertical-align:middle}
.modal-footer {justify-content:flex-end;flex-wrap:wrap}
.modal-footer .btn-ghost {margin-right:auto}
</style>
