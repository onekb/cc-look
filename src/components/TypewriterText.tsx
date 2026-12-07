import { memo, useEffect, useRef } from 'react'

interface TypewriterTextProps {
  text: string
  /** Native per-token streams (e.g. OpenCode SSE) render immediately */
  instant?: boolean
  /** Base characters per second for smooth async reveal */
  speedCps?: number
  active?: boolean
  className?: string
  onAdvance?: () => void
}

/**
 * Zero-re-render asynchronous typewriter.
 * Runs in an independent requestAnimationFrame loop writing directly to the DOM text node,
 * so 60fps streaming never triggers React reconciliations or jank.
 */
export const TypewriterText = memo(function TypewriterText({
  text,
  instant = false,
  speedCps = 42,
  active = false,
  className = '',
  onAdvance,
}: TypewriterTextProps) {
  const textRef = useRef<HTMLSpanElement>(null)
  const cursorRef = useRef<HTMLSpanElement>(null)

  const targetRef = useRef(text)
  const prevTargetRef = useRef(text)
  const shownFloatRef = useRef(instant ? text.length : 0)
  const shownIntRef = useRef(instant ? text.length : 0)
  const speedRef = useRef(speedCps)
  const instantRef = useRef(instant)
  const activeRef = useRef(active)
  const onAdvanceRef = useRef(onAdvance)
  const rafRef = useRef<number | null>(null)
  const lastTsRef = useRef<number>(0)

  speedRef.current = speedCps
  instantRef.current = instant
  activeRef.current = active
  onAdvanceRef.current = onAdvance

  useEffect(() => {
    const prev = prevTargetRef.current
    const prefixLen = Math.min(20, prev.length)
    // Reset smoothly only when an entirely new block replaces the previous one
    if (prefixLen > 0 && !text.startsWith(prev.slice(0, prefixLen))) {
      shownFloatRef.current = 0
      shownIntRef.current = 0
      if (textRef.current) {
        textRef.current.textContent = ''
      }
    }
    prevTargetRef.current = text
    targetRef.current = text

    if (instantRef.current) {
      shownFloatRef.current = text.length
      shownIntRef.current = text.length
      if (textRef.current) {
        textRef.current.textContent = text
      }
      if (cursorRef.current) {
        cursorRef.current.style.display = activeRef.current ? 'inline-block' : 'none'
      }
      onAdvanceRef.current?.()
      return
    }

    // Kick off async rAF loop if not already running
    if (rafRef.current === null && shownIntRef.current < text.length) {
      lastTsRef.current = performance.now()
      const tick = (now: number) => {
        const dt = Math.min(50, Math.max(4, now - lastTsRef.current)) / 1000
        lastTsRef.current = now

        const target = targetRef.current
        const remaining = target.length - shownFloatRef.current

        if (remaining <= 0.01) {
          shownFloatRef.current = target.length
          if (shownIntRef.current !== target.length) {
            shownIntRef.current = target.length
            if (textRef.current) textRef.current.textContent = target
            onAdvanceRef.current?.()
          }
          if (cursorRef.current) {
            cursorRef.current.style.display = activeRef.current ? 'inline-block' : 'none'
          }
          rafRef.current = null
          return
        }

        // Smooth damped velocity: steady baseline + gentle catch-up proportional to backlog
        const base = Math.max(18, speedRef.current)
        const velocity = base + Math.pow(remaining, 0.85) * 1.4
        shownFloatRef.current = Math.min(target.length, shownFloatRef.current + velocity * dt)
        const nextInt = Math.floor(shownFloatRef.current)

        if (nextInt > shownIntRef.current) {
          shownIntRef.current = nextInt
          if (textRef.current) {
            textRef.current.textContent = target.slice(0, nextInt)
          }
          onAdvanceRef.current?.()
        }

        if (cursorRef.current) {
          cursorRef.current.style.display = 'inline-block'
        }
        rafRef.current = requestAnimationFrame(tick)
      }

      rafRef.current = requestAnimationFrame(tick)
    } else if (cursorRef.current) {
      cursorRef.current.style.display =
        activeRef.current || shownIntRef.current < text.length ? 'inline-block' : 'none'
    }
  }, [text, instant, active])

  // Cleanup rAF on unmount only
  useEffect(() => {
    return () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current)
        rafRef.current = null
      }
    }
  }, [])

  return (
    <span className={className}>
      <span ref={textRef} />
      <span
        ref={cursorRef}
        className="typewriter-cursor"
        style={{ display: active ? 'inline-block' : 'none' }}
      />
    </span>
  )
})
