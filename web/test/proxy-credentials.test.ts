import { strict as assert } from 'node:assert'
import { afterEach, it } from 'node:test'
import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProxyEditForm } from '../src/features/settings/components/ProxyEditForm.tsx'
import { BulkImportDialog } from '../src/shared/proxy-bulk-import.tsx'
import { api, type ProxyCheckEvent, type SavedProxyView } from '../src/shared/api.ts'

const saved: SavedProxyView = {
  id: 'saved', kind: 'socks5', endpoint: 'proxy.example:1080', user: 'alice', hasPassword: true,
  names: 'proxy', profileCount: 0, profiles: [],
}
const original = {
  onProxyCheck: api.onProxyCheck, parseProxyList: api.parseProxyList, checkProxyList: api.checkProxyList,
  importProxyList: api.importProxyList, saveProxy: api.saveProxy,
}
afterEach(() => { Object.assign(api, original) })

it('requires a new password after changing the proxy address and sends it verbatim', async () => {
  let sent: string | undefined
  api.saveProxy = async input => { sent = input.password; return saved }
  renderUi(h(ProxyEditForm, { proxy: saved, onSaved: () => {} }))
  const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement
  assert.equal(save.disabled, false)
  fireEvent.change(screen.getByLabelText('Address'), { target: { value: 'another.example:1080' } })
  assert.equal(save.disabled, true)
  fireEvent.change(screen.getByLabelText('Password'), { target: { value: ' p#/% ' } })
  await userClick(save)
  await waitFor(() => assert.equal(sent, ' p#/% '))
})

it('only replaces checked passwords on explicit action and ignores previous runs', async () => {
  let emit!: (event: ProxyCheckEvent) => void
  let run: number | undefined
  let replaced = false
  api.onProxyCheck = listener => { emit = listener; return () => {} }
  api.parseProxyList = async () => ({
    entries: [{ ...saved, key: 'key', lineNumber: 1, alreadySaved: true }],
    duplicates: 0, existingDuplicates: 1, invalid: [], truncated: 0,
  })
  api.checkProxyList = async (_text, _kind, runId) => { run = runId; return [] }
  api.importProxyList = async (_text, _kind, keys, _checks, replace) => {
    assert.deepEqual(keys, ['key'])
    replaced = replace === true
    return { added: [], updated: [saved], skippedDuplicates: 0 }
  }
  let imported: SavedProxyView[] = []
  renderUi(h(BulkImportDialog, {
    open: true, initialText: 'socks5h://alice:correct@proxy.example:1080',
    onOpenChange: () => {}, onImported: rows => { imported = rows },
  }))
  await waitFor(() => assert.ok(run))
  const event = { id: 'key', check: { ok: true, rttMs: 42, checkedAt: 1 } }
  await act(async () => emit({ ...event, runId: 0 }))
  assert.equal(screen.queryByRole('button', { name: /Update saved passwords/ }), null)
  await act(async () => emit({ ...event, runId: run }))
  assert.equal(replaced, false)
  await userClick(await screen.findByRole('button', { name: /Update saved passwords/ }))
  await waitFor(() => assert.deepEqual(imported, [saved]))
  assert.equal(replaced, true)
})
