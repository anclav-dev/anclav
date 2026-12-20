/* Where the profiles' secrets are kept (ADR 0021; `apps/desktop/src/secret_store.rs`):
   the Keychain, 1Password or Bitwarden, how each stands, and moving them all. */

export type StoreKind = 'keychain' | '1password' | 'bitwarden'
export type StoreState = 'ready' | 'locked' | 'signedOut' | 'noProgram'
export type MasterKeyBackend = 'keyfile' | 'keychain' | 'dpapi'

/** A store and where in it. */
export type StorePlace = {
  kind: StoreKind
  onepasswordVault: string
  bitwardenFolder: string
  bitwardenCollection: string | null
}

export type StoreRow = { kind: StoreKind; version: string | null; state: StoreState }

export type SecretStoreView = {
  chosen: StorePlace
  stores: StoreRow[]
  masterKeyBackend?: MasterKeyBackend
}

/** A profile's, server's or proxy's secrets a move goes through; `name`: none for
 *  secrets no profile owns any more. */
export type MoveRow = { key: string; name: string | null; server: boolean; proxy?: boolean }

export type MoveStep = 'copying' | 'copied' | 'failed' | 'undone'
export type MoveEvent = { key: string; step: MoveStep }

/** `sharedItems`: the old and the new store were one place under two names
 *  (removing stopped, what was removed was written again); `lost`: removed and
 *  not written again. */
export type MoveDone = { moved: number; leftInOld: number; sharedItems: boolean; lost: number; view: SecretStoreView }

/** Outcome of an emergency Panic Lock All sweep (`apps/desktop/src/panic_lock.rs`). */
export type PanicLockResult = { stoppedMachines: number; lockedContainers: number; errors: string[] }

export type SecretsApi = {
  secretStore(): Promise<SecretStoreView>
  /** Switches where the local vault master key is stored (`keyfile` vs OS `keychain`). */
  setMasterKeyBackend(backend: MasterKeyBackend): Promise<SecretStoreView>
  /** Bitwarden with its master password (used once, never kept); the others
   *  ask in their own app. */
  unlockSecretStore(kind: StoreKind, password: string | null): Promise<SecretStoreView>
  secretsToMove(): Promise<MoveRow[]>
  /** Moves every secret to `to`, then uses it; nothing moves when anything fails. */
  moveSecrets(to: StorePlace): Promise<MoveDone>
  /** Exports the active `vault.enc` master key as a verifiable Crockford Base32 recovery key. */
  exportVaultRecoveryKey(): Promise<string>
  /** Copies the active `vault.enc` recovery key to the clipboard with 30s auto-clear. */
  copyVaultRecoveryKey(): Promise<void>
  /** Verifies and restores a `vault.enc` recovery key into macOS Keychain. */
  restoreVaultRecoveryKey(key: string): Promise<void>
  /** Stops all running local VMs, locks all encrypted containers, and clears cached vault keys. */
  panicLockAll(): Promise<PanicLockResult>
  onSecretsMove(listener: (event: MoveEvent) => void): () => void
}
