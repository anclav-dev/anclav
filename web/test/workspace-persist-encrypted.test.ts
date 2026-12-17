/* Open file paths of a profile whose disk is encrypted never reach the host's
   plaintext `localStorage`; other profiles keep theirs across launches. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import './dom.ts'
import { persistableWorkspaces } from '../src/app/workspace-mode-persist.ts'
import { dropProfile, followProfiles, startWorkspaces, workspaces } from '../src/app/workspace-mode-store.ts'
import { EMPTY_WORKSPACE, openFile } from '../src/app/workspace-mode-model.ts'
import { api, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored, writeStored } from '../src/shared/storage.ts'

const SECRET = '/home/user/clients/acme-merger/terms-draft.md'

describe('persisted work areas', () => {
  it('keep no file paths of an encrypted profile', () => {
    const ws = openFile(EMPTY_WORKSPACE, SECRET, 'pinned')
    const out = persistableWorkspaces({ sealed: ws, plain: ws }, id => id === 'sealed')
    assert.equal(out.sealed, undefined, 'nothing else to keep: no entry at all')
    assert.deepEqual(out.plain.files, [{ path: SECRET }])
    assert.equal(out.plain.activeFile, SECRET)
  })

  it('are written without the encrypted profile’s paths by the store', async () => {
    const was = api.listProfiles
    const base = (await api.listProfiles())[0]
    const sealed = { ...base, id: 'sealed-files', name: 'Sealed', encrypted: true } as ProfileSummary
    const plain = { ...base, id: 'plain-files', name: 'Plain', encrypted: false } as ProfileSummary
    api.listProfiles = async () => [sealed, plain]
    try {
      refreshProfiles()
      await new Promise(r => setTimeout(r, 20))
      workspaces.openFile('sealed-files', SECRET, 'pinned')
      workspaces.openFile('plain-files', '/home/user/notes.md', 'pinned')
      const raw = readStored(STORAGE_KEYS.workAreas) ?? ''
      assert.equal(raw.includes('acme-merger'), false, 'the encrypted profile’s path stays off the disk')
      assert.equal(raw.includes('/home/user/notes.md'), true, 'a plain profile keeps its tabs')
    } finally {
      dropProfile('sealed-files')
      dropProfile('plain-files')
      api.listProfiles = was
    }
  })
  it('keep what was written before for a profile not known yet', () => {
    const ws = openFile(EMPTY_WORKSPACE, '/home/user/new.md', 'pinned')
    const previous = { later: { terminalTabs: [1], files: [{ path: '/home/user/old.md' }], activeFile: '/home/user/old.md' } }
    const out = persistableWorkspaces({ later: ws }, () => undefined, previous)
    assert.deepEqual(out.later.files, [{ path: '/home/user/old.md' }], 'neither the new tabs nor nothing')
    assert.equal(JSON.stringify(out).includes('new.md'), false)
  })

  it('drop paths an earlier version wrote for an encrypted profile once the list is known', async () => {
    const was = api.listProfiles
    const base = (await api.listProfiles())[0]
    api.listProfiles = async () => [{ ...base, id: 'sealed-old', name: 'Sealed', encrypted: true } as ProfileSummary]
    try {
      writeStored(STORAGE_KEYS.workAreas, JSON.stringify({
        'sealed-old': { terminalTabs: [1], files: [{ path: SECRET }], activeFile: SECRET },
      }))
      startWorkspaces()
      refreshProfiles()
      await new Promise(r => setTimeout(r, 20))
      followProfiles(new Set(['sealed-old']))
      const raw = readStored(STORAGE_KEYS.workAreas) ?? ''
      assert.equal(raw.includes('acme-merger'), false, 'the old path is gone without any workspace change')
      assert.equal(raw.includes('sealed-old'), true, 'its terminal tabs stay')
    } finally {
      dropProfile('sealed-old')
      api.listProfiles = was
    }
  })
})
