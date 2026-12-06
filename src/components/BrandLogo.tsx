import { useId } from 'react'

export function BrandLogo({
  size = 28,
  className = '',
}: {
  size?: number
  className?: string
}) {
  const uid = useId().replace(/:/g, '')

  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 512 512"
      width={size}
      height={size}
      fill="none"
      className={className}
      aria-label="CC Look Logo"
    >
      <defs>
        <linearGradient id={`${uid}-bg`} x1="256" y1="24" x2="256" y2="488" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#1D222C" />
          <stop offset="48%" stopColor="#101319" />
          <stop offset="100%" stopColor="#080A0E" />
        </linearGradient>
        <radialGradient id={`${uid}-glow`} cx="256" cy="110" r="240" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#F59E0B" stopOpacity="0.22" />
          <stop offset="60%" stopColor="#F59E0B" stopOpacity="0.04" />
          <stop offset="100%" stopColor="#F59E0B" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={`${uid}-edge`} x1="256" y1="24" x2="256" y2="488" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.28" />
          <stop offset="35%" stopColor="#FFFFFF" stopOpacity="0.09" />
          <stop offset="100%" stopColor="#FFFFFF" stopOpacity="0.04" />
        </linearGradient>
        <linearGradient id={`${uid}-arc`} x1="120" y1="140" x2="392" y2="372" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#F8FAFC" />
          <stop offset="55%" stopColor="#CBD5E1" />
          <stop offset="100%" stopColor="#94A3B8" />
        </linearGradient>
        <radialGradient id={`${uid}-halo`} cx="256" cy="256" r="108" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#F59E0B" stopOpacity="0.45" />
          <stop offset="55%" stopColor="#F59E0B" stopOpacity="0.12" />
          <stop offset="100%" stopColor="#F59E0B" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={`${uid}-core`} x1="214" y1="206" x2="298" y2="306" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#FDE68A" />
          <stop offset="45%" stopColor="#F59E0B" />
          <stop offset="100%" stopColor="#B45309" />
        </linearGradient>
      </defs>

      <rect x="24" y="24" width="464" height="464" rx="108" fill={`url(#${uid}-bg)`} />
      <rect x="24" y="24" width="464" height="464" rx="108" fill={`url(#${uid}-glow)`} />
      <rect x="25.5" y="25.5" width="461" height="461" rx="106.5" stroke={`url(#${uid}-edge)`} strokeWidth="3" />

      <circle cx="256" cy="256" r="168" stroke="#FFFFFF" strokeOpacity="0.07" strokeWidth="2" strokeDasharray="6 10" />
      <circle cx="256" cy="256" r="126" stroke="#F59E0B" strokeOpacity="0.14" strokeWidth="1.5" />

      <path d="M 218 134 A 128 128 0 0 0 218 378" stroke={`url(#${uid}-arc)`} strokeWidth="28" strokeLinecap="round" />
      <path d="M 294 134 A 128 128 0 0 1 294 378" stroke={`url(#${uid}-arc)`} strokeWidth="28" strokeLinecap="round" />

      <path d="M 228 184 A 78 78 0 0 0 228 328" stroke="#F59E0B" strokeOpacity="0.6" strokeWidth="8" strokeLinecap="round" />
      <path d="M 284 184 A 78 78 0 0 1 284 328" stroke="#F59E0B" strokeOpacity="0.6" strokeWidth="8" strokeLinecap="round" />

      <circle cx="256" cy="256" r="108" fill={`url(#${uid}-halo)`} />
      <circle cx="256" cy="256" r="46" fill={`url(#${uid}-core)`} />
      <circle cx="256" cy="256" r="19" fill="#0B0D11" />
      <circle cx="271" cy="241" r="7.5" fill="#FFFBEB" fillOpacity="0.95" />
      <circle cx="243" cy="268" r="3.5" fill="#FEF3C7" fillOpacity="0.6" />

      <circle cx="384" cy="128" r="14" fill="#10B981" fillOpacity="0.22" />
      <circle cx="384" cy="128" r="7" fill="#34D399" />
    </svg>
  )
}
