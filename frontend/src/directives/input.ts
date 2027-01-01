// WebKit can send the confirming key *after* compositionend (229, isComposing=false).
// Leave the native candidate window in control, including inside shadow DOM editors.
window.addEventListener('keydown', event => {
  if (event.repeat && event.key === 'Escape') return event.stopPropagation()
  if (!event.isComposing && event.keyCode !== 229) return
  if ((event.target instanceof HTMLElement && event.target.matches('math-field')) ||
      ['Escape', 'Enter', 'Tab'].includes(event.key) || event.metaKey || event.ctrlKey) {
    event.stopPropagation()
  }
}, true)

// ESC can leave the selected text deleted in a native input. Restore it
// before v-model handles compositionend, but only for a cancelled replacement.
const selections = new WeakMap<EventTarget, {value:string; from:number; to:number}>()
window.addEventListener('compositionstart', ({target}) => {
  if (!(target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement)) return
  const { selectionStart:from, selectionEnd:to, value } = target
  if (from !== null && to !== null && from !== to) selections.set(target, {value, from, to})
}, true)
window.addEventListener('compositionend', event => {
  const field = event.target
  if (!(field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement)) return
  const selection = selections.get(field)
  if (!selection) return
  const {value, from, to} = selection
  selections.delete(field)
  if (!event.data && field.value === value.slice(0, from) + value.slice(to)) {
    field.value = value
    field.setSelectionRange(from,to)
  }
}, true)
