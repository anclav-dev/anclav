/* Settings → MCP: opt-in toggle, 4 client formats (Claude Code, OpenCode,
   Claude Desktop, JSON) with shell-safe quoting, copy action, and 7-tool list. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { buildMcpSnippet } from '../src/features/settings/components/mcp-snippets.ts'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { api, type AppSettings } from '../src/shared/api.ts'

const saved = {
  appSettings: api.appSettings,
  setMcpEnabled: api.setMcpEnabled,
  clipboard: navigator.clipboard,
}

afterEach(() => {
  api.appSettings = saved.appSettings
  api.setMcpEnabled = saved.setMcpEnabled
  Object.defineProperty(navigator, 'clipboard', { value: saved.clipboard, configurable: true })
  window.location.hash = ''
})

function makeSettings(mcpEnabled: boolean, mcpCliPath = '/Applications/anclav.app/Contents/MacOS/anclav'): AppSettings {
  return {
    image: null,
    oldImages: { count: 0, bytes: 0, removeOnImport: true },
    idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
    updateHarnesses: true,
    menuBarIcon: true,
    toolAskAlert: 'notify',
    ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
    mcpEnabled,
    mcpCliPath,
    privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
    about: { version: '0.1.0', build: 'test' },
  }
}

describe('SettingsPage MCP section', () => {
  it('toggles host MCP server on, switches across all 4 client formats, and copies each snippet', async () => {
    window.location.hash = '#settings/mcp'
    const copied: string[] = []
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText: async (text: string) => { copied.push(text) } },
      configurable: true,
    })

    const calls: boolean[] = []
    api.appSettings = async () => makeSettings(false)
    api.setMcpEnabled = async on => {
      calls.push(on)
      return makeSettings(on)
    }

    renderUi(h(SettingsPage))

    const toggle = await screen.findByRole('switch', { name: 'MCP server on this computer' })
    assert.equal(toggle.getAttribute('aria-checked'), 'false')
    assert.equal(screen.queryByRole('button', { name: 'Copy command' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Copy config' }), null)

    for (const tool of ['profiles', 'network', 'modules', 'folders', 'servers', 'system', 'browser']) {
      assert.ok(screen.getByText(tool), `expected tool badge ${tool}`)
    }
    assert.ok(screen.getByText(/Seven compact tools.*browser is opt-in per profile/))

    await userClick(toggle)
    await waitFor(() => assert.deepEqual(calls, [true]))

    // Open collapsible Manual config to access raw snippets.
    await userClick(await screen.findByRole('button', { name: 'Manual config' }))

    // 1. Default format: Claude Code CLI command.
    await userClick(await screen.findByRole('button', { name: 'Copy command' }))
    await waitFor(() => assert.equal(copied.length, 1))
    assert.equal(
      copied[0],
      'claude mcp add -s user anclav -- /Applications/anclav.app/Contents/MacOS/anclav mcp',
    )

    // 2. OpenCode opencode.json local MCP schema.
    await userClick(screen.getByRole('button', { name: 'OpenCode' }))
    assert.ok(screen.getByText(/opencode\.json/))
    await userClick(await screen.findByRole('button', { name: 'Copy config' }))
    await waitFor(() => assert.equal(copied.length, 2))
    const openCodeParsed = JSON.parse(copied[1]) as {
      mcp: { anclav: { type: string; command: string[] } }
    }
    assert.equal(openCodeParsed.mcp.anclav.type, 'local')
    assert.deepEqual(openCodeParsed.mcp.anclav.command, [
      '/Applications/anclav.app/Contents/MacOS/anclav',
      'mcp',
    ])

    // 3. Claude Desktop JSON snippet + exact macOS config file path hint.
    await userClick(screen.getByRole('button', { name: 'Claude Desktop' }))
    assert.ok(screen.getByText(/~\/Library\/Application Support\/Claude\/claude_desktop_config\.json/))
    await userClick(await screen.findByRole('button', { name: 'Copy config' }))
    await waitFor(() => assert.equal(copied.length, 3))
    const desktopParsed = JSON.parse(copied[2]) as { mcpServers: { anclav: { command: string; args: string[] } } }
    assert.equal(desktopParsed.mcpServers.anclav.command, '/Applications/anclav.app/Contents/MacOS/anclav')
    assert.deepEqual(desktopParsed.mcpServers.anclav.args, ['mcp'])

    // 4. Generic JSON snippet for Cursor / other local MCP clients.
    await userClick(screen.getByRole('button', { name: 'JSON' }))
    assert.ok(screen.getByText(/Cursor/))
    await userClick(await screen.findByRole('button', { name: 'Copy config' }))
    await waitFor(() => assert.equal(copied.length, 4))
    const jsonParsed = JSON.parse(copied[3]) as { mcpServers: { anclav: { command: string; args: string[] } } }
    assert.equal(jsonParsed.mcpServers.anclav.command, '/Applications/anclav.app/Contents/MacOS/anclav')
    assert.deepEqual(jsonParsed.mcpServers.anclav.args, ['mcp'])
  })

  it('shell-quotes CLI paths containing spaces and special characters cleanly', async () => {
    const spacedPath = '/Users/Jane Doe/My Apps/anclav.app/Contents/MacOS/anclav'
    assert.equal(
      buildMcpSnippet('claude-code', spacedPath),
      "claude mcp add -s user anclav -- '/Users/Jane Doe/My Apps/anclav.app/Contents/MacOS/anclav' mcp",
    )
    assert.deepEqual(
      JSON.parse(buildMcpSnippet('opencode', spacedPath)),
      { mcp: { anclav: { type: 'local', command: [spacedPath, 'mcp'] } } },
    )
    assert.equal(
      buildMcpSnippet('claude-code', "/Users/O'Brien/anclav"),
      "claude mcp add -s user anclav -- '/Users/O'\\''Brien/anclav' mcp",
    )
    assert.deepEqual(
      JSON.parse(buildMcpSnippet('opencode', '/tmp/my "app"/$bin/`cmd`\\dir/!bang')),
      { mcp: { anclav: { type: 'local', command: ['/tmp/my "app"/$bin/`cmd`\\dir/!bang', 'mcp'] } } },
    )

    window.location.hash = '#settings/mcp'
    const copied: string[] = []
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText: async (text: string) => { copied.push(text) } },
      configurable: true,
    })
    api.appSettings = async () => makeSettings(true, spacedPath)

    renderUi(h(SettingsPage))
    await userClick(await screen.findByRole('button', { name: 'Manual config' }))
    await userClick(await screen.findByRole('button', { name: 'Copy command' }))
    await waitFor(() => assert.equal(copied.length, 1))
    assert.equal(
      copied[0],
      "claude mcp add -s user anclav -- '/Users/Jane Doe/My Apps/anclav.app/Contents/MacOS/anclav' mcp",
    )

    await userClick(screen.getByRole('button', { name: 'OpenCode' }))
    await userClick(await screen.findByRole('button', { name: 'Copy config' }))
    await waitFor(() => assert.equal(copied.length, 2))
    assert.deepEqual(
      JSON.parse(copied[1]),
      { mcp: { anclav: { type: 'local', command: [spacedPath, 'mcp'] } } },
    )

    await userClick(screen.getByRole('button', { name: 'JSON' }))
    await userClick(await screen.findByRole('button', { name: 'Copy config' }))
    await waitFor(() => assert.equal(copied.length, 3))
    const parsed = JSON.parse(copied[2]) as { mcpServers: { anclav: { command: string; args: string[] } } }
    assert.equal(parsed.mcpServers.anclav.command, spacedPath)
    assert.deepEqual(parsed.mcpServers.anclav.args, ['mcp'])
  })
})
