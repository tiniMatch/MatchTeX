<template>
  <Transition name="bs-pop" @before-leave="introduced = true">
    <section v-if="compact && !revoking" ref="panel" class="bs-menu agent-intro" tabindex="-1"
      role="dialog" aria-labelledby="agent-intro-title">
      <button class="btn btn-ghost btn-icon dismiss" aria-label="关闭" @mousedown.prevent @click="close"><X :size="15" /></button>
      <h3 id="agent-intro-title">论文的<em>任何<svg viewBox="0 0 52 7" preserveAspectRatio="none" aria-hidden="true">
        <path :class="{ draw: !introduced }" pathLength="1" d="M2 5.2 Q20 -.9 50 3.8" stroke="#8cb8f4" stroke-width="3.3" stroke-linecap="round" fill="none" />
      </svg></em>修改，都可以交给 AI</h3>
      <p class="examples">排版 · 字体 · 颜色 · 页眉页码 · 图表 · 润色…</p>
      <div v-if="linked && !newChat" class="prompt">
        {{ fromSelection ? '把选中文字发给 AI，说说怎么改。' : '在原来的 AI 对话里直接说。' }}
        <button class="btn btn-ghost btn-sm" @click="newChat = true">连接新对话</button>
      </div>
      <p v-else-if="expired" role="status">上次邀请已失效，请复制新邀请发给 AI。</p>
      <p v-else-if="copied" role="status">粘贴到 AI 对话里，告诉它你想怎么改。收到连接码后，回这里核对并确认。</p>
      <p v-else>把邀请发给 Codex、ZCode 等能在你电脑上执行命令的 AI 助手。</p>
      <p v-if="error" role="alert">{{ error }}</p>
      <template v-if="!linked || newChat">
        <button v-if="!invitation && error" class="btn btn-primary invite" @click="reset">重新获取邀请</button>
        <button v-else class="btn invite" :class="copied ? 'btn-tinted' : 'btn-primary'" :disabled="!invitation" aria-live="polite" @click="copy">
          <Check v-if="copied" :size="15" /><Copy v-else :size="15" />
          {{ copied ? '邀请已复制' : objectLocation ? '复制邀请和位置' : '复制邀请' }}
        </button>
        <p v-if="!copied && !error && !expired" class="chat-only">仅支持聊天的 AI 无法直接连接。</p>
        <div v-if="linked || pending" class="row">
          <button v-if="pending" class="btn btn-ghost btn-sm manual-code" @click="manual = true; error = ''">已有连接码</button>
          <button v-if="linked" class="btn btn-ghost btn-sm" @click="expanded = true">管理连接</button>
        </div>
      </template>
    </section>
  </Transition>
  <Transition name="fade">
    <div v-if="open && !compact && !revoking" class="modal-backdrop" @click.self="close">
      <section class="modal-panel" v-dialog-focus="close" role="dialog" aria-modal="true" aria-labelledby="agent-title">
        <header class="modal-header">
          <h2 id="agent-title" class="modal-title">{{ adapting && !connected && !ready && !manual ? '用自己的模板' : connected ? '已连接你的 AI' : ready || manual ? '确认连接' : linked ? '我的 AI' : '连接你的 AI' }}</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="close"><X :size="18" /></button>
        </header>
        <div class="modal-body">
          <template v-if="connected">
            <div role="status">
              <p class="success"><Check :size="18" />{{ connected === 'reused' ? '已沿用原来的授权' : '已授权' }} · {{ projectId ? title : '我的论文库' }}</p>
              <p>在刚才的 AI 对话里提需求、发资料。收到修改稿后，回微光查看。</p>
            </div>
            <button class="btn btn-primary" @click="close">完成</button>
          </template>
          <template v-else-if="!managing">
            <div v-if="!ready && !manual" class="start">
              <div class="target">
                <FileText v-if="projectId" :size="18" /><FolderOpen v-else :size="18" />
                <span>{{ projectId ? title : '我的论文库' }}</span>
              </div>
              <p v-if="!projectId" class="access">可新建、导入和读写我创建的所有论文。</p>
              <p v-if="expired" role="status">上次邀请已失效，请复制新邀请发给 AI。</p>
              <p v-else-if="manualCopy" role="status">请选中并复制下方内容，发到你的 AI 对话。</p>
              <p v-else-if="adapting"><span v-if="copied" class="copied">邀请已复制。</span>把邀请和学校模板发给你的 AI，请它在这篇论文里适配版式。</p>
              <p v-else-if="copied" role="status"><span class="copied">邀请已复制。</span>粘贴到 AI 对话里发送，连接后直接告诉它你想怎么改。</p>
              <p v-else-if="linked">已有授权，直接在原来的 AI 对话里提需求。</p>
              <p v-else>把邀请粘贴到你常用的 AI 对话里（Codex、Zcode、dsh 等），直接说出需求。</p>
              <textarea v-if="manualCopy" class="field-input" aria-label="手动复制邀请" readonly :value="prompt"
                @focus="($event.target as HTMLTextAreaElement).select()" />
              <button v-if="!invitation && error" class="btn btn-primary" @click="reset">重新获取邀请</button>
              <button v-else class="btn" :class="copied || linked ? 'btn-secondary' : 'btn-primary'" :disabled="!invitation" @click="copy">
                <Copy :size="16" />{{ copied ? '重新复制' : linked ? '复制邀请给新对话' : '复制邀请' }}
              </button>
              <button class="btn btn-ghost btn-sm manual-code" @click="manual = true; error = ''">已有连接码</button>
            </div>
            <form v-else @submit.prevent="approve">
              <div v-if="ready" role="status">
                与 AI 对话中的连接码一致吗？请只确认自己发起的连接。
                <strong class="mono">{{ ready.slice(0, 4) }}-{{ ready.slice(4) }}</strong>
              </div>
              <input v-else ref="manualInput" v-model="code" class="field-input mono" autocomplete="off"
                placeholder="输入连接码" aria-label="连接码" autocapitalize="characters" spellcheck="false" maxlength="12" />
              <p class="scope">{{ projectId ? '仅' + (canEdit ? '读写' : '读取') + '当前论文「' + title + '」' : hosted ? '可新建、导入和读写我创建的所有论文' : '可新建、导入和读写本地论文库中的所有论文' }}</p>
              <div class="row">
                <label class="duration">授权
                  <BaseSelect size="sm" v-model="shortLived" aria-label="授权有效期" :options="[{value:true,label:'24 小时'},{value:false,label:'90 天'}]" />
                </label>
                <button type="button" class="btn btn-ghost" :disabled="busy" @click="ready ? reset() : back()">{{ ready ? '换个邀请' : '返回' }}</button>
                <button class="btn btn-primary" :disabled="busy || cleanCode.length !== 8">确认连接</button>
              </div>
            </form>
          </template>
          <p v-if="error" role="alert">{{ error }}</p>
          <div v-if="links.length" class="more">
            <button v-if="!managing" class="btn btn-ghost btn-sm" :aria-expanded="expanded" @click="expanded = !expanded">
              <ChevronRight :class="{ expanded }" :size="14" /> 管理连接（{{ links.length }}）
            </button>
            <div class="collapsible" :data-open="expanded" :inert="!expanded"><div class="collapsible-inner">
              <div v-for="item in links" :key="item.id" class="row">
                <span class="client">{{ clientName(item) }}</span>
                <span class="permission">{{ scope(item) }}</span>
                <button class="btn btn-ghost btn-sm" @click="revoking = item">断开</button>
              </div>
            </div></div>
          </div>
        </div>
      </section>
    </div>
  </Transition>
  <ActionDialog :open="!!revoking" mode="confirm" title="断开连接？" :description="revoking ? clientName(revoking) + ' · ' + scope(revoking) + '。断开后需要重新授权。' : ''"
    confirm-text="断开" danger @cancel="revoking = null" @confirm="disconnect" />
</template>

<script setup lang="ts">
import BaseSelect from './BaseSelect.vue'
import { computed, ref, watch } from 'vue'
import { Check, ChevronRight, Copy, FileText, FolderOpen, X } from 'lucide-vue-next'
import { api, hosted, ApiError, type AgentConnection } from '../api'
import ActionDialog from './ActionDialog.vue'

const props = defineProps<{
  open: boolean
  anchor?: HTMLElement
  fromSelection?: boolean
  objectLocation?: string
  projectId?: string
  projects?: { id:string; title:string }[]
  adapting?: boolean
  title?: string
  isOwner?: boolean
  canEdit?: boolean
}>()
const emit = defineEmits<{ close: []; authorized: [value: boolean] }>()
const links = ref<AgentConnection[]>([])
function clientName(link: AgentConnection) {
  // Older browser-generated labels contained only the project title.
  return !link.name || /^我的 (?:AI|Agent)(?: · |$)/.test(link.name) ? '未知客户端' : link.name
}
function scope(link: AgentConnection) {
  if (!link.project_id) return '个人论文库'
  if (link.project_id === props.projectId) return props.canEdit === false ? '当前论文（只读）' : '当前论文'
  const project = props.projects?.find(p => p.id === link.project_id)
  return project ? '单篇 · ' + project.title : '单篇论文'
}
async function loadLinks(project: string | undefined) {
  const devices = await api.listAgentConnections()
  return devices.filter(link => !project || link.project_id === project || (!link.project_id && props.isOwner))
}
const shortLived = ref(true)
const linked = computed(() => links.value.some(link => props.projectId || !link.project_id))
watch(linked, value => emit('authorized', value))
const invitation = ref<{ ticket: string; url: string }>()
const pending = ref(false)
const copied = ref(false)
const code = ref('')
const error = ref('')
const manualCopy = ref(false)
const connected = ref<'' | 'new' | 'reused'>('')
const busy = ref(false)
const ready = ref('')
const manual = ref(false)
const manualInput = ref<HTMLInputElement>()
watch(manualInput, input => input?.focus())
const expanded = ref(false)
const introduced = ref(false)
const newChat = ref(false)
const panel = ref<HTMLElement>()
const intro = computed(() => props.open && props.anchor && !manual.value && !ready.value && !connected.value && !manualCopy.value)
const managing = computed(() => intro.value && expanded.value)
const compact = computed(() => intro.value && !expanded.value)
const revoking = ref<AgentConnection | null>(null)
const cleanCode = computed(() => ready.value || code.value.replace(/[\s-]/g, ''))
const templateTask = '请根据我提供的模板和格式要求，在当前项目制作一份可直接填写和续写的空白 LaTeX 论文模板，完成后交我确认。若还没收到模板，请先向我索取。'
const prompt = computed(() => {
  const invite = '请用本机 curl 读取以下说明并连接微光排印。\n' + invitation.value?.url
  const context = props.adapting ? templateTask : props.objectLocation
  return context ? invite + '\n\n' + context : invite
})

const attempt = ref(0)
const checked = ref(false)
const expired = ref(false)
watch([panel, () => props.anchor], ([el, anchor], _, onCleanup) => {
  if (!el || !anchor) return
  const place = () => {
    const rect = anchor.getBoundingClientRect()
    if (!rect.width) return close()
    const offset = anchor.classList.contains('connect-agent') ? 25 : 5
    el.style.left = Math.max(7, Math.min(rect.right + offset - el.offsetWidth, innerWidth - el.offsetWidth - 7)) + 'px'
    el.style.top = rect.bottom + 10 + 'px'
    el.style.maxHeight = innerHeight - rect.bottom - 17 + 'px'
  }
  const outside = (event: PointerEvent | FocusEvent) => {
    const target = event.target as Element
    if (compact.value && !el.contains(target) && !target.closest('.connect-agent,.layout-agent,.selection-more')) close()
  }
  const escape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.isComposing || event.defaultPrevented) return
    // Close the popover before CodeMirror handles Escape by collapsing the selection.
    event.stopPropagation()
    event.preventDefault()
    close()
    if (el.contains(document.activeElement)) anchor.focus({preventScroll:true})
  }
  place()
  if (document.activeElement === anchor) el.focus({preventScroll:true})
  window.addEventListener('resize', place)
  anchor.parentElement?.addEventListener('scroll',place)
  document.addEventListener('pointerdown',outside,true)
  document.addEventListener('focusin',outside)
  document.addEventListener('keydown',escape,true)
  onCleanup(() => {
    window.removeEventListener('resize', place)
    anchor.parentElement?.removeEventListener('scroll',place)
    document.removeEventListener('pointerdown',outside,true)
    document.removeEventListener('focusin',outside)
    document.removeEventListener('keydown',escape,true)
  })
}, {flush:'post'})
function back() {
  manual.value = false
  code.value = error.value = ''
}
function reset() {
  expired.value = pending.value = false
  copied.value = manualCopy.value = false
  ready.value = ''
  invitation.value = undefined
  back()
  attempt.value++
}

watch([() => props.open, () => props.projectId], ([open, project], [, previous], onCleanup) => {
  let active = true
  onCleanup(() => { active = false })
  revoking.value = null
  expanded.value = false
  newChat.value = false
  back()
  if (project !== previous || (open && connected.value)) {
    if (project !== previous) links.value = []
    pending.value = false
    invitation.value = undefined
    ready.value = connected.value = ''
  }
  if (open || project !== previous) {
    checked.value = false
    loadLinks(project).then(devices => {
      if (active && !connected.value) links.value = devices
    }).catch(e => { if (active && open) error.value = e.message })
      .finally(() => { if (active) checked.value = true })
  }
  if (!open) return
  shortLived.value = !project
  // Reopening the window resumes a pending invitation without retyping its code.
  copied.value = manualCopy.value = false
  if (!pending.value) invitation.value = undefined
}, { immediate: true })

const needsInvite = computed(() => props.open && !invitation.value && (!props.anchor || checked.value && (!linked.value || newChat.value)))
watch([needsInvite, attempt, () => props.projectId], async ([needed,,project], _, onCleanup) => {
  if (!needed) return
  let active = true
  onCleanup(() => { active = false })
  try {
    const invite = await api.inviteAgent(project ? '?project=' + encodeURIComponent(project) : '')
    if (!active) return
    if (!invite.url) throw new Error('连接服务版本不匹配，请刷新后重试')
    invitation.value = invite
  } catch (e) {
    if (active) error.value = (e as Error).message
  }
}, { immediate: true })

watch(() => props.open && pending.value && !manual.value && !connected.value && !busy.value && invitation.value?.ticket,
  (ticket, _, onCleanup) => {
    if (!ticket) return
    let stopped = false
    let timer: number
    const started = Date.now()
    const refresh = async () => {
      if (document.hidden) {
        document.addEventListener('visibilitychange', refresh, { once: true })
        return
      }
      try {
        const result = await api.agentReady(ticket)
        if (stopped) return
        if (result.reused) {
          connected.value = 'reused'
          const project = props.projectId
          loadLinks(project).then(devices => {
            if (props.projectId === project && connected.value === 'reused') links.value = devices
          }).catch(e => { if (props.open) error.value = e.message })
          return
        }
        ready.value = result.code || ''
        timer = window.setTimeout(refresh, ready.value ? 15000 : Date.now() - started < 60000 ? 1500 : 5000)
      } catch (e) {
        if (stopped) return
        if (e instanceof ApiError && e.status === 404) {
          reset()
          expired.value = true
        } else {
          manual.value = true
          error.value = '暂时无法自动获取连接码，请填入 AI 对话中的连接码。'
        }
      }
    }
    onCleanup(() => {
      stopped = true
      window.clearTimeout(timer)
      document.removeEventListener('visibilitychange', refresh)
    })
    void refresh()
  })

function close() {
  if (!busy.value) emit('close')
}
async function copy() {
  const current = invitation.value
  let fallback = false
  try {
    await navigator.clipboard.writeText(prompt.value)
  } catch {
    fallback = true
  }
  if (invitation.value === current) {
    expired.value = false
    manualCopy.value = fallback
    pending.value = copied.value = true
  }
}
async function approve() {
  if (busy.value || cleanCode.value.length !== 8) return
  busy.value = true
  error.value = ''
  try {
    const item = await api.connectAgent(cleanCode.value, props.projectId, shortLived.value)
    links.value.unshift(item)
    connected.value = 'new'
  } catch (e) {
    error.value = (e as Error).message
  } finally {
    busy.value = false
  }
}
async function disconnect() {
  const item = revoking.value
  revoking.value = null
  if (!item) return
  try {
    await api.disconnectAgent(item.id)
    links.value = links.value.filter(link => link.id !== item.id)
    if (connected.value || managing.value && !linked.value) close()
  } catch (e) {
    error.value = (e as Error).message
  }
}
</script>

<style scoped>
.agent-intro {
  z-index:50; width:min(358px,calc(100vw - 14px)); max-width:none;
  padding:19px 21px 17px; border-radius:13px; border-color:var(--border-hairline);
  transform-origin:top right; outline:none;
}
.agent-intro .dismiss {position:absolute;right:10px;top:12px;color:var(--text-tertiary)}
.agent-intro h3 {font-size:18px;line-height:1.5;font-weight:630;margin:0 14px 7px 0;text-wrap:balance}
.agent-intro em {position:relative;font-style:normal;color:#205fc2;white-space:nowrap}
:global([data-theme="dark"] .agent-intro em) {color:#8cb8f4}
.agent-intro em svg {position:absolute;width:106%;height:.32em;left:-3%;bottom:-.22em;pointer-events:none}
@media (prefers-reduced-motion:no-preference) {
  .draw {stroke-dasharray:1;animation:underline .3s ease-out}
  @keyframes underline {from {stroke-dashoffset:1} to {stroke-dashoffset:0}}
}
.agent-intro .prompt,.agent-intro p {font-size:14px;color:var(--text-secondary)}
.agent-intro .prompt {display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:2px}
.prompt .btn {font-size:13px;min-height:22px;color:var(--brand-text);padding:0 2px;font-weight:550}
.agent-intro p {text-wrap:balance}
.agent-intro .examples {color:var(--text-tertiary);font-size:13px;margin-bottom:14px;word-spacing:1px}
.agent-intro .chat-only {color:var(--text-tertiary);font-size:12px;text-align:center;margin-top:8px}
.agent-intro .invite {margin-top:14px;width:100%}
.agent-intro .row {margin-top:8px}
.agent-intro [role=alert] {color:var(--danger-text)}
@media(max-width:365px) {
  .agent-intro {padding:16px 14px}
  .agent-intro h3 {font-size:16px}
  .agent-intro .dismiss {right:5px;top:6px}
  .agent-intro .prompt {font-size:13px}
  .prompt .btn,.agent-intro .examples {font-size:12px;word-spacing:0}
}
.modal-body { display: flex; flex-direction: column; gap: 20px; font-size: 14px; }
.start > .btn:not(.manual-code) { width:100%; margin-block:18px 8px; }
.manual-code { display:flex; margin-left:auto; }
p { margin:0; line-height:1.65; overflow-wrap:anywhere; }
.target { display:flex; gap:8px; align-items:center; flex-wrap:wrap; margin-bottom:14px; color:var(--brand-text); font-weight:550; }
.target span { overflow-wrap:anywhere; }
.access { font-size:13px; color:var(--text-secondary); margin:-6px 0 14px; }
.copied { display:block; color:var(--success-text); font-weight:600; }
.row, .success, .duration { display:flex; align-items:center; gap:8px; }
.row { justify-content:space-between; }
strong { display:block; margin-block:14px; font-size:26px; color:var(--brand-text); letter-spacing:.08em; }
.scope { margin:16px 0; overflow-wrap:anywhere; line-height:1.6; }
.duration { margin-right:auto; font-size:13px; }
textarea { width:100%; resize:vertical; min-height:96px; margin-top:12px; font-size:13px; }
.more { border-top:1px solid var(--border-hairline); padding-top:12px; font-size:13px; color:var(--text-secondary); }
.more .row { margin-top:12px; }
.success { color:var(--brand-text); margin-bottom:12px; }
.more svg { transition: transform var(--dur-fast) var(--ease-out); }
.duration .base-select {width:auto}
.more .expanded { transform: rotate(90deg); }
.more .row span { white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.client { flex:1; color:var(--text-primary); font-weight:500; }
.permission { max-width:45%; }
.more .row .btn { flex:none; }
[role="alert"] { color: var(--danger-text); }
@media(max-width: 440px) {
  form .row { flex-wrap:wrap; }
  .row .btn { padding-inline: 6px; font-size: 12px; }
}
</style>
