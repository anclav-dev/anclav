/* Unit & UI tests for Proxy Library export formatters and ProxyExportDialog. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { ProxyExportDialog } from '../src/features/settings/components/ProxyExportDialog.tsx'
import { api, type ProxyExportFormat, type SavedProxyView } from '../src/shared/api.ts'
import { formatProxyPreview } from '../src/shared/proxy-export-format.ts'

const SAMPLE_PROXY: SavedProxyView = {
  id: 'a1b2c3d4e501',
  name: 'SG ISP',
  kind: 'socks5',
  endpoint: '92.113.90.88:45351',
  user: 'alice',
  hasPassword: true,
  names: 'proxy',
  profileCount: 1,
  profiles: ['anclav'],
}

describe('proxy export formatter', () => {
  it('renders masked previews across all six formats', () => {
    assert.equal(formatProxyPreview(SAMPLE_PROXY, 'url'), 'socks5://alice:••••••••@92.113.90.88:45351')
    assert.equal(formatProxyPreview(SAMPLE_PROXY, 'hostPortUserPass'), '92.113.90.88:45351:alice:••••••••')
    assert.equal(formatProxyPreview(SAMPLE_PROXY, 'userPassAtHostPort'), 'alice:••••••••@92.113.90.88:45351')
    assert.equal(formatProxyPreview(SAMPLE_PROXY, 'hostPortAtUserPass'), '92.113.90.88:45351@alice:••••••••')
    assert.equal(
      formatProxyPreview(SAMPLE_PROXY, 'curl'),
      "curl --proxy 'socks5h://alice:••••••••@92.113.90.88:45351' https://api.ipify.org",
    )
    const json = JSON.parse(formatProxyPreview(SAMPLE_PROXY, 'json')) as Record<string, unknown>
    assert.equal(json.type, 'socks5')
    assert.equal(json.host, '92.113.90.88')
    assert.equal(json.port, 45351)
    assert.equal(json.username, 'alice')
    assert.equal(json.password, '••••••••')
  })

  it('omits credentials cleanly for unauthenticated proxies', () => {
    const openProxy: SavedProxyView = { ...SAMPLE_PROXY, kind: 'http', user: undefined, hasPassword: false }
    assert.equal(formatProxyPreview(openProxy, 'url'), 'http://92.113.90.88:45351')
    assert.equal(formatProxyPreview(openProxy, 'hostPortUserPass'), '92.113.90.88:45351')
  })
})

describe('ProxyExportDialog', () => {
  it('switches formats live, keeps password masked, and calls copyProxyExport', async () => {
    const calls: { id: string; format: ProxyExportFormat }[] = []
    let closed = false
    const orig = api.copyProxyExport
    api.copyProxyExport = async (id, format) => {
      calls.push({ id, format })
      return { ephemeral: true }
    }
    try {
      renderUi(h(ProxyExportDialog, { proxy: SAMPLE_PROXY, onClose: () => { closed = true } }))
      const preview = () => document.querySelector('[data-slot="proxy-export-preview"]')?.textContent ?? ''
      assert.equal(preview(), 'socks5://alice:••••••••@92.113.90.88:45351')

      fireEvent.click(screen.getByRole('radio', { name: /host:port:user:pass/ }))
      assert.equal(preview(), '92.113.90.88:45351:alice:••••••••')

      fireEvent.click(screen.getByRole('radio', { name: /curl/ }))
      assert.ok(preview().includes("curl --proxy 'socks5h://alice:••••••••@92.113.90.88:45351'"))

      fireEvent.click(screen.getByRole('button', { name: 'Copy' }))
      await waitFor(() => assert.equal(calls.length, 1))
      assert.deepEqual(calls[0], { id: SAMPLE_PROXY.id, format: 'curl' })
      assert.equal(closed, true)
    } finally {
      api.copyProxyExport = orig
    }
  })
})
