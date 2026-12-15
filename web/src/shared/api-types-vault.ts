/* Wire shapes for the per-profile encrypted Vault and read-only browser logins
   (`apps/desktop/src/profile_vault.rs`, `apps/desktop/src/browser_logins.rs`). */

export type VaultEntrySummary = {
  id: string
  label: string
  username: string
  url?: string
  hasSecret: boolean
  hasTotp: boolean
  hasNotes: boolean
  updatedAtUnix: number
}

export type VaultEntryRevealed = {
  id: string
  label: string
  username: string
  url?: string
  secret: string
  totpSecret?: string
  notes?: string
  updatedAtUnix: number
}

export type VaultEntryInput = {
  label: string
  username: string
  url?: string | null
  secret: string
  totpSecret?: string | null
  notes?: string | null
}

export type TotpCodeView = {
  code: string
  remainingSecs: number
  period: number
}

export type VaultCopyField = 'username' | 'secret' | 'totp' | 'notes'

export type VaultPasteField = 'username' | 'secret' | 'totp'

export type BrowserLoginCopyField = 'username' | 'password'

export type BrowserLoginSummary = {
  id: string
  hostname: string
  username: string
  timePasswordChanged: number
}

export type BrowserLoginRevealed = {
  id: string
  hostname: string
  username: string
  password: string
  timePasswordChanged: number
}

export type BrowserLoginsStatus = 'ready' | 'noBrowser' | 'machineStopped' | 'primaryPassword'

export type BrowserLoginsView = {
  status: BrowserLoginsStatus
  logins: BrowserLoginSummary[]
}

export type BrowserLoginsImportResult = {
  imported: number
  duplicates: number
  limitReached: number
  primaryPasswordProtected: boolean
  entries: VaultEntrySummary[]
}

export type ProfileVaultApi = {
  listVaultEntries(id: string): Promise<VaultEntrySummary[]>
  revealVaultEntry(id: string, entryId: string): Promise<VaultEntryRevealed>
  addVaultEntry(id: string, input: VaultEntryInput): Promise<VaultEntrySummary>
  updateVaultEntry(id: string, entryId: string, input: VaultEntryInput): Promise<VaultEntrySummary>
  deleteVaultEntry(id: string, entryId: string): Promise<void>
  vaultTotpCode(id: string, entryId: string): Promise<TotpCodeView>
  copyVaultField(id: string, entryId: string, field: VaultCopyField): Promise<void>
  pasteVaultFieldToBrowser(profileId: string, entryId: string, field: VaultPasteField): Promise<void>
  listBrowserLogins(id: string): Promise<BrowserLoginsView>
  revealBrowserLogin(id: string, loginId: string): Promise<BrowserLoginRevealed>
  copyBrowserLogin(id: string, loginId: string, field: BrowserLoginCopyField): Promise<void>
  saveBrowserLoginToVault(id: string, loginId: string): Promise<VaultEntrySummary>
  importAllBrowserLoginsToVault(id: string): Promise<BrowserLoginsImportResult>
}
