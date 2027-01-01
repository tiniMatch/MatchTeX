import { reactive } from 'vue'

export interface ToastItem {
  id: number
  text: string
  tone: 'neutral' | 'success' | 'warning' | 'danger'
  actionLabel?: string
  onAction?: () => void
}

const state = reactive<{ items: ToastItem[] }>({ items: [] })
let seq = 1

export function useToast() {
  function show(
    text: string,
    opts?: {
      tone?: ToastItem['tone']
      duration?: number
      actionLabel?: string
      onAction?: () => void
    }
  ) {
    const id = seq++
    const item: ToastItem = {
      id,
      text,
      tone: opts?.tone || 'neutral',
      actionLabel: opts?.actionLabel,
      onAction: opts?.onAction,
    }
    state.items.push(item)
    const ms = opts?.duration ?? (opts?.actionLabel ? 5500 : 2200)
    window.setTimeout(() => dismiss(id), ms)
    return id
  }

  function dismiss(id: number) {
    const idx = state.items.findIndex((i) => i.id === id)
    if (idx !== -1) state.items.splice(idx, 1)
  }

  return {
    items: state.items,
    show,
    dismiss,
  }
}
