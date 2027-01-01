<template>
  <Transition name="fade">
    <div class="modal-backdrop" @click.self="close">
      <section class="modal-panel" v-dialog-focus="close" role="dialog" aria-modal="true" aria-labelledby="members-title">
        <header class="modal-header">
          <h2 class="modal-title" id="members-title">协作者</h2>
          <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="close"><X :size="18" /></button>
        </header>
        <div class="modal-body">
          <form @submit.prevent="change(() => api.setMember(project, name, role))">
            <input v-model.trim="name" class="field-input" placeholder="输入对方在本站的用户名" aria-label="用户名" maxlength="32" required />
            <BaseSelect v-model="role" :options="options" aria-label="新成员权限" />
            <button class="btn btn-primary" :disabled="busy || !name">添加</button>
          </form>
          <p>添加后，对方就能在「我的论文」里打开这篇论文。</p>
          <p v-if="error" class="error" role="alert">{{ error }}</p>
          <div v-for="person in members" :key="person.id" class="member">
            <strong>{{ person.name }}</strong>
            <BaseSelect :model-value="person.role" :options="options" :disabled="busy" :aria-label="person.name + ' 的权限'"
              @change="value => change(() => api.setMember(project, person.name, value))" />
            <button class="btn btn-ghost danger" :disabled="busy" :aria-label="'移除 ' + person.name"
              @click="change(() => api.removeMember(project, person.id))">移除</button>
          </div>
        </div>
        <footer class="modal-footer">
          <button class="btn btn-secondary" @click="copyLink"><Link2 :size="15" />复制论文链接</button>
        </footer>
      </section>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { Link2, X } from 'lucide-vue-next'
import { serverApi as api, type Collaborator } from '../serverApi'
import { useToast } from '../composables/useToast'
import BaseSelect from './BaseSelect.vue'

const props = defineProps<{project:string}>()
const emit = defineEmits<{ close:[] }>()
const close = () => emit('close')
const toast = useToast()
const members = ref<Collaborator[]>([])
const name = ref('')
const role = ref<Collaborator['role']>('editor')
const busy = ref(false)
const error = ref('')
const options = [{ value:'editor' as const, label:'可编辑' }, { value:'viewer' as const, label:'只读' }]

async function change(action?: () => Promise<unknown>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await action?.()
    members.value = await api.members(props.project)
    name.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : '操作失败，请重试'
  } finally {
    busy.value = false
  }
}

onMounted(() => change())

async function copyLink() {
  try {
    await navigator.clipboard.writeText(location.origin + '/p/' + props.project)
    toast.show('已复制链接，仅协作者可访问', { tone:'success' })
  } catch {
    error.value = '请复制浏览器地址栏中的论文链接。'
  }
}
</script>

<style scoped>
.modal-panel { width:min(480px,94vw) }
form, .member { display:grid; grid-template-columns:minmax(0,1fr) 100px auto; gap:8px; align-items:center }
.member { padding:10px 0; border-top:1px solid var(--border-hairline); overflow-wrap:anywhere }
p { color:var(--text-secondary); margin:12px 0 16px; font-size:13px }
.error { color:var(--danger-text) }
@media(max-width:480px) {
  form { grid-template-columns:1fr auto }
  input { grid-column:1/-1 }
}
</style>
