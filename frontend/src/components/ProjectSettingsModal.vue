<template>
  <Transition name="fade">
    <div v-if="open" class="modal-backdrop" @click.self="$emit('close')">
      <div class="modal-panel" v-dialog-focus="() => $emit('close')" role="dialog" aria-modal="true" aria-labelledby="ps-title">
        <div class="modal-header">
          <h2 id="ps-title" class="modal-title">设置</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="$emit('close')">
            <X :size="18" :stroke-width="1.75" />
          </button>
        </div>

        <div class="modal-body ps-body">
          <div v-if="canEdit" class="form-row">
            <label class="field-label" for="ps-name">项目名称</label>
            <input id="ps-name" v-model="projectName" class="field-input" maxlength="100" placeholder="未命名论文" />
          </div>
          <div class="ps-group">
            <div class="form-row">
              <label class="field-label" for="ps-theme">主题</label>
              <BaseSelect id="ps-theme" :options="themes" aria-label="主题"
                v-model="draftTheme" />
            </div>
          </div>
          <details>
            <summary><ChevronRight :size="14" aria-hidden="true" />源码与编译</summary>
            <div class="ps-group">
              <div class="form-row">
                <label class="field-label" for="ps-compiler">编译器</label>
                <BaseSelect
                  id="ps-compiler"
                  v-model="compiler"
                  :options="COMPILER_OPTIONS"
                  :disabled="!canEdit"
                  aria-label="编译器"
                />
              </div>
              <div class="form-row">
                <label class="field-label" for="ps-mainfile">编译主文件</label>
                <BaseSelect
                  id="ps-mainfile"
                  v-model="mainFile"
                  :options="texFileOptions"
                  :disabled="!canEdit"
                  aria-label="编译主文件"
                />
              </div>
              <div class="form-row">
                <label class="field-label tabular" for="ps-fontsize">代码字号（{{ fontSize }}px）</label>
                <input
                  id="ps-fontsize"
                  v-model.number="fontSize"
                  type="range"
                  min="12"
                  max="20"
                  step="1"
                  class="range-input"
                />
              </div>

              <button
                type="button"
                role="checkbox"
                :aria-checked="wordWrap"
                class="check-row"
                @click="wordWrap = !wordWrap"
              >
                <span class="check-box" :class="{ checked: wordWrap }">
                  <Transition name="check-pop">
                    <Check v-if="wordWrap" :size="13" :stroke-width="2.5" />
                  </Transition>
                </span>
                <span>自动换行</span>
              </button>
            </div>
          </details>
        </div>

        <div class="modal-footer">
          <button class="btn btn-secondary" @click="$emit('close')">{{ canSave ? '取消' : '关闭' }}</button>
          <button v-if="canSave" class="btn btn-primary" :disabled="saving" @click="save">
            {{ saving ? '保存中...' : '保存设置' }}
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Check, ChevronRight, X } from 'lucide-vue-next'
import BaseSelect from './BaseSelect.vue'
import type { EditorPrefs, Project } from '../types'

import { useSession } from '../composables/useSession'

const { theme } = useSession()
const themes = [
  { value: 'light', label: '纸感浅色' },
  { value: 'dark', label: '深夜护眼' },
  { value: 'matchlight', label: '微光暖色' },
]
const draftTheme = ref(theme.value)

const COMPILER_OPTIONS = [
  { value: 'xelatex', label: 'XeLaTeX（中文论文推荐）' },
  { value: 'pdflatex', label: 'pdfLaTeX（纯英文 / 旧宏包）' },
  { value: 'lualatex', label: 'LuaLaTeX' },
]

const props = defineProps<{
  open: boolean
  project: Project
  texFiles: string[]
  editorPrefs: EditorPrefs
  canEdit: boolean
  isLoggedIn: boolean
}>()

const canSave = computed(() => props.canEdit || props.isLoggedIn)

const emit = defineEmits<{
  (e: 'close'): void
  (
    e: 'save',
    payload: {
      changes: Partial<Pick<Project,'title'|'compiler'|'main_file'>>
      expected?: Pick<Project,'main_file'|'compiler'>
      theme_pref: typeof theme.value
      editor_prefs: EditorPrefs
    }
  ): void
}>()

const compiler = ref<'xelatex' | 'pdflatex' | 'lualatex'>('xelatex')
const mainFile = ref('main.tex')
const projectName = ref('')
let opened:Pick<Project,'title'|'compiler'|'main_file'>
const fontSize = ref(14)
const wordWrap = ref(true)
const saving = ref(false)

const texFileOptions = computed(() =>
  props.texFiles.map((f) => ({ value: f, label: f }))
)

watch(
  () => props.open,
  (v) => {
    if (v) {
      const {title,compiler:engine,main_file}=props.project
      opened={title,compiler:engine,main_file}
      projectName.value = props.project.title
      draftTheme.value = theme.value
      compiler.value = props.project.compiler
      mainFile.value = props.project.main_file
      fontSize.value = props.editorPrefs.font_size
      wordWrap.value = props.editorPrefs.word_wrap
    }
  }
)

function save() {
  const title = projectName.value.trim() || '未命名论文'
  const changes:Partial<typeof opened>={}
  if (title!==opened.title) changes.title=title
  if (compiler.value!==opened.compiler) changes.compiler=compiler.value
  if (mainFile.value!==opened.main_file) changes.main_file=mainFile.value
  emit('save', {
    changes,
    expected: changes.main_file || changes.compiler ? {main_file:opened.main_file,compiler:opened.compiler} : undefined,
    theme_pref: draftTheme.value,
    editor_prefs: {
      ...props.editorPrefs,
      font_size: fontSize.value,
      word_wrap: wordWrap.value,
    },
  })
}
</script>

<style scoped>
.ps-body {
  display: flex;
  flex-direction: column;
  gap: 22px;
}

.ps-group {
  display: flex;
  flex-direction: column;
}

summary { display: flex; align-items: center; gap: 6px; list-style: none; cursor: pointer; color: var(--text-secondary); font-size: 14px; }
summary::-webkit-details-marker { display: none; }
summary svg { transition: transform var(--dur-fast) var(--ease-out); }
details[open] summary svg { transform: rotate(90deg); }
details .ps-group { margin-top: 14px; }

.ps-group > .form-row + .form-row,
.ps-group > .form-row + .check-row,
.ps-group > .check-row + .check-row {
  margin-top: 12px;
}

.range-input {
  width: 100%;
  accent-color: var(--brand-fill);
}

</style>
