<template>
  <div ref="rootEl" class="base-select" :class="[`sz-${size}`, { open: isOpen, disabled }]">
    <button
      ref="triggerEl"
      :id="id"
      type="button"
      class="bs-trigger"
      :disabled="disabled"
      role="combobox"
      aria-haspopup="listbox"
      :aria-expanded="isOpen"
      :aria-controls="isOpen ? listboxId : undefined"
      :aria-activedescendant="isOpen && highlighted >= 0 ? optionId(highlighted) : undefined"
      :aria-label="ariaLabel"
      @click="toggle"
      @keydown="onKeydown"
    >
      <span class="bs-label truncate">{{ activeLabel }}</span>
      <ChevronDown
        :size="size === 'sm' ? 13 : 15"
        :stroke-width="2"
        class="bs-caret"
        :class="{ rotated: isOpen }"
        aria-hidden="true"
      />
    </button>

    <Teleport to="body">
      <Transition name="bs-pop">
        <div
          v-if="isOpen"
          ref="menuEl"
          :id="listboxId"
          :aria-label="ariaLabel"
          class="bs-menu"
          :data-place="menuPlacement"
          role="listbox"
          :style="menuStyle"
        >
          <button
            v-for="(opt, i) in options"
            :key="String(opt.value)"
            :disabled="opt.disabled"
            type="button"
            :id="optionId(i)"
            tabindex="-1"
            role="option"
            :aria-selected="opt.value === modelValue"
            class="bs-option"
            :class="{ active: opt.value === modelValue, highlighted: i === highlighted }"
            @mousedown.prevent
            @pointermove="!opt.disabled && (highlighted = i)"
            @click="choose(opt.value)"
          >
            <span class="truncate">{{ opt.label }}</span>
            <Check v-if="opt.value === modelValue" :size="14" :stroke-width="2.2" class="bs-check" />
          </button>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<script setup lang="ts" generic="T extends string | number | boolean">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId } from 'vue'
import { Check, ChevronDown } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    modelValue: T
    options: { value:T; label:string; disabled?:boolean }[]
    size?: 'sm' | 'md'
    disabled?: boolean
    id?: string
    ariaLabel?: string
  }>(),
  {
    size: 'md',
    disabled: false,
    id: undefined,
    ariaLabel: undefined,
  }
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: T): void
  (e: 'change', value: T): void
}>()

const listboxId = useId()
const highlighted = ref(-1)
const triggerEl = ref<HTMLButtonElement | null>(null)
const optionId = (index: number) => `${listboxId}-option-${index}`
const rootEl = ref<HTMLElement | null>(null)
const menuEl = ref<HTMLElement | null>(null)
const isOpen = ref(false)
const menuPlacement = ref<'bottom' | 'top'>('bottom')
const menuStyle = ref<Record<string, string>>({})

const activeLabel = computed(() => {
  return props.options.find((o) => o.value === props.modelValue)?.label ?? props.modelValue
})

async function updatePosition() {
  if (!rootEl.value) return
  const rect = rootEl.value.getBoundingClientRect()
  const minWidth = Math.max(rect.width, 132)
  let top = rect.bottom + 5
  let left = rect.left
  let originY: 'top' | 'bottom' = 'top'
  let originX: 'left' | 'right' = 'left'

  menuPlacement.value = 'bottom'
  menuStyle.value = {
    top: `${top}px`,
    left: `${left}px`,
    minWidth: `${minWidth}px`,
    transformOrigin: `${originY} ${originX}`,
  }

  await nextTick()
  if (!menuEl.value) return
  const {offsetHeight:height, offsetWidth:width} = menuEl.value
  const pad = 10

  if (top + height > window.innerHeight - pad && rect.top > window.innerHeight - rect.bottom) {
    top = Math.max(pad, rect.top - 5 - height)
    originY = 'bottom'
    menuPlacement.value = 'top'
  }
  const available=(originY==='bottom' ? rect.top : window.innerHeight-rect.bottom)-pad-5
  if (originY==='bottom') top=rect.top-5-Math.min(height,available)
  if (left + width > window.innerWidth - pad) {
    left = Math.max(pad, window.innerWidth - pad - width)
    originX = 'right'
  }

  menuStyle.value = {
    maxHeight: Math.min(360,Math.max(0,available))+'px',
    top: `${top}px`,
    left: `${left}px`,
    minWidth: `${minWidth}px`,
    transformOrigin: `${originY} ${originX}`,
  }
}

function open() {
  if (props.disabled || !props.options.length) return
  highlighted.value = Math.max(0, props.options.findIndex((opt) => opt.value === props.modelValue))
  isOpen.value = true
  updatePosition()
}

function toggle() {
  if (isOpen.value) close()
  else open()
}

function close() {
  isOpen.value = false
}

function choose(val: T) {
  close()
  triggerEl.value?.focus({ preventScroll: true })
  if (val !== props.modelValue) {
    emit('update:modelValue', val)
    emit('change', val)
  }
}

function onKeydown(ev: KeyboardEvent) {
  if (ev.isComposing || ev.keyCode===229) return
  if (ev.key === 'Escape' && isOpen.value) {
    ev.preventDefault()
    ev.stopPropagation()
    close()
    return
  }
  if (ev.key === 'Tab') {
    close()
    return
  }
  if (ev.key === 'Enter' || ev.key === ' ') {
    ev.preventDefault()
    if (ev.repeat) return
    const option = props.options[highlighted.value]
    if (!isOpen.value) open()
    else if (option && !option.disabled) choose(option.value)
    return
  }
  if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
    ev.preventDefault()
    if (!isOpen.value) {
      open()
      return
    }
    const direction = ev.key === 'ArrowDown' ? 1 : -1
    for (let i=0; i<props.options.length; i++) {
      highlighted.value = (highlighted.value + direction + props.options.length) % props.options.length
      if (!props.options[highlighted.value].disabled) break
    }
    document.getElementById(optionId(highlighted.value))?.scrollIntoView({ block: 'nearest' })
  }
}

function onViewportScroll(ev: Event) {
  if (ev.target instanceof Node && menuEl.value?.contains(ev.target)) return
  close()
}

function onDocClick(ev: MouseEvent) {
  if (!isOpen.value) return
  const t = ev.target as Node
  if (rootEl.value?.contains(t) || menuEl.value?.contains(t)) return
  close()
}

onMounted(() => {
  document.addEventListener('pointerdown', onDocClick, true)
  window.addEventListener('resize', close)
  window.addEventListener('scroll', onViewportScroll, true)
})

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocClick, true)
  window.removeEventListener('resize', close)
  window.removeEventListener('scroll', onViewportScroll, true)
})
</script>

<style scoped>
.base-select {
  position: relative;
  display: inline-block;
  width: 100%;
}

.bs-trigger {
  width: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-control);
  background: var(--bg-subtle);
  color: var(--text-primary);
  font-family: inherit;
  font-weight: 500;
  line-height: 1;
  cursor: pointer;
  white-space: nowrap;
  transition: background var(--dur-press), border-color var(--dur-press);
}

.sz-md .bs-trigger {
  height: 36px;
  padding: 0 10px 0 11px;
  font-size: 14px;
}

.sz-sm .bs-trigger {
  height: 28px;
  padding: 0 9px 0 10px;
  font-size: 12.5px;
}

.bs-trigger:hover:not(:disabled) {
  background: var(--bg-pressed);
}

.base-select.open .bs-trigger {
  background: var(--bg-surface);
  border-color: var(--brand-text);
  box-shadow: 0 0 0 1px var(--brand-text);
}

.bs-trigger:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.bs-label {
  flex: 1;
  text-align: left;
  min-width: 0;
}

.bs-caret {
  color: var(--text-secondary);
  flex-shrink: 0;
  transition: transform var(--dur-fast) var(--ease-out);
}

.bs-caret.rotated {
  transform: rotate(180deg);
}

</style>
