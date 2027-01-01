<template>
  <main class="sign-in">
    <form class="modal-panel" @submit.prevent="submit">
      <MatchLogo :boxed="true" :size="40" />
      <h1>登录微光排印</h1>
      <label for="personal-key">个人登录码</label>
      <input id="personal-key" class="field-input" v-model.trim="key" placeholder="粘贴管理员发给你的登录码"
        type="password" autocomplete="current-password" maxlength="100" autofocus required />
      <p v-if="error" role="alert">{{ error }}</p>
      <button class="btn btn-primary" :disabled="busy || !key">{{ busy ? '登录中…' : '登录' }}</button>
    </form>
  </main>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import MatchLogo from './MatchLogo.vue'
import { ApiError } from '../api'
import { serverApi } from '../serverApi'

const key = ref('')
const error = ref('')
const busy = ref(false)
async function submit() {
  if (busy.value) return
  busy.value = true
  try {
    await serverApi.login(key.value)
    location.reload()
  } catch (e) {
    error.value = e instanceof ApiError && e.status === 401 ? '登录码无效，请核对后重试。' : '无法登录，请检查网络或联系管理员。'
    busy.value = false
  }
}
</script>

<style scoped>
.sign-in { min-height:100dvh; display:grid; place-items:center; background:var(--bg-canvas) }
.sign-in form { width:min(380px,92vw); padding:32px; gap:10px; font-size:14px }
h1 { font-size:22px; margin:8px 0 18px }
button { margin-top:10px }
p { color:var(--danger-text); margin:0 }
</style>
