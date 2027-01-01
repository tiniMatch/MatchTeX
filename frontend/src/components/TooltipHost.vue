<template>
  <Teleport to="body">
    <Transition name="tip-fade">
      <div
        v-if="visible && text"
        ref="tipEl"
        class="global-tooltip"
        :data-place="placement"
        :style="{ left: `${posX}px`, top: `${posY}px` }"
        role="tooltip"
      >
        {{ text }}
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'

const visible = ref(false)
const text = ref('')
const posX = ref(0)
const posY = ref(0)
const placement = ref<'bottom' | 'top'>('bottom')
const tipEl = ref<HTMLElement | null>(null)

let activeEl: HTMLElement | null = null
let showTimer: number | null = null
// Keyboard activation can change the action without moving focus.
const tipChanges = new MutationObserver(() => {
  if (activeEl) scheduleShow(activeEl, true)
})

function clearTimer() {
  if (showTimer !== null) {
    window.clearTimeout(showTimer)
    showTimer = null
  }
}

function hideNow() {
  clearTimer()
  tipChanges.disconnect()
  activeEl = null
  visible.value = false
}

async function positionFor(target: HTMLElement) {
  const rect = target.getBoundingClientRect()
  const gap = 8
  placement.value = 'bottom'
  posX.value = rect.left + rect.width / 2
  posY.value = rect.bottom + gap

  await nextTick()
  const el = tipEl.value
  if (!el) return
  const tipRect = el.getBoundingClientRect()
  const pad = 10

  // Flip above if overflowing bottom edge
  if (rect.bottom + gap + tipRect.height > window.innerHeight - pad && rect.top - gap - tipRect.height > pad) {
    placement.value = 'top'
    posY.value = rect.top - gap - tipRect.height
  }

  // Clamp horizontally inside viewport
  const half = tipRect.width / 2
  let cx = rect.left + rect.width / 2
  if (cx - half < pad) cx = pad + half
  if (cx + half > window.innerWidth - pad) cx = window.innerWidth - pad - half
  posX.value = cx
}

function scheduleShow(target: HTMLElement, immediate = false) {
  if (activeEl === target && visible.value && text.value === target.dataset.tip?.trim()) return

  clearTimer()
  tipChanges.disconnect()
  activeEl = target
  const run = () => {
    if (activeEl !== target || !document.body.contains(target)) return
    text.value = target.dataset.tip?.trim() || ''
    if (!text.value) return hideNow()
    tipChanges.observe(target, { attributes: true, attributeFilter: ['data-tip'] })
    visible.value = true
    positionFor(target)
  }

  if (immediate || visible.value) {
    run()
  } else {
    showTimer = window.setTimeout(run, 150)
  }
}

function findTipTarget(node: EventTarget | null): HTMLElement | null {
  if (!(node instanceof Element)) return null
  return node.closest<HTMLElement>('[data-tip]')
}

function onMouseOver(ev: MouseEvent) {
  const target = findTipTarget(ev.target)
  if (!target) {
    if (activeEl) hideNow()
    return
  }
  scheduleShow(target)
}

function onMouseOut(ev: MouseEvent) {
  if (!activeEl) return
  const related = findTipTarget(ev.relatedTarget)
  if (related === activeEl) return
  if (!related) hideNow()
}

function onFocusIn(ev: FocusEvent) {
  const target = findTipTarget(ev.target)
  if (target && target.matches(':focus-visible')) {
    scheduleShow(target, true)
  }
}

function onFocusOut() {
  hideNow()
}

onMounted(() => {
  document.addEventListener('mouseover', onMouseOver, true)
  document.addEventListener('mouseout', onMouseOut, true)
  document.addEventListener('focusin', onFocusIn, true)
  document.addEventListener('focusout', onFocusOut, true)
  document.addEventListener('mousedown', hideNow, true)
  window.addEventListener('scroll', hideNow, true)
  window.addEventListener('resize', hideNow)
})

onBeforeUnmount(() => {
  clearTimer()
  document.removeEventListener('mouseover', onMouseOver, true)
  document.removeEventListener('mouseout', onMouseOut, true)
  document.removeEventListener('focusin', onFocusIn, true)
  document.removeEventListener('focusout', onFocusOut, true)
  document.removeEventListener('mousedown', hideNow, true)
  window.removeEventListener('scroll', hideNow, true)
  window.removeEventListener('resize', hideNow)
})
</script>

<style scoped>
.global-tooltip {
  position: fixed;
  transform: translateX(-50%);
  transform-origin: top center;
  z-index: 200;
  max-width: 280px;
  padding: 5px 10px;
  border-radius: 6px;
  background: var(--toast-bg);
  color: var(--toast-text);
  font-family: var(--font-sans);
  font-size: 12px;
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
  pointer-events: none;
  box-shadow: var(--shadow-elevated);
  will-change: transform, opacity;
}

.global-tooltip[data-place="top"] {
  transform-origin: bottom center;
}

/* §3 #6 锚定触发源的 Tooltip 进退场 */
.tip-fade-enter-active {
  transition:
    opacity var(--dur-fast) var(--ease-out),
    transform var(--dur-fast) var(--ease-out);
}
.tip-fade-leave-active {
  transition:
    opacity 130ms var(--ease-in),
    transform 130ms var(--ease-in);
}
.tip-fade-enter-from,
.tip-fade-leave-to {
  opacity: 0;
}
.tip-fade-enter-from[data-place="bottom"],
.tip-fade-leave-to[data-place="bottom"] {
  transform: translateX(-50%) scale(0.94) translateY(-4px);
}
.tip-fade-enter-from[data-place="top"],
.tip-fade-leave-to[data-place="top"] {
  transform: translateX(-50%) scale(0.94) translateY(4px);
}

@media (prefers-reduced-motion: reduce) {
  .tip-fade-enter-active,
  .tip-fade-leave-active {
    transition: none;
  }
}
</style>
