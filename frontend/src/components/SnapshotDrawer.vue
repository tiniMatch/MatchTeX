<template>
  <Transition name="drawer">
    <div v-if="open" class="drawer-backdrop" @click.self="$emit('close')">
      <div class="drawer-panel" v-dialog-focus="() => $emit('close')" role="dialog" aria-modal="true" aria-label="历史版本">
        <div class="modal-header">
          <h2 class="modal-title">历史版本</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="$emit('close')">
            <X :size="18" :stroke-width="1.75" />
          </button>
        </div>

        <div class="drawer-body">
          <nav v-if="canEdit" class="snap-tabs" aria-label="历史类型">
            <button class="snap-tab" :aria-pressed="writing" :class="{active:writing}" @click="writing=true">找回文字</button>
            <button class="snap-tab" :aria-pressed="!writing" :class="{active:!writing}" @click="writing=false">恢复整篇</button>
          </nav>
          <WritingHistory v-if="canEdit && writing" :project-id="projectId" :user-id="userId" :main-file="mainFile"
            @restored="emit('restored'); loadList()" />
          <template v-else>
          <div v-if="canEdit" class="snap-create">
            <input
              v-model="label"
              class="field-input"
              placeholder="版本名称（可选）"
              @keydown.enter="createSnap"
            />
            <button class="btn btn-primary" :disabled="creating || loading" @click="createSnap">
              {{ creating ? '保存中...' : '保存版本' }}
            </button>
          </div>

          <div v-if="snapshots.length" class="snap-filter-bar">
            <div class="snap-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                :aria-selected="filterTab === 'all'"
                class="snap-tab"
                :class="{ active: filterTab === 'all' }"
                @click="filterTab = 'all'"
              >
                全部 <span class="tab-num tabular">{{ snapshots.length }}</span>
              </button>
              <button
                type="button"
                role="tab"
                :aria-selected="filterTab === 'manual'"
                class="snap-tab"
                :class="{ active: filterTab === 'manual' }"
                @click="filterTab = 'manual'"
              >
                手动 <span class="tab-num tabular">{{ manualCount }}</span>
              </button>
              <button
                type="button"
                role="tab"
                :aria-selected="filterTab === 'auto'"
                class="snap-tab"
                :class="{ active: filterTab === 'auto' }"
                @click="filterTab = 'auto'"
              >
                自动 <span class="tab-num tabular">{{ autoCount }}</span>
              </button>
            </div>

          </div>

          <div v-if="loading" class="snap-empty">加载版本中...</div>
          <div v-else-if="!snapshots.length" class="snap-empty">
            <History :size="36" :stroke-width="1.4" class="empty-ic" />
            <div>还没有整篇论文的历史版本</div>
          </div>
          <div v-else-if="!filteredSnapshots.length" class="snap-empty">
            <div>当前分类下暂无版本</div>
          </div>

          <TransitionGroup v-else name="list-row" tag="div" class="snap-list">
            <div
              v-for="s in filteredSnapshots"
              :key="s.id"
              class="snap-row"
              tabindex="0" @keydown.enter.self="inspectDiff(s)" @keydown.space.self.prevent="inspectDiff(s)"
              :class="{ active: selectedSnap?.id === s.id }"
              @click="inspectDiff(s)"
            >
              <div class="snap-main">
                <div class="snap-title-line">
                  <span
                    class="snap-kind"
                    :class="s.trigger_type === 'manual' ? 'kind-manual' : 'kind-auto'"
                  >
                    {{ s.trigger_type === 'manual' ? '手动' : '自动' }}
                  </span>
                  <span class="snap-label truncate" :title="s.label">{{ s.label }}</span>
                </div>
                <div class="snap-meta tabular">
                  {{ s.creator_name }} · {{ formatTime(s.created_at) }} · {{ formatBytes(s.size_bytes) }}
                </div>
              </div>
              <div v-if="canEdit" class="snap-actions" @click.stop>
                <button
                  class="btn btn-outline btn-sm"
                  :disabled="restoring || deleting"
                  @click="confirmRestore(s)"
                >
                  <RotateCcw :size="13" :stroke-width="1.75" />
                  恢复
                </button>
                <button
                  v-if="isOwner" class="btn btn-ghost btn-icon act-danger"
                  data-tip="删除版本"
                  aria-label="删除版本"
                  :disabled="restoring || deleting"
                  @click="confirmDelete(s)"
                >
                  <Trash2 :size="14" :stroke-width="1.75" />
                </button>
              </div>
            </div>
          </TransitionGroup>

          <!-- Diff 预览区 -->
          <Transition name="tab-content" mode="out-in">
            <div v-if="selectedSnap" :key="selectedSnap.id" class="diff-section">
              <div class="diff-header">
                <span class="diff-title">与当前版本的变更对比（{{ selectedSnap.label }}）</span>
              </div>
              <div v-if="diffLoading" class="snap-empty">正在计算差异...</div>
              <div v-else-if="diffError" class="snap-empty" role="alert">{{ diffError }}</div>
              <div v-else-if="!diffs.length" class="snap-empty">未发现文本差异（不比较图片等附件）</div>
              <div v-else class="diff-files">
                <div v-for="f in diffs" :key="f.path" class="diff-file">
                  <div class="diff-file-bar">
                    <span class="mono">{{ f.path }}</span>
                    <span class="tabular">
                      <span class="diff-add">+{{ f.additions }}</span>
                      <span class="diff-del">-{{ f.deletions }}</span>
                    </span>
                  </div>
                  <pre class="diff-code mono"><span v-for="(ln,idx) in contextLines(f)" :key="idx" :class="'dl-' + ln.tag">{{ ln.tag === 'insert' ? '+' : ln.tag === 'delete' ? '-' : ' ' }} {{ ln.content.replace(/\r?\n$/, '') }}</span></pre>
                </div>
              </div>
            </div>
          </Transition>
          </template>
        </div>
      </div>
    </div>
  </Transition>

  <ActionDialog
    :open="!!pendingRestore"
    mode="confirm"
    title="恢复历史版本"
    :description="pendingRestore ? `确定恢复到版本「${pendingRestore.label}」？当前内容也会保留在历史版本中。` : ''"
    confirm-text="确认恢复"
    :danger="true"
    @cancel="pendingRestore = null"
    @confirm="executeRestore"
  />

  <ActionDialog
    :open="!!pendingDelete"
    mode="confirm"
    title="删除历史版本"
    :description="pendingDelete ? `确定永久删除版本「${pendingDelete.label}」？删除后无法找回，不会影响当前工作区内容。` : ''"
    confirm-text="确认删除"
    :danger="true"
    @cancel="pendingDelete = null"
    @confirm="executeDelete"
  />

</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { History, RotateCcw, Trash2, X } from 'lucide-vue-next'
import { api } from '../api'
import { confirmProjectEdits } from '../editor/collabSession'
import { useToast } from '../composables/useToast'
import WritingHistory from './WritingHistory.vue'
import ActionDialog from './ActionDialog.vue'
import type { FileDiff, Snapshot } from '../types'

const props = defineProps<{
  open: boolean
  projectId: string
  userId: number
  mainFile: string
  canEdit: boolean
  isOwner: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'restored'): void
}>()

const writing = ref(true)
const toast = useToast()
const snapshots = ref<Snapshot[]>([])
const filterTab = ref<'all' | 'manual' | 'auto'>('all')
const loading = ref(false)
const creating = ref(false)
const restoring = ref(false)
const deleting = ref(false)
const label = ref('')
const selectedSnap = ref<Snapshot | null>(null)
const pendingRestore = ref<Snapshot | null>(null)
const pendingDelete = ref<Snapshot | null>(null)
const diffs = ref<FileDiff[]>([])
const diffLoading = ref(false)
const diffError = ref('')
let diffRequest = 0

const manualCount = computed(() => snapshots.value.filter((s) => s.trigger_type === 'manual').length)
const autoCount = computed(() => snapshots.value.filter((s) => s.trigger_type !== 'manual').length)
const filteredSnapshots = computed(() => {
  if (filterTab.value === 'manual') {
    return snapshots.value.filter((s) => s.trigger_type === 'manual')
  }
  if (filterTab.value === 'auto') {
    return snapshots.value.filter((s) => s.trigger_type !== 'manual')
  }
  return snapshots.value
})

function formatTime(iso: string) {
  const d = new Date(iso)
  return `${d.getMonth() + 1}-${String(d.getDate()).padStart(2, '0')} ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

function formatBytes(b: number) {
  if (b < 1024) return `${b} B`
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`
  return `${(b / 1024 / 1024).toFixed(2)} MB`
}

async function loadList() {
  loading.value = true
  try {
    snapshots.value = await api.listSnapshots(props.projectId)
  } catch (e: any) {
    toast.show(e?.message || '读取版本失败', { tone: 'danger' })
  } finally {
    loading.value = false
  }
}

async function createSnap() {
  if (creating.value || loading.value) return
  creating.value = true
  const note = label.value.trim()
  try {
    await confirmProjectEdits(props.projectId)
    const snap = await api.createSnapshot(props.projectId, note)
    snapshots.value.unshift(snap)
    if (label.value.trim() === note) label.value = ''
    toast.show('版本已保存', { tone: 'success' })
  } catch (e: any) {
    toast.show(e?.message || '保存版本失败', { tone: 'danger' })
  } finally {
    creating.value = false
  }
}

// Lead with the changed passages. Keep a line on either side for context.
function contextLines(file: FileDiff) {
  const result: FileDiff['lines'] = []
  let gap = false
  file.lines.forEach((line, i, all) => {
    if (line.tag === 'equal' && (!i || all[i-1].tag === 'equal') &&
        (i === all.length - 1 || all[i+1].tag === 'equal')) {
      gap = true
      return
    }
    if (gap && result.length) result.push({tag:'equal', content:'…'})
    gap = false
    result.push(line)
  })
  return result
}

async function inspectDiff(s: Snapshot) {
  const request = ++diffRequest
  selectedSnap.value = s
  diffError.value = ''
  diffLoading.value = true
  try {
    await confirmProjectEdits(props.projectId)
    if (request !== diffRequest) return
    const result = await api.diffSnapshot(props.projectId, s.id)
    if (request !== diffRequest) return
    diffs.value = result
  } catch (e: any) {
    if (request === diffRequest) diffError.value = e?.message || '读取对比失败，请重新选择版本'
  } finally {
    if (request === diffRequest) diffLoading.value = false
  }
}

function confirmRestore(s: Snapshot) {
  pendingRestore.value = s
}

async function executeRestore() {
  const s = pendingRestore.value
  pendingRestore.value = null
  if (!s) return
  restoring.value = true
  try {
    await confirmProjectEdits(props.projectId)
    await api.restoreSnapshot(props.projectId, s.id)
    toast.show('已恢复至所选版本', { tone: 'success' })
    emit('restored')
    await loadList()
  } catch (e: any) {
    toast.show(e?.message || '恢复失败', { tone: 'danger' })
  } finally {
    restoring.value = false
  }
}

function confirmDelete(s: Snapshot) {
  pendingDelete.value = s
}

async function executeDelete() {
  const s = pendingDelete.value
  pendingDelete.value = null
  if (!s) return
  deleting.value = true
  try {
    await api.deleteSnapshot(props.projectId, s.id)
    snapshots.value = snapshots.value.filter((item) => item.id !== s.id)
    if (selectedSnap.value?.id === s.id) {
      selectedSnap.value = null
      diffs.value = []
    }
    toast.show('版本已删除')
  } catch (e: any) {
    toast.show(e?.message || '删除版本失败', { tone: 'danger' })
  } finally {
    deleting.value = false
  }
}


watch(
  () => props.open,
  (v) => {
    ++diffRequest
    if (v) {
      writing.value = true
      selectedSnap.value = null
      diffs.value = []
      filterTab.value = 'all'
      loadList()
    }
  }
)
</script>

<style scoped>
.drawer-backdrop {
  position: fixed;
  inset: 0;
  z-index: 55;
  display: flex;
  justify-content: flex-end;
  background: var(--bg-scrim);
  -webkit-tap-highlight-color: transparent;
}

.drawer-panel {
  width: min(644px, 100vw);
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border-left: 1px solid var(--border-strong);
  box-shadow: var(--shadow-elevated);
  will-change: transform;
}

.drawer-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 20px 24px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.snap-create {
  display: flex;
  gap: 8px;
  flex-shrink: 0;
}

.snap-filter-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-shrink: 0;
}

.snap-tabs {
  display: inline-flex;
  gap: 4px;
}

.snap-tab {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 9px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
  transition: background-color var(--dur-instant) var(--ease-out), color var(--dur-fast) var(--ease-out);
}

.snap-tab:hover:not(.active) {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.snap-tab.active {
  background: var(--brand-soft);
  color: var(--brand-text);
  font-weight: 600;
}

.tab-num {
  font-size: 11.5px;
  opacity: 0.8;
}

.btn-xs {
  padding: 3px 8px;
  font-size: 12px;
  height: 26px;
}

.snap-list {
  flex-shrink: 0;
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
}

.snap-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--border-hairline);
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: background-color var(--dur-instant) var(--ease-out);
}

.snap-row:last-child {
  border-bottom: none;
}

.snap-row:hover {
  background: var(--bg-subtle);
}

.snap-row:active {
  background: var(--bg-pressed);
}

.snap-row.active {
  background: var(--brand-soft);
}

.snap-main {
  flex: 1;
  min-width: 0;
}

.snap-title-line {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.snap-kind {
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: var(--radius-xs);
  flex-shrink: 0;
}

.kind-manual {
  background: var(--brand-soft);
  color: var(--brand-text);
}

.kind-auto {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.snap-actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.act-danger:hover:not(:disabled) {
  color: var(--danger-text);
  background: var(--danger-soft);
}

.snap-label {
  font-size: 13.5px;
  font-weight: 500;
  min-width: 0;
}

.snap-meta {
  font-size: 12px;
  color: var(--text-secondary);
  margin-top: 3px;
}

.snap-empty {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 28px 12px;
  color: var(--text-secondary);
  font-size: 13px;
}

.empty-ic {
  color: var(--text-tertiary);
}

.diff-section {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.diff-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.diff-files {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.diff-file {
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--bg-surface);
}

.diff-file-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 10px;
  font-size: 12px;
  background: var(--bg-subtle);
  border-bottom: 1px solid var(--border-hairline);
}

.diff-add {
  color: var(--success-text);
  margin-right: 6px;
  font-weight: 600;
}

.diff-del {
  color: var(--danger-text);
  font-weight: 600;
}

.diff-code {
  margin: 0;
  padding: 8px 0;
  max-height: 280px;
  overflow: auto;
  font-size: 12px;
  line-height: 1.5;
}

.diff-code span {
  display: block;
  padding: 0 10px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.dl-insert {
  background: var(--success-soft);
  color: var(--success-text);
}

.dl-delete {
  background: var(--danger-soft);
  color: var(--danger-text);
}
</style>
