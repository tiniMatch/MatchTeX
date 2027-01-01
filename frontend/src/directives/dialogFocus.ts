import type { ObjectDirective } from 'vue'

const focusTargets = 'button, input, select, textarea, a[href], [tabindex], [contenteditable="true"]'
const dialogs: HTMLElement[] = []
const closeHandlers = new WeakMap<HTMLElement, () => void>()
let downOn: EventTarget | null
function onPointerDown(event: PointerEvent) { downOn = event.target }
function onClick(event: MouseEvent) {
  // Drag-selecting text and releasing outside generates a click on the backdrop.
  if (event.detail && downOn !== event.target && event.target instanceof Element &&
      event.target.matches('.modal-backdrop, .drawer-backdrop')) event.stopPropagation()
  downOn = null
}
const triggers = new WeakMap<HTMLElement, HTMLElement | null>()

function focusable(dialog: HTMLElement): HTMLElement[] {
  return Array.from(dialog.querySelectorAll<HTMLElement>(focusTargets)).filter((element) =>
    element.tabIndex >= 0 && !element.matches(':disabled') && element.getClientRects().length > 0
  )
}

function keepFocus(event: FocusEvent) {
  const dialog = dialogs[dialogs.length - 1]
  if (dialog && event.target instanceof Node && !dialog.contains(event.target)) {
    const target = focusable(dialog)[0] ?? dialog
    target.focus({ preventScroll: true })
  }
}

function onDialogKey(event: KeyboardEvent) {
  if (event.defaultPrevented) return
  const dialog = dialogs[dialogs.length - 1]
  if (!dialog) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    closeHandlers.get(dialog)?.()
    return
  }
  if (event.key !== 'Tab') return
  const targets = focusable(dialog)
  const index = targets.indexOf(document.activeElement as HTMLElement)
  if (index === -1 || (event.shiftKey ? index === 0 : index === targets.length - 1)) {
    event.preventDefault()
    const target = event.shiftKey ? targets[targets.length - 1] : targets[0]
    const next = target ?? dialog
    next.focus({ preventScroll: true })
  }
}

export const dialogFocus: ObjectDirective<HTMLElement, () => void> = {
  mounted(dialog, binding) {
    closeHandlers.set(dialog, binding.value)
    triggers.set(dialog, document.activeElement instanceof HTMLElement ? document.activeElement : null)
    if (!dialogs.length) {
      document.addEventListener('pointerdown', onPointerDown, true)
      document.addEventListener('click', onClick, true)
      document.addEventListener('focusin', keepFocus)
      document.addEventListener('keydown', onDialogKey)
    }
    const parent = dialogs[dialogs.length - 1]
    if (parent) parent.inert = true
    dialogs.push(dialog)
    dialog.tabIndex = -1
    // Do not launch the on-screen keyboard on touch devices.
    const start = window.matchMedia('(pointer: fine)').matches ? dialog.querySelector<HTMLElement>('[data-initial-focus]') : null
    const target = start ?? dialog
    target.focus({ preventScroll: true })
    // Chromium can still deliver IME input to the previous contenteditable
    // selection while a lazy editor is loading. CodeMirror keeps its own caret.
    const selection = document.getSelection()
    if (selection?.anchorNode?.parentElement?.closest('.cm-content')) selection.removeAllRanges()
  },
  beforeUnmount(dialog) {
    const index = dialogs.indexOf(dialog)
    if (index === -1) return
    const wasTop = index === dialogs.length - 1
    dialogs.splice(index, 1)
    dialog.inert = true
    if (!dialogs.length) {
      document.removeEventListener('pointerdown', onPointerDown, true)
      document.removeEventListener('click', onClick, true)
      downOn = null
      document.removeEventListener('focusin', keepFocus)
      document.removeEventListener('keydown', onDialogKey)
    }
    if (wasTop) {
      const trigger = triggers.get(dialog)
      const parent = dialogs[dialogs.length - 1]
      if (parent) parent.inert = false
      if (trigger?.isConnected && !trigger.matches(':disabled') && (!parent || parent.contains(trigger))) {
        trigger.focus({ preventScroll: true })
      } else {
        parent?.focus({ preventScroll: true })
      }
    }
    closeHandlers.delete(dialog)
    triggers.delete(dialog)
  },
}
