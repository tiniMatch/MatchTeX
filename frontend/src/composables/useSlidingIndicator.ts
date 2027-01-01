import { nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'

export interface SlidingIndicatorOptions {
  /**
   * 'pill' tracks full (x, y, width, height) for segmented background pills.
   * 'underline' tracks (x, width) using pure GPU transform translate3d + scaleX.
   */
  mode?: 'pill' | 'underline'
  /** CSS selector matching the active button/tab inside container */
  activeSelector?: string
}

/**
 * Reusable sliding indicator composable conforming to
 * docs/universal-motion-and-interaction-spec.md (§3 #4):
 * - Single shared indicator element slides smoothly between items
 * - Zero jump on initial paint (transition enabled only after first measure)
 * - Auto-updates on active key change, container resize, and font loading
 */
export function useSlidingIndicator(
  containerRef: Ref<HTMLElement | null>,
  activeKey: Ref<unknown>,
  options: SlidingIndicatorOptions = {}
) {
  const mode = options.mode ?? 'pill'
  const activeSelector = options.activeSelector ?? '.active'

  const style = ref<Record<string, string>>({ opacity: '0' })
  const ready = ref(false)

  let ro: ResizeObserver | null = null
  let rafId: number | null = null

  function measure() {
    const container = containerRef.value
    if (!container) return
    const target = container.querySelector<HTMLElement>(activeSelector)
    if (!target) {
      style.value = { opacity: '0' }
      return
    }

    const x = target.offsetLeft
    const y = target.offsetTop
    const w = target.offsetWidth
    const h = target.offsetHeight

    if (w <= 0) {
      style.value = { opacity: '0' }
      return
    }

    if (mode === 'underline') {
      style.value = {
        opacity: '1',
        transform: `translate3d(${x}px, 0, 0) scaleX(${w})`,
      }
    } else {
      style.value = {
        opacity: '1',
        width: `${w}px`,
        height: `${h}px`,
        transform: `translate3d(${x}px, ${y}px, 0)`,
      }
    }

    if (!ready.value) {
      rafId = window.requestAnimationFrame(() => {
        ready.value = true
      })
    }
  }

  function scheduleMeasure() {
    nextTick(() => measure())
  }

  watch(activeKey, scheduleMeasure, { flush: 'post' })

  watch(
    containerRef,
    (el, prev) => {
      if (ro && prev) ro.unobserve(prev)
      if (el) {
        if (!ro && typeof ResizeObserver !== 'undefined') {
          ro = new ResizeObserver(() => measure())
        }
        ro?.observe(el)
        scheduleMeasure()
      }
    },
    { flush: 'post' }
  )

  onMounted(() => {
    scheduleMeasure()
    if (document.fonts?.ready) {
      document.fonts.ready.then(() => measure()).catch(() => {})
    }
    window.addEventListener('resize', measure)
  })

  onBeforeUnmount(() => {
    if (rafId !== null) window.cancelAnimationFrame(rafId)
    ro?.disconnect()
    ro = null
    window.removeEventListener('resize', measure)
  })

  return {
    indicatorStyle: style,
    indicatorReady: ready,
    refreshIndicator: scheduleMeasure,
  }
}
