import { createApp } from 'vue'
import { dialogFocus } from './directives/dialogFocus'
import App from './App.vue'
import { router } from './router'
import './styles/tokens.css'
import './styles/base.css'
import './directives/input'

createApp(App).directive('dialog-focus', dialogFocus).use(router).mount('#app')
