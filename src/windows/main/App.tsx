import { useEffect, useState } from 'react'
import { useTelemetryStore } from '@/stores/telemetry'
import { Sidebar, type NavTab } from './Sidebar'
import { LiveMonitor } from './pages/LiveMonitor'
import { Adapters } from './pages/Adapters'
import { Analytics } from './pages/Analytics'
import { Settings } from './pages/Settings'

export default function App() {
  const [activeTab, setActiveTab] = useState<NavTab>('live')
  const { init, toast } = useTelemetryStore()

  useEffect(() => {
    let cleanup: (() => void) | undefined
    init().then((fn) => {
      cleanup = fn
    })
    return () => {
      cleanup?.()
    }
  }, [init])

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-bg-base text-text-primary">
      <Sidebar activeTab={activeTab} onSelect={setActiveTab} />

      <main className="relative flex-1 overflow-hidden">
        {activeTab === 'live' && <LiveMonitor />}
        {activeTab === 'adapters' && <Adapters />}
        {activeTab === 'analytics' && <Analytics />}
        {activeTab === 'settings' && <Settings />}

        {/* Toast feedback */}
        {toast && (
          <div
            className={`animate-card-in fixed bottom-5 right-5 z-50 rounded-xl border px-3.5 py-2 text-xs font-medium shadow-2xl backdrop-blur-xl ${
              toast.type === 'err'
                ? 'border-red-500/40 bg-red-950/90 text-red-200'
                : 'border-emerald-500/35 bg-zinc-900/95 text-emerald-300'
            }`}
          >
            {toast.message}
          </div>
        )}
      </main>
    </div>
  )
}
