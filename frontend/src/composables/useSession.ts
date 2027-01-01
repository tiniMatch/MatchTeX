import { ref } from 'vue'
import { api } from '../api'
import type { EditorPrefs, MeResponse } from '../types'

const me = ref<MeResponse | null>(null)
const loading = ref(false)
const theme = ref<'light' | 'dark' | 'matchlight'>('light')

function applyTheme(t: 'light' | 'dark' | 'matchlight') {
  theme.value = t
  document.documentElement.setAttribute('data-theme', t)
  try {
    localStorage.setItem('matchtex_theme', t)
  } catch {}
}

// Apply saved theme immediately to avoid flash
try {
  const saved = localStorage.getItem('matchtex_theme')
  if (saved === 'light' || saved === 'dark' || saved === 'matchlight') {
    applyTheme(saved)
  }
} catch {}

export function useSession() {
  async function loadMe() {
    loading.value = true
    try {
      const data = await api.getMe()
      me.value = data
      applyTheme(data.theme_pref)
      return data
    } finally {
      loading.value = false
    }
  }

  async function setTheme(next: 'light' | 'dark' | 'matchlight') {
    applyTheme(next)
    if (me.value) {
      me.value.theme_pref = next
      try {
        const updated = await api.updateMe({ theme_pref: next })
        me.value = updated
      } catch {}
    }
  }

  async function updateEditorPrefs(prefs: EditorPrefs, nextTheme: MeResponse['theme_pref']) {
    if (!me.value) return
    const updated = await api.updateMe({ editor_prefs: prefs, theme_pref: nextTheme })
    me.value = updated
    applyTheme(updated.theme_pref)
  }

  return {
    me,
    loading,
    theme,
    loadMe,
    setTheme,
    updateEditorPrefs,
  }
}
