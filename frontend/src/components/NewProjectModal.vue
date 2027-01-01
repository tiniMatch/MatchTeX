<template>
  <Transition name="fade">
    <div v-if="open" class="modal-backdrop" @click.self="close">
      <div class="modal-panel gallery" v-dialog-focus="close" role="dialog" aria-modal="true" aria-labelledby="np-title">
        <div class="modal-header">
          <h2 id="np-title" class="modal-title">新建论文</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" :disabled="submitting" @click="close">
            <X :size="18" :stroke-width="1.75" />
          </button>
        </div>

        <div class="modal-body np-layout">
          <div class="np-choice">
            <div v-if="categories.length > 1" ref="catsEl" class="np-cats sliding-track" role="tablist" aria-label="模板分类">
              <span
                class="sliding-pill cat-pill"
                :class="{ ready: catIndReady }"
                :style="catIndStyle"
                aria-hidden="true"
              />
              <button
                v-for="cat in categories"
                :key="cat"
                role="tab"
                :aria-selected="activeCat === cat"
                class="cat-btn"
                :class="{ active: activeCat === cat }"
                :disabled="submitting"
                @click="selectCategory(cat)"
              >
                {{ cat }}
              </button>
            </div>

            <div class="np-content">
              <div class="tpl-grid" role="radiogroup" aria-label="选择模板">
                <button
                  v-for="tpl in filteredTemplates"
                  :key="tpl.code"
                  type="button"
                  role="radio"
                  :aria-checked="selectedCode === tpl.code"
                  class="tpl-card"
                  :class="{ selected: selectedCode === tpl.code }"
                  :disabled="submitting"
                  @click="selectedCode = tpl.code"
                >
                  <div class="tpl-top">
                    <span class="tpl-name">{{ tpl.name }}</span>
                    <span class="tpl-badge">{{ tpl.badge }}</span>
                  </div>
                  <p class="tpl-desc">{{ tpl.description }}</p>
                </button>
              </div>
            </div>
          </div>
          <TemplatePreview v-if="selected" :key="selectedCode" :code="selectedCode" :name="selected.name"/>
          <div v-if="errorMsg" class="err-line" role="alert">{{ errorMsg }}</div>
        </div>

        <form class="modal-footer" novalidate @submit.prevent="submit('template')">
          <button type="button" class="btn btn-tinted adapt" :disabled="submitting" @click="submit('ai')">
            <Bot :size="16" />让 AI 适配自己的模板
          </button>
          <div class="np-name">
            <label for="np-name">项目名称<span aria-hidden="true">（必填）</span></label>
            <div class="np-field">
              <input
                id="np-name" ref="nameInput" v-model="projectName" class="field-input"
                data-initial-focus maxlength="100" required :disabled="submitting"
                :aria-invalid="nameMissing" :aria-describedby="nameMissing ? 'np-error' : undefined"
                placeholder="例如：数据结构期末论文"
              />
              <span v-if="nameMissing" id="np-error" role="alert">请填写项目名称</span>
            </div>
          </div>
          <button type="submit" class="btn btn-primary" :disabled="submitting || !selected">
            {{ creating === 'template' ? '创建中...' : '创建并进入' }}
          </button>
        </form>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import TemplatePreview from './TemplatePreview.vue'
import { Bot, X } from 'lucide-vue-next'
import { api } from '../api'
import { useSlidingIndicator } from '../composables/useSlidingIndicator'
import type { Project, TemplateMeta } from '../types'

const props = defineProps<{
  open: boolean
  templates: TemplateMeta[]
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'created', project: Project, adapt:boolean): void
}>()

const activeCat = ref('通用')
const catsEl = ref<HTMLElement | null>(null)
const {
  indicatorStyle: catIndStyle,
  indicatorReady: catIndReady,
  refreshIndicator: refreshCatIndicator,
} = useSlidingIndicator(catsEl, activeCat, { mode: 'pill' })
const selectedCode = ref('blank-zh')
const selected = computed(() => props.templates.find(t => t.code === selectedCode.value))

const nameInput = ref<HTMLInputElement>()
const projectName = ref('')
const title = computed(() => projectName.value.trim())
const triedCreate = ref(false)
const nameMissing = computed(() => triedCreate.value && !title.value)
const creating = ref<'template' | 'ai' | null>(null)
const submitting = computed(() => creating.value !== null)
const errorMsg = ref('')

const categories = computed(() => {
  const cats = new Set<string>()
  for (const t of props.templates) cats.add(t.category)
  return Array.from(cats)
})

const filteredTemplates = computed(() => {
  return props.templates.filter((t) => t.category === activeCat.value)
})

function selectCategory(category: string) {
  activeCat.value = category
  const visible = filteredTemplates.value
  if (visible.length && !visible.some(t => t.code === selectedCode.value)) selectedCode.value = visible[0].code
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      projectName.value = ''
      selectedCode.value = 'blank-zh'
      selectCategory('通用')
      errorMsg.value = ''
      refreshCatIndicator()
      triedCreate.value = false
    }
  }
)
watch(() => categories.value.length, () => refreshCatIndicator())

function close() {
  if (!submitting.value) emit('close')
}

async function submit(action: 'template' | 'ai') {
  const adapt = action === 'ai'
  if (submitting.value || (!adapt && !selected.value)) return
  errorMsg.value = ''
  triedCreate.value = !adapt
  if (nameMissing.value) {
    nameInput.value?.focus()
    return
  }
  creating.value = action
  try {
    const project = await api.createProject({
      title: title.value || '未命名论文',
      template_code: adapt ? 'blank-zh' : selectedCode.value,
    })
    emit('created', project, adapt)
  } catch (e: any) {
    errorMsg.value = e?.message || '创建失败，请重试'
  } finally {
    creating.value = null
  }
}
</script>

<style scoped>
.modal-panel.gallery {
  width: min(920px, 96vw);
  max-width: 100%;
  height: min(740px, 92dvh);
  max-height: 100%;
}
.modal-footer { padding: 18px 20px 30px; gap: 12px }
.adapt { margin-right: auto }
.np-name {
  display: flex;
  align-items: center;
  gap: 4px;
  width: 430px;
  min-width: 0;
}
.np-name label { flex: none; font-weight: 550 }
.np-name label span { color: var(--text-secondary); font-size: 13px; font-weight: 400 }
.np-field { flex: 1; min-width: 0; position: relative }
.np-field input, .modal-footer .btn-primary { height: 38px }
.np-field input { background: var(--bg-elevated) }
.np-field input[aria-invalid="true"] {
  border-color: var(--danger-text);
  box-shadow: 0 0 0 1px var(--danger-text);
}
#np-error { position: absolute; top: 100%; left: 0; padding-top: 4px; font-size: 13px; color: var(--danger-text) }
.modal-body.np-layout {
  padding:0;
  display:grid;
  grid-template-columns: minmax(300px, 39%) 1fr;
  grid-template-rows: minmax(0,1fr);
  min-height:0;
  flex:1;
}
.np-choice {min-height:0;display:flex;flex-direction:column;gap:14px;padding:16px}
.np-cats {display:flex;gap:4px;flex:none}
.np-cats button {flex:1;text-align:center}
.np-content {overflow-y:auto;overscroll-behavior:contain}
.cat-pill {
  border-radius: var(--radius-sm);
  background: var(--brand-soft);
}

.cat-btn {
  position: relative;
  z-index: 1;
  text-align: left;
  padding: 7px 10px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: color var(--dur-fast) var(--ease-out), background-color var(--dur-instant) var(--ease-out);
}

.cat-btn:hover:not(.active) {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.cat-btn.active {
  color: var(--brand-text);
  font-weight: 600;
}

.np-content {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}

.tpl-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 10px;
}

.tpl-card {
  text-align: left;
  padding: 14px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition:
    transform var(--dur-instant) var(--ease-out),
    border-color var(--dur-fast) var(--ease-out),
    background-color var(--dur-fast) var(--ease-out),
    box-shadow var(--dur-fast) var(--ease-out);
}

.tpl-card:hover {
  background: var(--bg-subtle);
}

.tpl-card:active {
  transform: scale(0.985);
}

.tpl-card.selected {
  border-color: var(--brand-text);
  box-shadow: inset 0 0 0 1px var(--brand-text);
  background: var(--brand-soft);
}

.tpl-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
}

.tpl-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.tpl-badge {
  flex-shrink: 0;
  padding: 2px 7px;
  border-radius: var(--radius-xs);
  font-size: 11.5px;
  font-weight: 600;
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.tpl-card.selected .tpl-badge {
  background: var(--brand-fill);
  color: var(--on-brand);
}

.tpl-desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.45;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}


.err-line {grid-column:1/-1;padding:4px 16px;color:var(--danger-text);font-size:13px}
@media (max-width: 680px) {
  .modal-panel.gallery {height:94dvh}
  .np-name {order:-1; width:100%; margin-bottom:18px}
  .modal-body.np-layout {grid-template-columns:100%;grid-template-rows:auto minmax(0,1fr)}
  .np-choice {padding:10px;gap:8px}
  .tpl-grid {grid-template-columns:repeat(2,minmax(0,1fr));grid-template-rows:repeat(2,44px);gap:5px}
  .tpl-card {padding:7px;min-height:42px}
  .tpl-top {margin:0}
  .tpl-name {font-size:13px}
  .tpl-desc,.tpl-badge {display:none}
  .modal-footer {padding:10px;gap:6px;flex-wrap:wrap}
  .modal-footer .btn {padding-inline:8px;font-size:13px;white-space:normal}
}
</style>
