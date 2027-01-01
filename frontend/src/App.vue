<template>
  <ServerLogin v-if="hosted && login" />
  <div v-else-if="ready" class="route-stage">
    <router-view v-slot="{ Component, route }">
      <Transition :name="transitionName">
        <component :is="Component" :key="route.path" class="route-view" />
      </Transition>
    </router-view>
  </div>
  <ToastHost />
  <TooltipHost />
</template>

<script setup lang="ts">
import { defineAsyncComponent, ref } from 'vue'
import { useRouter } from 'vue-router'
import ToastHost from './components/ToastHost.vue'
import TooltipHost from './components/TooltipHost.vue'
import { api, hosted } from './api'

const ServerLogin = hosted ? defineAsyncComponent(() => import('./components/ServerLogin.vue')) : null
const ready = ref(!hosted)
const login = ref(false)
if (hosted) {
  window.addEventListener('matchtex-login', () => { login.value = true })
  api.getMe().catch(() => { login.value = true }).finally(() => { ready.value = true })
}

const router = useRouter()
const transitionName = ref<'page-push' | 'page-pop' | 'page-fade'>('page-fade')

router.beforeEach((to, from) => {
  if (!from.name) {
    transitionName.value = 'page-fade'
    return
  }
  const toDepth = Number(to.meta?.depth ?? 0)
  const fromDepth = Number(from.meta?.depth ?? 0)
  if (toDepth > fromDepth) {
    transitionName.value = 'page-push'
  } else if (toDepth < fromDepth) {
    transitionName.value = 'page-pop'
  } else {
    transitionName.value = 'page-fade'
  }
})
</script>

<style scoped>
.route-stage {
  position: relative;
  width: 100%;
  height: 100%;
  overflow-x: clip;
  background: var(--bg-canvas);
}

.route-view {
  width: 100%;
  min-height: 100%;
}

/* 层级下钻 Push：新页右侧 28px 柔推入，下层同步 -18px 微视差隐退（§3 #12） */
.page-push-enter-active,
.page-push-leave-active,
.page-pop-enter-active,
.page-pop-leave-active,
.page-fade-enter-active,
.page-fade-leave-active {
  position: fixed;
  inset: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  will-change: transform, opacity;
}

.page-push-enter-active {
  z-index: 2;
  transition:
    transform var(--dur-page) var(--ease-out),
    opacity var(--dur-page) var(--ease-out);
}
.page-push-leave-active {
  z-index: 1;
  pointer-events: none;
  transition:
    transform var(--dur-normal) var(--ease-in),
    opacity var(--dur-normal) var(--ease-in);
}
.page-push-enter-from {
  opacity: 0;
  transform: translate3d(28px, 0, 0);
}
.page-push-leave-to {
  opacity: 0;
  transform: translate3d(-18px, 0, 0);
}

/* 层级返回 Pop：上层页向右退场，底层大厅从 -20px 柔和归位 */
.page-pop-enter-active {
  z-index: 1;
  transition:
    transform var(--dur-page) var(--ease-out),
    opacity var(--dur-page) var(--ease-out);
}
.page-pop-leave-active {
  z-index: 2;
  pointer-events: none;
  transition:
    transform var(--dur-normal) var(--ease-in),
    opacity var(--dur-normal) var(--ease-in);
}
.page-pop-enter-from {
  opacity: 0;
  transform: translate3d(-20px, 0, 0);
}
.page-pop-leave-to {
  opacity: 0;
  transform: translate3d(28px, 0, 0);
}

/* 同级路由平滑微淡 */
.page-fade-enter-active {
  z-index: 2;
  transition: opacity var(--dur-normal) var(--ease-out);
}
.page-fade-leave-active {
  z-index: 1;
  pointer-events: none;
  transition: opacity var(--dur-fast) var(--ease-in);
}
.page-fade-enter-from,
.page-fade-leave-to {
  opacity: 0;
}
</style>
