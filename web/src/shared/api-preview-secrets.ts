/* The browser preview's secret stores: the Keychain in use, 1Password ready,
   Bitwarden locked until unlocked with any password; a move steps through two
   profiles. Never used by the app with its core. */
import type { MasterKeyBackend, MoveEvent, MoveRow, SecretStoreView, SecretsApi, StorePlace } from './api-types'
import { CoreError } from './core-errors'

let previewMasterKeyBackend: MasterKeyBackend = 'keyfile'

let view: SecretStoreView = {
  chosen: { kind: 'keychain', onepasswordVault: 'anclav', bitwardenFolder: 'anclav', bitwardenCollection: null },
  stores: [
    { kind: 'keychain', version: null, state: 'ready' },
    { kind: '1password', version: '2.30.0', state: 'ready' },
    { kind: 'bitwarden', version: '2024.9.0', state: 'locked' },
  ],
}

function currentView(): SecretStoreView {
  return view.chosen.kind === 'keychain'
    ? { ...view, masterKeyBackend: previewMasterKeyBackend }
    : { ...view, masterKeyBackend: undefined }
}

const ROWS: MoveRow[] = [
  { key: 'a'.repeat(32), name: 'Work', server: false },
  { key: 'b'.repeat(32), name: 'Personal', server: false },
  { key: 'server-c1', name: 'box', server: true },
]

const listeners = new Set<(e: MoveEvent) => void>()
const STEP_MS = 400
const PREVIEW_RECOVERY_KEY =
  'ANCL-00000-00000-00000-00000-00000-00000-00000-00000-00000-00000-6M2G0'

export function previewSecretsApi(later: <T>(value: T) => Promise<T>): SecretsApi {
  return {
    secretStore: () => later(currentView()),
    setMasterKeyBackend: backend => {
      previewMasterKeyBackend = backend
      return later(currentView())
    },
    unlockSecretStore: (kind, password) => {
      if (kind === 'bitwarden' && !password) {
        return Promise.reject(new CoreError({ kind: 'locked', code: 'storeLocked', params: { store: kind } }))
      }
      view = { ...view, stores: view.stores.map(s => (s.kind === kind ? { ...s, state: 'ready' } : s)) }
      return later(currentView())
    },
    secretsToMove: () => later(ROWS),
    moveSecrets: async (to: StorePlace) => {
      if (view.stores.find(s => s.kind === to.kind)?.state === 'locked') {
        throw new CoreError({ kind: 'locked', code: 'storeLocked', params: { store: to.kind } })
      }
      for (const row of ROWS) {
        for (const step of ['copying', 'copied'] as const) {
          await new Promise(done => setTimeout(done, STEP_MS))
          for (const l of listeners) l({ key: row.key, step })
        }
      }
      view = { ...view, chosen: to }
      return { moved: ROWS.length, leftInOld: 0, sharedItems: false, lost: 0, view: currentView() }
    },
    exportVaultRecoveryKey: () => later(PREVIEW_RECOVERY_KEY),
    copyVaultRecoveryKey: async () => {
      await later(undefined)
      await navigator.clipboard?.writeText(PREVIEW_RECOVERY_KEY).catch(() => {})
    },
    restoreVaultRecoveryKey: async key => {
      await later(undefined)
      const norm = key.replace(/[\s-]+/g, '').toUpperCase()
      if (!norm.startsWith('ANCL') || norm.length !== 59) {
        throw new CoreError({ kind: 'invalid', code: 'recoveryKey', params: { why: 'invalidFormat' } })
      }
    },
    panicLockAll: () => later({ stoppedMachines: 1, lockedContainers: 1, errors: [] }),
    onSecretsMove: listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}
