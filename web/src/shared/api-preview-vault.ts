/* In-memory sample Profile Vault & browser logins for preview mode (`VITE_PREVIEW=1`). */
import type {
  BrowserLoginRevealed, BrowserLoginsView, ProfileVaultApi, VaultEntryInput, VaultEntryRevealed, VaultEntrySummary,
} from './api-types-vault'
import { CoreError } from './core-errors'

const entriesByProfile = new Map<string, VaultEntryRevealed[]>([
  ['client-a', [
    {
      id: '0000000000000001',
      label: 'GitHub',
      username: 'alice@client-a.example',
      url: 'https://github.com',
      secret: 'sample-github-pass',
      totpSecret: 'JBSWY3DPEHPK3PXP',
      notes: 'backup-1001\nbackup-1002',
      updatedAtUnix: 1_750_000_000,
    },
  ]],
])

const browserLoginsByProfile = new Map<string, BrowserLoginRevealed[]>([
  ['client-a', [
    {
      id: 'browser-login-1',
      hostname: 'https://news.ycombinator.com',
      username: 'alice_hn',
      password: 'sample-hn-password',
      timePasswordChanged: 1_750_000_000_000,
    },
  ]],
])

let nextSeq = 2

function toSummary(e: VaultEntryRevealed): VaultEntrySummary {
  return {
    id: e.id,
    label: e.label,
    username: e.username,
    ...(e.url ? { url: e.url } : {}),
    hasSecret: e.secret.length > 0,
    hasTotp: Boolean(e.totpSecret),
    hasNotes: Boolean(e.notes),
    updatedAtUnix: e.updatedAtUnix,
  }
}

function importAllPreviewLogins(id: string) {
  const logins = browserLoginsByProfile.get(id) ?? []
  const existing = [...(entriesByProfile.get(id) ?? [])]
  const seen = new Set(existing.map(e => `${e.label.toLowerCase()}\u0000${e.username.toLowerCase()}`))
  let imported = 0
  let duplicates = 0
  for (const login of logins) {
    const label = login.hostname.replace(/^https?:\/\//i, '').split('/')[0]?.replace(/^www\./i, '') || 'Browser login'
    const key = `${label.toLowerCase()}\u0000${login.username.toLowerCase()}`
    if (seen.has(key)) {
      duplicates += 1
      continue
    }
    seen.add(key)
    existing.push({
      id: String(nextSeq++).padStart(16, '0'),
      label,
      username: login.username,
      url: login.hostname,
      secret: login.password,
      updatedAtUnix: Math.floor(Date.now() / 1000),
    })
    imported += 1
  }
  entriesByProfile.set(id, existing)
  return {
    imported,
    duplicates,
    limitReached: 0,
    primaryPasswordProtected: false,
    entries: existing.map(toSummary),
  }
}

export function previewVaultApi(
  delay: <T>(value: T) => Promise<T>,
  hasBrowser: (id: string) => boolean,
  isRunning: (id: string) => boolean,
): ProfileVaultApi {
  return {
    listVaultEntries: id => delay((entriesByProfile.get(id) ?? []).map(toSummary)),
    revealVaultEntry(id, entryId) {
      const found = (entriesByProfile.get(id) ?? []).find(e => e.id === entryId)
      if (!found) return Promise.reject(new CoreError({ kind: 'notFound', code: 'vaultNotFound' }))
      return delay({ ...found })
    },
    addVaultEntry(id, input: VaultEntryInput) {
      const label = input.label.trim()
      if (!label) return Promise.reject(new CoreError({ kind: 'invalid', code: 'vaultValue', params: { why: 'emptyLabel' } }))
      const created: VaultEntryRevealed = {
        id: String(nextSeq++).padStart(16, '0'),
        label,
        username: input.username.trim(),
        ...(input.url?.trim() ? { url: input.url.trim() } : {}),
        secret: input.secret,
        ...(input.totpSecret?.trim() ? { totpSecret: input.totpSecret.trim() } : {}),
        ...(input.notes?.trim() ? { notes: input.notes } : {}),
        updatedAtUnix: Math.floor(Date.now() / 1000),
      }
      const list = entriesByProfile.get(id) ?? []
      entriesByProfile.set(id, [...list, created])
      return delay(toSummary(created))
    },
    updateVaultEntry(id, entryId, input: VaultEntryInput) {
      const list = entriesByProfile.get(id) ?? []
      const idx = list.findIndex(e => e.id === entryId)
      if (idx < 0) return Promise.reject(new CoreError({ kind: 'notFound', code: 'vaultNotFound' }))
      const label = input.label.trim()
      if (!label) return Promise.reject(new CoreError({ kind: 'invalid', code: 'vaultValue', params: { why: 'emptyLabel' } }))
      const updated: VaultEntryRevealed = {
        id: entryId,
        label,
        username: input.username.trim(),
        ...(input.url?.trim() ? { url: input.url.trim() } : {}),
        secret: input.secret,
        ...(input.totpSecret?.trim() ? { totpSecret: input.totpSecret.trim() } : {}),
        ...(input.notes?.trim() ? { notes: input.notes } : {}),
        updatedAtUnix: Math.floor(Date.now() / 1000),
      }
      entriesByProfile.set(id, list.map((e, i) => (i === idx ? updated : e)))
      return delay(toSummary(updated))
    },
    deleteVaultEntry(id, entryId) {
      const list = entriesByProfile.get(id) ?? []
      entriesByProfile.set(id, list.filter(e => e.id !== entryId))
      return delay(undefined)
    },
    vaultTotpCode(id, entryId) {
      const found = (entriesByProfile.get(id) ?? []).find(e => e.id === entryId)
      if (!found?.totpSecret) return Promise.reject(new CoreError({ kind: 'invalid', code: 'vaultValue', params: { why: 'noTotp' } }))
      const now = Math.floor(Date.now() / 1000)
      return delay({ code: '482913', remainingSecs: 30 - (now % 30), period: 30 })
    },
    copyVaultField: () => delay(undefined),
    pasteVaultFieldToBrowser: () => delay(undefined),
    listBrowserLogins(id): Promise<BrowserLoginsView> {
      if (!hasBrowser(id)) return delay({ status: 'noBrowser', logins: [] })
      if (!isRunning(id)) return delay({ status: 'machineStopped', logins: [] })
      const logins = (browserLoginsByProfile.get(id) ?? []).map(({ id: lid, hostname, username, timePasswordChanged }) => ({
        id: lid, hostname, username, timePasswordChanged,
      }))
      return delay({ status: 'ready', logins })
    },
    revealBrowserLogin(id, loginId) {
      const found = (browserLoginsByProfile.get(id) ?? []).find(l => l.id === loginId)
      if (!found) return Promise.reject(new CoreError({ kind: 'notFound', code: 'vaultNotFound' }))
      return delay({ ...found })
    },
    copyBrowserLogin: () => delay(undefined),
    saveBrowserLoginToVault(id, loginId) {
      const found = (browserLoginsByProfile.get(id) ?? []).find(l => l.id === loginId)
      if (!found) return Promise.reject(new CoreError({ kind: 'notFound', code: 'vaultNotFound' }))
      const label = found.hostname.replace(/^https?:\/\//i, '').split('/')[0]?.replace(/^www\./i, '') || 'Browser login'
      const created: VaultEntryRevealed = {
        id: String(nextSeq++).padStart(16, '0'),
        label,
        username: found.username,
        url: found.hostname,
        secret: found.password,
        updatedAtUnix: Math.floor(Date.now() / 1000),
      }
      const list = entriesByProfile.get(id) ?? []
      entriesByProfile.set(id, [...list, created])
      return delay(toSummary(created))
    },
    importAllBrowserLoginsToVault: id => delay(importAllPreviewLogins(id)),
  }
}
