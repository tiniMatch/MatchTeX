<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 28 28"
    fill="none"
    aria-hidden="true"
    class="match-logo"
  >
    <rect
      v-if="boxed"
      width="28"
      height="28"
      rx="7"
      fill="var(--brand-fill)"
    />
    <g :class="{ 'flame-compiling': compiling }">
      <path
        d="M14.2 4.8C16.7 7.5 18.2 9.6 18.2 11.8C18.2 14.2 16.3 16 14 16C11.7 16 9.8 14.2 9.8 11.8C9.8 9.9 11.2 7.8 14.2 4.8Z"
        :fill="boxed ? '#F6C86E' : 'var(--flame-outer)'"
      />
      <path
        d="M14 9C15.1 10.3 15.7 11.3 15.7 12.3C15.7 13.3 14.9 14.1 14 14.1C13.1 14.1 12.3 13.3 12.3 12.3C12.3 11.3 12.9 10.3 14 9Z"
        :fill="boxed ? '#FFFDF9' : 'var(--flame-inner)'"
      />
    </g>
    <path
      d="M14 16.2V23.2"
      :stroke="boxed ? '#FDFCFA' : 'var(--text-secondary)'"
      stroke-width="2.1"
      stroke-linecap="round"
    />
  </svg>
</template>

<script setup lang="ts">
withDefaults(
  defineProps<{
    size?: number
    boxed?: boolean
    compiling?: boolean
  }>(),
  {
    size: 24,
    boxed: true,
    compiling: false,
  }
)
</script>

<style scoped>
.match-logo {
  display: inline-block;
  flex-shrink: 0;
}
</style>
