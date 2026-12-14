/* Preview mock implementation of Session Transfer v2 commands for browser dev mode. */
import type {
  PendingTransferDetail, PendingTransferSummary, ProfileSummary, TransferApi,
} from './api-types'
import { isPersonaEnabled } from './profile-modes'
import { CoreError } from './core-errors'

const SAMPLE_ID = '0123456789abcdef0123456789abcdef'

export function previewTransferApi(
  later: <T>(value: T) => Promise<T>,
  profiles: () => ProfileSummary[],
  createAndStart: (name: string) => ProfileSummary,
): TransferApi {
  let staged: PendingTransferDetail | null = {
    id: SAMPLE_ID,
    sourceUrl: 'https://claude.ai/chat',
    primaryDomain: 'claude.ai',
    createdAtUnix: Math.floor(Date.now() / 1000),
    expiresAtUnix: Math.floor(Date.now() / 1000) + 15 * 60,
    preferredProfileId: 'client-a',
    totalCookies: 14,
    domains: [
      { domain: 'claude.ai', cookieCount: 9, httpOnlyCount: 4, secureCount: 9, authCookieCount: 5 },
      { domain: 'accounts.google.com', cookieCount: 5, httpOnlyCount: 3, secureCount: 5, authCookieCount: 3 },
    ],
    hints: {
      os: 'macos',
      language: 'en-US',
      timezone: 'Europe/Berlin',
      screen: [1920, 1080],
      cores: 8,
      userAgent: 'Mozilla/5.0',
      inferredCountry: 'DE',
    },
    profiles: [],
  }

  const listListeners = new Set<(items: PendingTransferSummary[]) => void>()

  const summaries = (): PendingTransferSummary[] => (staged ? [{
    id: staged.id,
    sourceUrl: staged.sourceUrl,
    primaryDomain: staged.primaryDomain,
    cookieCount: staged.totalCookies,
    domainCount: staged.domains.length,
    createdAtUnix: staged.createdAtUnix,
    expiresAtUnix: staged.expiresAtUnix,
    preferredProfileId: staged.preferredProfileId,
  }] : [])

  const notify = () => {
    const next = summaries()
    for (const l of listListeners) l(next)
  }

  return {
    listPendingTransfers: () => later(summaries()),
    getPendingTransfer: id => {
      if (!staged || staged.id !== id) {
        return Promise.reject(new CoreError({ kind: 'notFound', code: 'missing' }))
      }
      const snapshots = profiles().map(p => ({
        id: p.id,
        name: p.name,
        state: p.state,
        location: 'local' as const,
        hasBrowser: p.browserCap === 'ready',
        browserCap: p.browserCap,
        personaEnabled: isPersonaEnabled(p),
        exitKind: p.exit,
        exitCountry: p.id === 'client-a' ? 'DE' : p.id === 'personal' ? 'NL' : null,
        exitLabel: p.id === 'client-a' ? 'Frankfurt Residential' : null,
        os: 'linux' as const,
        screen: [1920, 1080] as [number, number],
        language: p.id === 'client-a' ? 'de-DE' : 'en-US',
        timezone: p.id === 'client-a' ? 'Europe/Berlin' : 'UTC',
      }))
      return later({ ...staged, profiles: snapshots })
    },
    discardPendingTransfer: id => {
      if (staged?.id === id) {
        staged = null
        notify()
      }
      return later(undefined)
    },
    applyPendingTransfer: (id, _profileId, selectedDomains, alignFingerprint) => {
      if (!staged || staged.id !== id) {
        return Promise.reject(new CoreError({ kind: 'notFound', code: 'missing' }))
      }
      const count = staged.domains
        .filter(d => selectedDomains.includes(d.domain))
        .reduce((acc, d) => acc + d.cookieCount, 0)
      staged = null
      notify()
      return later({
        importedCookies: count,
        alignedFields: alignFingerprint ? ['language', 'timezone', 'screen'] : [],
        openedUrl: true,
        warnings: ['The profile uses its own exit IP and Firefox engine; some sites may still ask to sign in again.'],
      })
    },
    createProfileFromTransfer: (id, name) => {
      if (!staged || staged.id !== id) {
        return Promise.reject(new CoreError({ kind: 'notFound', code: 'missing' }))
      }
      const created = createAndStart(name?.trim() || staged.primaryDomain || 'Session')
      staged = { ...staged, preferredProfileId: created.id }
      notify()
      return later({ profileId: created.id, profileName: created.name, transferId: id, startError: null })
    },
    onTransferStaged: () => () => {},
    onPendingTransfersChanged: listener => {
      listListeners.add(listener)
      return () => listListeners.delete(listener)
    },
  }
}
