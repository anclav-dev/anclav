/* Brand marks for the secret stores (Settings → Secrets, docs/DESIGN.md §6–§7):
   macOS Keychain (monochrome shield-and-key), 1Password (official concentric
   lock circle), and Bitwarden (official split shield). Plain crisp SVGs,
   silent for screen readers because the store name stands beside them. */
import type { StoreKind } from '~/shared/api-types-secrets'
import { cn } from '~/shared/lib/cn'

function KeychainMark(className: string) {
  return (
    <svg aria-hidden="true" className={className} viewBox="0 0 24 24" fill="none">
      <path
        d="M12 2.25 4.25 5.4v5.85c0 4.95 3.3 9.35 7.75 10.5 4.45-1.15 7.75-5.55 7.75-10.5V5.4L12 2.25Z"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinejoin="round"
      />
      <circle cx="12" cy="9.5" r="2.25" stroke="currentColor" strokeWidth="1.65" />
      <path
        d="M12 11.75v5.5m0-2.5h2.25m-2.25 2h1.75"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

function OnePasswordMark(className: string) {
  return (
    <svg aria-hidden="true" className={className} viewBox="0 0 24 24" fill="none">
      <circle cx="12" cy="12" r="10" fill="#1A8CFF" />
      <circle cx="12" cy="12" r="6.9" fill="#0A0A0A" />
      <circle cx="12" cy="12" r="5.1" fill="#EDEDED" />
      <path
        d="M10.75 7.75a1.25 1.25 0 0 1 2.5 0v2.35l-.65.65.65.65v4.85a1.25 1.25 0 0 1-2.5 0v-2.35l.65-.65-.65-.65V7.75Z"
        fill="#0A0A0A"
      />
    </svg>
  )
}

function BitwardenMark(className: string) {
  return (
    <svg aria-hidden="true" className={className} viewBox="0 0 24 24" fill="none">
      <path
        fillRule="evenodd"
        clipRule="evenodd"
        d="M19.8 3.6c-.45-.25-.95-.35-1.45-.35H5.65c-.5 0-1 .1-1.45.35-.7.4-1.2 1.15-1.2 2v5.75c0 4.6 3.05 8.2 8.25 10.75.48.24 1.02.24 1.5 0 5.2-2.55 8.25-6.15 8.25-10.75V5.6c0-.85-.5-1.6-1.2-2ZM12 6.05H6.15v5.3c0 3.05 1.85 5.6 5.85 7.65V6.05Z"
        fill="#175DDC"
      />
    </svg>
  )
}

export function StoreIcon({ kind, className = 'size-5' }: { kind: StoreKind; className?: string }) {
  return (
    <span aria-hidden="true" className={cn('inline-flex shrink-0 items-center justify-center text-muted-foreground', className)}>
      {kind === 'keychain'
        ? KeychainMark('size-full')
        : kind === '1password'
          ? OnePasswordMark('size-full')
          : BitwardenMark('size-full')}
    </span>
  )
}
