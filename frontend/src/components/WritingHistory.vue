<template>
  <section class="records">
    <BaseSelect v-if="items.length" aria-label="写作记录" :model-value="session"
      :options="items" :disabled="saving" @change="choose" />
    <span v-if="status" role="status">{{ status }}</span>
    <button v-if="status && session" class="btn btn-secondary btn-sm" @click="choose(session)">重新读取</button>
    <template v-if="saved">
      <div v-if="saved.version.count>1" class="time">
        <div class="steps">
          <button class="btn btn-ghost btn-sm btn-compact" aria-label="上一次" data-tip="上一次保存"
            :disabled="!step || busy" @click="choose(session,step-1)"><ChevronLeft :size="16"/><span>上一次</span></button>
          <span>{{ step===0 ? '开始编辑前' : new Date(saved.version.at).toLocaleString() }}</span>
          <button class="btn btn-ghost btn-sm btn-compact" aria-label="下一次" data-tip="下一次保存"
            :disabled="step===saved.version.count-1 || busy" @click="choose(session,step+1)"><span>下一次</span><ChevronRight :size="16"/></button>
        </div>
        <input type="range" aria-label="保存时间" min="0" :max="saved.version.count-1" :value="step"
          :disabled="busy" @change="choose(session, Number(($event.target as HTMLInputElement).value))" />
      </div>
      <div class="steps">
        <strong>{{ local ? '此标签页留存的草稿' : saved.identical ? '与已保存稿相同' : '保存时的内容' }}</strong>
        <button class="btn btn-ghost btn-sm" :aria-pressed="raw" @click="raw=!raw">
          <CodeXml :size="14"/>{{ raw?'看正文':'看源码' }}
        </button>
      </div>
      <span v-if="!local && !saved.base">无法确认原文件，可复制文字或下载原文。</span>
      <PaperReading ref="preview" :source="saved.version.content" :position="anchor" :raw="raw"/>
      <div class="steps">
        <button class="btn btn-ghost btn-sm" :disabled="busy" @click="download"><Download :size="14"/>下载原文</button>
        <button v-if="preview?.canCopy" class="btn btn-secondary btn-sm" :disabled="busy" @click="preview.copyParagraph(projectId)">复制这段</button>
        <button v-if="!saved.identical && saved.base" class="btn btn-outline btn-sm" :disabled="busy" @click="confirm=true">恢复这份文字</button>
      </div>
    </template>
  </section>
  <Teleport to="body">
    <ActionDialog :open="confirm" mode="confirm" title="恢复这份文字"
      :description="'恢复'+(saved?.version.path===mainFile?'主稿':'「'+saved?.version.path+'」')+'的全部内容。替换前将自动备份整篇论文。'"
      confirm-text="确认恢复" @cancel="confirm=false" @confirm="restore" />
  </Teleport>
</template>

<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { ChevronLeft, ChevronRight, CodeXml, Download } from 'lucide-vue-next'
import { api } from '../api'
import { confirmProjectEdits, keptDrafts, hasPendingEdits } from '../editor/collabSession'
import { useToast } from '../composables/useToast'
import BaseSelect from './BaseSelect.vue'
import ActionDialog from './ActionDialog.vue'
import PaperReading from './PaperReading.vue'

const props=defineProps<{projectId:string;userId:number;mainFile:string}>()
const emit=defineEmits<{(e:'restored'):void}>()
const sessions=ref<Awaited<ReturnType<typeof api.writingSessions>>>([])
const drafts=keptDrafts(props.projectId,props.userId)
const items=computed(()=>[
  ...drafts.map(d=>({id:'local-'+d.at,at:new Date(d.at).toISOString(),path:d.path,local:true})),
  ...sessions.value.map(s=>({...s,local:false})),
].map(s=>({
  value:s.id,label:(s.local?'本页草稿 · ':'')+new Date(s.at).toLocaleString()+' · '+(s.path===props.mainFile?'主稿':s.path)
})))
const saved=ref<Awaited<ReturnType<typeof api.savedText>>>()
const step=computed(()=>saved.value?.version.index ?? 0)
const session=ref('')
const local=computed(()=>session.value.startsWith('local-'))
const raw=ref(false)
const status=ref('正在读取…')
const confirm=ref(false)
const saving=ref(false)
const loading=ref(false)
const anchor=ref(0)
const preview=ref<InstanceType<typeof PaperReading>>()
const busy=computed(()=>saving.value||loading.value)
const toast=useToast()
let request=0
onMounted(async()=>{
  if (hasPendingEdits(props.projectId)) {
    try { await confirmProjectEdits(props.projectId) } catch { /* Existing history remains readable while a draft is offline. */ }
  }
  try {
    sessions.value=await api.writingSessions(props.projectId)
    if (!items.value.length) status.value='这份论文还没有文字修改记录。'
  } catch {status.value='暂时无法读取写作记录'}
  if (items.value.length && !session.value) await choose(items.value[0].value)
})

async function choose(id:string,index?:number) {
  const seq=++request
  if (session.value!==id) saved.value=undefined
  session.value=id
  loading.value=true
  status.value=''
  try {
    const draft=drafts.find(d=>'local-'+d.at===id)
    const result=draft ? {version:{...draft,index:0,count:1},base:null,identical:false}
      : await api.savedText(props.projectId,id,index)
    if(request!==seq) return
    // When stepping back, show the passage that was changed in the
    // version we just left, including when we reach the initial text.
    anchor.value=saved.value && index===step.value-1 ? saved.value.version.position : result.version.position
    saved.value=result
  } catch {
    if(request===seq) {
      saved.value=undefined
      status.value='未能读取这份记录。'
    }
  } finally {if(request===seq) loading.value=false}
}

async function restore() {
  confirm.value=false
  const entry=saved.value
  if(!entry?.base || busy.value) return
  saving.value=true
  try {
    await confirmProjectEdits(props.projectId)
    await api.saveFile(props.projectId,entry.version.path,entry.version.content,entry.base)
    emit('restored')
    entry.identical=true
    toast.show('文字已恢复')
  } catch(e:any) {toast.show(e.message || '恢复失败',{tone:'danger'})}
  finally {saving.value=false}
}
function download() {
  const v=saved.value!.version
  const link=document.createElement('a')
  link.href=URL.createObjectURL(new Blob([v.content],{type:'text/plain;charset=utf-8'}))
  link.download=v.path.split('/').pop()!
  link.click()
  setTimeout(()=>URL.revokeObjectURL(link.href),1000)
}
</script>

<style scoped>
.records {font-size:13px;color:var(--text-secondary);display:flex;flex-direction:column;gap:10px;flex:1;min-height:340px}
.records>* {flex-shrink:0}
.records .reading {flex:1;min-height:160px}
.steps {display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap}
.time input {width:100%;height:16px;accent-color:var(--brand-fill)}
strong {color:var(--text-primary)}
</style>
