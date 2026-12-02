import { useEffect, useState } from 'react'
import { thumbnail, type LabelView } from '../lib/thumbs'

/** Page-1 preview of a local PDF. `box` sets the frame, e.g. "h-14 w-20". */
export default function Thumb({ path, color, box = 'h-14 w-20', maxPx = 240, view }: { path: string; color?: string; box?: string; maxPx?: number; view?: LabelView }) {
  const [src, setSrc] = useState<string | null>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let alive = true
    setSrc(null); setFailed(false)
    thumbnail(path, maxPx, view).then((u) => alive && setSrc(u)).catch(() => alive && setFailed(true))
    return () => { alive = false }
  }, [path, maxPx, JSON.stringify(view)]) // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className={`flex items-center justify-center overflow-hidden rounded border bg-white ${box}`} style={{ borderColor: color ?? '#cbd5e1' }}>
      {src ? <img src={src} alt="" className="max-h-full max-w-full object-contain" draggable={false} />
        : <span className="text-[10px] text-slate-400">{failed ? 'no preview' : '…'}</span>}
    </div>
  )
}
