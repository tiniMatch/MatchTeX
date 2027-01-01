import { createRouter, createWebHistory } from 'vue-router'
import DashboardView from './views/DashboardView.vue'
import AdminView from './views/AdminView.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'dashboard', component: DashboardView, meta: { depth: 0 } },
    { path: '/p/:id', name: 'editor', component: () => import('./views/EditorView.vue'), meta: { depth: 1 } },
    { path: '/p/:id/review/:proof', name: 'review', component: () => import('./views/ProofView.vue'), meta: { depth: 2 } },
    { path: '/admin', name: 'admin', component: AdminView, meta: { depth: 1 } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
  scrollBehavior(_to, _from, savedPosition) {
    if (savedPosition) return savedPosition
    return { top: 0 }
  },
})
