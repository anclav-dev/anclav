/* Redacted Session Transfer v2 types (mirrors apps/desktop/src/transfer_views.rs
   and apps/desktop/src/transfer.rs). Raw cookie values never cross IPC to the UI. */
import type { BrowserCap, BrowserOs } from './browser-types'
import type { ExitKind } from './api-types-network'

export type TransferProfileState = 'stopped' | 'starting' | 'running' | 'stopping' | 'failed'

export type PendingTransferSummary = {
  id: string
  sourceUrl: string | null
  primaryDomain: string | null
  cookieCount: number
  domainCount: number
  createdAtUnix: number
  expiresAtUnix: number
  preferredProfileId: string | null
}

export type PendingDomain = {
  domain: string
  cookieCount: number
  httpOnlyCount: number
  secureCount: number
  authCookieCount: number
}

export type TransferHints = {
  os: string | null
  language: string | null
  timezone: string | null
  screen: [number, number] | null
  cores: number | null
  userAgent: string | null
  inferredCountry: string | null
}

export type TransferProfileSnapshot = {
  id: string
  name: string
  state: TransferProfileState
  location: 'local' | 'server'
  hasBrowser: boolean
  browserCap: BrowserCap
  personaEnabled: boolean
  exitKind: ExitKind
  exitCountry: string | null
  exitLabel: string | null
  os: BrowserOs
  screen: [number, number]
  language: string
  timezone: string
}

export type PendingTransferDetail = {
  id: string
  sourceUrl: string | null
  primaryDomain: string | null
  createdAtUnix: number
  expiresAtUnix: number
  preferredProfileId: string | null
  totalCookies: number
  domains: PendingDomain[]
  hints: TransferHints
  profiles: TransferProfileSnapshot[]
}

export type TransferResult = {
  importedCookies: number
  alignedFields: string[]
  openedUrl: boolean
  warnings: string[]
}

export type CreateFromTransferResult = {
  profileId: string
  profileName: string
  transferId: string
  startError: string | null
}

export type TransferApi = {
  listPendingTransfers(): Promise<PendingTransferSummary[]>
  getPendingTransfer(id: string): Promise<PendingTransferDetail>
  discardPendingTransfer(id: string): Promise<void>
  applyPendingTransfer(
    id: string,
    profileId: string,
    selectedDomains: string[],
    alignFingerprint: boolean,
  ): Promise<TransferResult>
  createProfileFromTransfer(
    id: string,
    name: string | null,
    proxyId: string | null,
    selectedDomains: string[],
  ): Promise<CreateFromTransferResult>
  onTransferStaged(listener: (id: string) => void): () => void
  onPendingTransfersChanged(listener: (items: PendingTransferSummary[]) => void): () => void
}
