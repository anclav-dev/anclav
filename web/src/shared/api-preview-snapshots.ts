/* Sample local disk snapshots for the browser preview (`api-preview.ts`). */
import type { ProfileState, SnapshotsApi, SnapshotView } from './api-types'
import { CoreError } from './core-errors'

const SNAPSHOT_NAME_MAX = 80
const SNAPSHOTS_MAX = 20

const now = Math.floor(Date.now() / 1000)
const store: Record<string, SnapshotView[]> = {
  personal: [
    {
      id: 's-1765600000-a1b2c3d4',
      name: 'Before browser upgrade',
      createdAtSecs: now - 3600 * 3,
      encrypted: false,
      sizeBytes: 1_850_000_000,
    },
  ],
}
let seq = 1

export function previewSnapshotsApi(
  stateOf: (id: string) => ProfileState,
  isEncrypted: (id: string) => boolean,
  later: <T>(value: T) => Promise<T>,
): SnapshotsApi {
  return {
    listSnapshots: id => later((store[id] ?? []).map(s => ({ ...s }))),
    async createSnapshot(id, rawName = null) {
      if (stateOf(id) !== 'stopped') {
        throw new CoreError({ kind: 'running', code: 'running' })
      }
      const list = store[id] ?? []
      if (list.length >= SNAPSHOTS_MAX) {
        throw new CoreError({
          kind: 'invalid',
          code: 'snapshot',
          params: { why: 'tooMany', max: String(SNAPSHOTS_MAX) },
        })
      }
      let name = `Snapshot ${new Date().toISOString().slice(0, 16).replace('T', ' ')}`
      if (rawName !== null) {
        const trimmed = rawName.trim()
        if (!trimmed) throw new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'emptyName' } })
        if ([...trimmed].length > SNAPSHOT_NAME_MAX) {
          throw new CoreError({
            kind: 'invalid',
            code: 'snapshot',
            params: { why: 'nameTooLong', max: String(SNAPSHOT_NAME_MAX) },
          })
        }
        name = trimmed
      }
      const createdAtSecs = Math.floor(Date.now() / 1000)
      const created: SnapshotView = {
        id: `s-${createdAtSecs}-${String(seq++).padStart(8, '0')}`,
        name,
        createdAtSecs,
        encrypted: isEncrypted(id),
        sizeBytes: 1_400_000_000,
      }
      store[id] = [created, ...list]
      return later({ ...created })
    },
    async restoreSnapshot(id, snapshotId, withBackup = false) {
      if (stateOf(id) !== 'stopped') {
        throw new CoreError({ kind: 'running', code: 'running' })
      }
      const found = (store[id] ?? []).find(s => s.id === snapshotId)
      if (!found) throw new CoreError({ kind: 'notFound', code: 'snapshotNotFound' })
      if (found.encrypted !== isEncrypted(id)) {
        throw new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'encryptionMismatch' } })
      }
      if (withBackup) await this.createSnapshot(id, 'Before restore ' + snapshotId)
      return later({ ...found })
    },
    async deleteSnapshot(id, snapshotId) {
      const list = store[id] ?? []
      if (!list.some(s => s.id === snapshotId)) {
        throw new CoreError({ kind: 'notFound', code: 'snapshotNotFound' })
      }
      store[id] = list.filter(s => s.id !== snapshotId)
      return later(undefined)
    },
  }
}
