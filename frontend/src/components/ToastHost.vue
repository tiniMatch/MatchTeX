<template>
  <div class="toast-host" aria-live="polite">
    <TransitionGroup name="toast">
      <div
        v-for="item in items"
        :key="item.id"
        class="toast-item"
        :data-tone="item.tone"
        role="status"
      >
        <CheckCircle2 v-if="item.tone === 'success'" :size="15" :stroke-width="1.9" class="toast-ic ok" />
        <AlertTriangle v-else-if="item.tone === 'warning'" :size="15" :stroke-width="1.9" class="toast-ic warn" />
        <AlertCircle v-else-if="item.tone === 'danger'" :size="15" :stroke-width="1.9" class="toast-ic err" />
        <span class="toast-text">{{ item.text }}</span>
        <button
          v-if="item.actionLabel && item.onAction"
          class="toast-action"
          @click="handleAction(item)"
        >
          {{ item.actionLabel }}
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>

<script setup lang="ts">
import { AlertCircle, AlertTriangle, CheckCircle2 } from 'lucide-vue-next'
import { useToast, type ToastItem } from '../composables/useToast'

const { items, dismiss } = useToast()

function handleAction(item: ToastItem) {
  item.onAction?.()
  dismiss(item.id)
}
</script>

<style scoped>
.toast-host {
  position: fixed;
  bottom: 24px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 120;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  pointer-events: none;
}

.toast-item {
  pointer-events: auto;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  max-width: min(440px, calc(100vw - 32px));
  padding: 9px 14px;
  border-radius: var(--radius-sm);
  background: var(--toast-bg);
  color: var(--toast-text);
  font-size: 13px;
  font-weight: 500;
  box-shadow: var(--shadow-elevated);
}

.toast-ic.ok { color: #4ADE80; }
.toast-ic.warn { color: #F2B950; }
.toast-ic.err { color: #FF8375; }

.toast-action {
  margin-left: 6px;
  padding: 2px 6px;
  border: none;
  border-radius: var(--radius-xs);
  background: rgba(255, 255, 255, 0.16);
  color: inherit;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.toast-move {
  transition: transform var(--dur-normal) var(--ease-in-out);
}
.toast-enter-active {
  transition:
    opacity var(--dur-normal) var(--ease-out),
    transform var(--dur-normal) var(--ease-out);
}
.toast-leave-active {
  transition:
    opacity var(--dur-fast) var(--ease-in),
    transform var(--dur-fast) var(--ease-in);
}
.toast-enter-from {
  opacity: 0;
  transform: translate3d(0, 10px, 0) scale(0.96);
}
.toast-leave-to {
  opacity: 0;
  transform: translate3d(0, 6px, 0) scale(0.97);
}
</style>
