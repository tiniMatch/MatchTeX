<template>
  <Transition name="fade">
    <div v-if="open" class="modal-backdrop" @click.self="$emit('cancel')">
      <div class="modal-panel action-dialog" v-dialog-focus="() => $emit('cancel')" role="dialog" aria-modal="true" :aria-labelledby="titleId">
        <div class="modal-header">
          <h2 :id="titleId" class="modal-title">{{ title }}</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="$emit('cancel')">
            <X :size="18" :stroke-width="1.75" />
          </button>
        </div>

        <div class="modal-body dialog-body">
          <p v-if="description" class="dialog-desc">{{ description }}</p>
          <div v-if="mode === 'prompt'" class="dialog-field">
            <label v-if="inputLabel" class="field-label" :for="inputId">{{ inputLabel }}</label>
            <input
              :id="inputId"
              ref="inputEl"
              v-model="draft"
              class="field-input"
              :placeholder="placeholder"
              @keydown.enter.prevent="!$event.repeat && handleConfirm()"
            />
            <div v-if="errorMsg" class="dialog-err">{{ errorMsg }}</div>
          </div>
        </div>

        <div class="modal-footer">
          <button class="btn btn-secondary" @click="$emit('cancel')">{{ cancelText }}</button>
          <button
            class="btn"
            :class="danger ? 'btn-danger' : 'btn-primary'"
            @click="handleConfirm"
          >
            {{ confirmText }}
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import { X } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    open: boolean
    mode: 'confirm' | 'prompt'
    title: string
    description?: string
    inputLabel?: string
    placeholder?: string
    initialValue?: string
    confirmText?: string
    cancelText?: string
    danger?: boolean
  }>(),
  {
    description: '',
    inputLabel: '',
    placeholder: '',
    initialValue: '',
    confirmText: '确定',
    cancelText: '取消',
    danger: false,
  }
)

const emit = defineEmits<{
  (e: 'confirm', value: string): void
  (e: 'cancel'): void
}>()

const uid = Math.random().toString(36).slice(2, 8)
const titleId = `dlg-title-${uid}`
const inputId = `dlg-input-${uid}`
const draft = ref('')
const errorMsg = ref('')
const inputEl = ref<HTMLInputElement | null>(null)

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      draft.value = props.initialValue
      errorMsg.value = ''
      if (props.mode === 'prompt') {
        nextTick(() => {
          inputEl.value?.focus()
          inputEl.value?.select()
        })
      }
    }
  }
)

function handleConfirm() {
  if (props.mode === 'prompt') {
    const val = draft.value.trim()
    if (!val) {
      errorMsg.value = '内容不能为空'
      return
    }
    emit('confirm', val)
  } else {
    emit('confirm', '')
  }
}
</script>

<style scoped>
.action-dialog {
  width: min(400px, calc(100vw - 32px));
}

.dialog-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.dialog-desc {
  margin: 0;
  font-size: 14px;
  line-height: 1.55;
  color: var(--text-secondary);
}

.dialog-err {
  margin-top: 6px;
  font-size: 12.5px;
  color: var(--danger-text);
}
</style>
