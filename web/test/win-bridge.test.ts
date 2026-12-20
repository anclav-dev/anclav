/* Unit tests for the Windows thin-shell command router (`win-bridge.ts`) and
   diagnostics banner helpers (`win-engine-diagnostics.ts`), including 1:1
   lockstep verification against `apps/desktop/src/win_app/commands.rs` and
   6-locale parity. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests, t } from '../src/shared/i18n/index.ts'
import { es } from '../src/shared/i18n/es.ts'
import { ja } from '../src/shared/i18n/ja.ts'
import { ko } from '../src/shared/i18n/ko.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { zh } from '../src/shared/i18n/zh.ts'
import { esWinEngine } from '../src/shared/i18n/es/win-engine.ts'
import { jaWinEngine } from '../src/shared/i18n/ja/win-engine.ts'
import { koWinEngine } from '../src/shared/i18n/ko/win-engine.ts'
import { ruWinEngine } from '../src/shared/i18n/ru/win-engine.ts'
import { zhWinEngine } from '../src/shared/i18n/zh/win-engine.ts'
import {
  WIN_HOST_COMMANDS,
  canCreateLocalProfiles,
  canUseRemoteServers,
  routeWindowsCommand,
  type EngineProbe,
  type HostSummary,
  type KvmUnavailableReason,
  type WslReadiness,
} from '../src/shared/win-bridge.ts'
import {
  getWinEngineReadiness,
  isLocalProfilesUnavailable,
  isRemoteServersUnavailable,
  publishWinEngineReadiness,
  resetWinEngineStoreForTests,
  shouldSuppressLocalImageGate,
} from '../src/shared/win-engine-store.ts'
import {
  buildWinDiagnosticRows,
  describeWinReadiness,
  quitBody,
} from '../src/app/win-engine-diagnostics.ts'

const READY_PROBE: EngineProbe = {
  arch: 'x86_64',
  kernel: '6.6.87-microsoft-standard-WSL2',
  cpu_virt: 'intel_vmx',
  kvm: 'read_write',
  fuse_rw: true,
  interop_blocked: true,
  engine_version: '0.3.9',
}

const WIN11_HOST: HostSummary = {
  windows_build: 26100,
  host_arch: 'AMD64',
  cpu_vendor: 'Intel',
  wsl_version: '2.3.26.0',
  virtualization_firmware_enabled: true,
  hypervisor_present: true,
  virtual_machine_platform_enabled: true,
  vbs_running: false,
  wslconfig_nested_disabled: false,
}

function parseRustWinCommands(): Set<string> {
  const rustPath = resolve(import.meta.dirname, '../../apps/desktop/src/win_app/commands.rs')
  const src = readFileSync(rustPath, 'utf8')
  const match = /tauri::generate_handler!\[([\s\S]*?)\]/.exec(src)
  assert.ok(match, 'expected tauri::generate_handler![...] in win_app/commands.rs')
  return new Set(
    match[1]
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s.length > 0),
  )
}

describe('win-bridge command routing', () => {
  afterEach(() => {
    setLangForTests('en')
    resetWinEngineStoreForTests()
  })

  it('stays in exact 1:1 lockstep with apps/desktop/src/win_app/commands.rs', () => {
    const rustCmds = parseRustWinCommands()
    const tsOnly = [...WIN_HOST_COMMANDS].filter((c) => !rustCmds.has(c))
    const rustOnly = [...rustCmds].filter((c) => !WIN_HOST_COMMANDS.has(c))
    assert.deepEqual(tsOnly, [], `WIN_HOST_COMMANDS has commands missing in Rust: ${tsOnly.join(', ')}`)
    assert.deepEqual(rustOnly, [], `win_app/commands.rs has commands missing in TS: ${rustOnly.join(', ')}`)
    assert.equal(WIN_HOST_COMMANDS.size, 58)
  })

  it('passes host-local UI, Channel, clipboard, project, port, and dialog commands through unchanged', () => {
    for (const cmd of [
      'tray_fit', 'view_ws_open', 'browser_embedded_hidden', 'browser_close',
      'choose_project_folder', 'terminal_open', 'terminal_type', 'open_in_terminal',
      'ssh_command', 'browser_copy', 'clipboard_write', 'host_pressure', 'confirm_app_quit',
      'cancel_app_quit', 'panic_lock_all', 'open_forwarded_port', 'app_settings', 'add_project',
      'remove_project', 'delete_profile', 'port_open', 'port_close',
      'list_mcp_clients', 'install_mcp_client', 'uninstall_mcp_client',
      'set_ssh_config', 'list_external_apps', 'connect_external_app',
      'native_host_status', 'install_native_host', 'uninstall_native_host',
      'reveal_extension_folder', 'open_browser_extensions',
      'run_doctor', 'copy_diagnostics', 'list_host_dirs', 'choose_host_dir', 'browser_icons',
    ]) {
      assert.equal(WIN_HOST_COMMANDS.has(cmd), true)
      const routed = routeWindowsCommand(cmd, { id: 'p1' })
      assert.equal(routed.command, cmd)
      assert.deepEqual(routed.args, { id: 'p1' })
    }
  })

  it('wraps core/profile/server commands into universal daemon_call', () => {
    const routed = routeWindowsCommand('create_profile', { name: 'work' })
    assert.equal(routed.command, 'daemon_call')
    assert.deepEqual(routed.args, {
      command: 'create_profile',
      args: { name: 'work' },
      headers: [],
    })
  })

  it('forwards headers as pairs and rejects binary payloads for daemon commands', () => {
    const routed = routeWindowsCommand('list_profiles', undefined, { 'x-trace': '1' })
    assert.equal(routed.command, 'daemon_call')
    assert.deepEqual(routed.args, {
      command: 'list_profiles',
      args: {},
      headers: [['x-trace', '1']],
    })

    assert.throws(
      () => routeWindowsCommand('unknown_binary_cmd', new Uint8Array([1, 2, 3])),
      /binary payload command/,
    )
  })

  it('classifies local microVM vs remote VPS availability accurately', () => {
    const ready: WslReadiness = { state: 'ready', probe: READY_PROBE, host: WIN11_HOST }
    assert.equal(canCreateLocalProfiles(ready), true)
    assert.equal(canUseRemoteServers(ready), true)

    const readyNoFuse: WslReadiness = {
      state: 'ready',
      probe: { ...READY_PROBE, fuse_rw: false },
      host: WIN11_HOST,
    }
    assert.equal(canCreateLocalProfiles(readyNoFuse), true)
    assert.equal(canUseRemoteServers(readyNoFuse), true)

    const win10: WslReadiness = {
      state: 'remote_only',
      probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none' },
      cause: { reason: 'windows_too_old', build: 19045 },
    }
    assert.equal(canCreateLocalProfiles(win10), false)
    assert.equal(canUseRemoteServers(win10), true)

    const blockedStates: WslReadiness[] = [
      { state: 'checking' },
      { state: 'locked' },
      { state: 'insecure_interop', probe: { ...READY_PROBE, interop_blocked: false } },
      { state: 'reboot_required', reason: 'virtual_machine_platform_pending_reboot' },
      { state: 'wsl_update_required', current_version: '0.65.0' },
      { state: 'engine_not_imported' },
      { state: 'wsl_not_installed' },
      { state: 'engine_error', stage: 'import', detail: 'disk full', host: null },
      { state: 'not_applicable' },
    ]
    for (const s of blockedStates) {
      assert.equal(canCreateLocalProfiles(s), false, s.state)
      assert.equal(canUseRemoteServers(s), false, s.state)
    }

    // Reactive store tracks published readiness and stays inactive off Windows.
    assert.equal(getWinEngineReadiness(), null)
    publishWinEngineReadiness(win10)
    assert.deepEqual(getWinEngineReadiness(), win10)
    assert.equal(isLocalProfilesUnavailable(win10), false)
    assert.equal(isRemoteServersUnavailable(win10, false), false)
    assert.equal(isRemoteServersUnavailable({ state: 'locked' }, false), false)
    assert.equal(shouldSuppressLocalImageGate(null, false), false)
    assert.equal(shouldSuppressLocalImageGate(win10, false), false)

    // On Windows: null/checking suppress ImageGate without locking NewProfileDialog to 'server'.
    for (const s of [null, { state: 'checking' }, ready, { state: 'not_applicable' }] as const) {
      assert.equal(isLocalProfilesUnavailable(s, true), false)
      assert.equal(isRemoteServersUnavailable(s, true), false)
    }
    assert.equal(shouldSuppressLocalImageGate(null, true), true)
    assert.equal(shouldSuppressLocalImageGate({ state: 'checking' }, true), true)
    assert.equal(shouldSuppressLocalImageGate(ready, true), false)
    assert.equal(shouldSuppressLocalImageGate({ state: 'not_applicable' }, true), false)

    // Genuine remote_only disables local profiles while keeping remote servers available.
    assert.equal(isLocalProfilesUnavailable(win10, true), true)
    assert.equal(isRemoteServersUnavailable(win10, true), false)
    assert.equal(shouldSuppressLocalImageGate(win10, true), true)
    for (const s of blockedStates.filter((x) => x.state !== 'checking' && x.state !== 'not_applicable')) {
      assert.equal(isLocalProfilesUnavailable(s, true), true, s.state)
      assert.equal(isRemoteServersUnavailable(s, true), true, s.state)
      assert.equal(shouldSuppressLocalImageGate(s, true), true, s.state)
    }
  })

  it('describes every Windows readiness state and KVM cause with actionable fix commands', () => {
    assert.equal(describeWinReadiness({ state: 'checking' }), null)
    assert.equal(describeWinReadiness({ state: 'not_applicable' }), null)
    assert.equal(describeWinReadiness({ state: 'ready', probe: READY_PROBE, host: WIN11_HOST }), null)

    const noFuse = describeWinReadiness({
      state: 'ready',
      probe: { ...READY_PROBE, fuse_rw: false },
      host: WIN11_HOST,
    })
    assert.equal(noFuse?.fixCommand, 'wsl --update')
    assert.equal(noFuse?.variant, 'warning')

    const notInstalled = describeWinReadiness({ state: 'wsl_not_installed' })
    assert.equal(notInstalled?.fixCommand, 'wsl --install --no-distribution')
    assert.match(notInstalled?.description ?? '', /PowerShell \(Administrator\)/)

    const rebootHypervisor = describeWinReadiness({ state: 'reboot_required', reason: 'hypervisor_not_running' })
    assert.equal(rebootHypervisor?.fixCommand, 'bcdedit /set hypervisorlaunchtype auto')
    assert.match(rebootHypervisor?.description ?? '', /PowerShell \(Administrator\)/)

    const rebootBios = describeWinReadiness({ state: 'reboot_required', reason: 'bios_virtualization_disabled' })
    assert.match(rebootBios?.title ?? '', /BIOS/)
    assert.equal(rebootBios?.fixCommand, undefined, 'bcdedit must not be suggested for BIOS firmware toggle')

    const engineErr = describeWinReadiness({
      state: 'engine_error',
      stage: 'daemon_start',
      detail: 'socket closed unexpectedly',
      host: null,
    })
    assert.equal(engineErr?.variant, 'error')
    assert.equal(engineErr?.canRetry, true)
    assert.match(engineErr?.title ?? '', /daemon_start/)
    assert.equal(engineErr?.description, 'socket closed unexpectedly')

    const engineErrFallback = describeWinReadiness({ state: 'engine_error', stage: '', detail: '' })
    assert.equal(engineErrFallback?.variant, 'error')
    assert.equal(engineErrFallback?.title, 'WSL2 engine error')
    assert.ok((engineErrFallback?.description.length ?? 0) > 0)

    const locked = describeWinReadiness({ state: 'locked' })
    assert.equal(locked?.variant, 'warning')
    assert.equal(locked?.title, 'anclav is locked')
    assert.equal(locked?.retryLabel, 'Unlock')
    assert.equal(locked?.canRetry, true)
    assert.deepEqual(describeWinReadiness({ state: 'engine_error', stage: 'locked', detail: '' }), locked)

    const disconnected = describeWinReadiness({
      state: 'engine_error',
      stage: 'daemon_disconnected',
      detail: 'raw english stderr',
    })
    assert.equal(disconnected?.variant, 'warning')
    assert.equal(disconnected?.title, 'WSL2 engine disconnected')
    assert.equal(disconnected?.retryLabel, 'Retry')
    assert.doesNotMatch(disconnected?.description ?? '', /raw english stderr/)

    const outdated = describeWinReadiness({ state: 'wsl_update_required', current_version: '0.65.0' })
    assert.equal(outdated?.fixCommand, 'wsl --update')
    assert.match(outdated?.description ?? '', /0\.65\.0/)
    const interop = describeWinReadiness({ state: 'insecure_interop', probe: { ...READY_PROBE, interop_blocked: false } })
    assert.equal(interop?.fixCommand, 'wsl --shutdown')
    assert.doesNotMatch(interop?.fixCommand ?? '', /--unregister/, 'must never place destructive --unregister in one-click fixCommand')
    assert.match(interop?.description ?? '', /\/etc\/wsl\.conf/)

    const causes: { cause: KvmUnavailableReason; fix?: string; canRetry: boolean }[] = [
      { cause: { reason: 'windows_too_old', build: 19045 }, canRetry: false },
      { cause: { reason: 'unsupported_arch', arch: 'ARM64' }, canRetry: false },
      { cause: { reason: 'bios_virtualization_disabled' }, canRetry: true },
      { cause: { reason: 'disabled_in_wsl_config' }, fix: 'notepad %USERPROFILE%\\.wslconfig', canRetry: true },
      { cause: { reason: 'amd_vbs_conflict' }, canRetry: true },
      { cause: { reason: 'permission_denied' }, fix: 'wsl --shutdown', canRetry: true },
      { cause: { reason: 'bios_or_hypervisor_unavailable', cpu_virt: 'none' }, canRetry: true },
    ]
    for (const item of causes) {
      const copy = describeWinReadiness({
        state: 'remote_only',
        probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none' },
        cause: item.cause,
      })
      assert.ok(copy, item.cause.reason)
      assert.equal(copy.fixCommand, item.fix, item.cause.reason)
      assert.equal(copy.canRetry, item.canRetry, item.cause.reason)
    }
  })

  it('builds structured diagnostic rows and translates cleanly across all 6 locales', () => {
    assert.deepEqual(buildWinDiagnosticRows({ state: 'checking' }), [])
    assert.deepEqual(buildWinDiagnosticRows({ state: 'not_applicable' }), [])

    const amdConflict: WslReadiness = {
      state: 'remote_only',
      probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none', fuse_rw: false },
      cause: { reason: 'amd_vbs_conflict' },
      host: { ...WIN11_HOST, cpu_vendor: 'AMD', vbs_running: true, wslconfig_nested_disabled: false },
    }
    const rows = buildWinDiagnosticRows(amdConflict)
    assert.equal(rows.find((r) => r.id === 'vbs')?.tone, 'attention')
    assert.equal(rows.find((r) => r.id === 'kvm')?.tone, 'attention')
    assert.equal(rows.find((r) => r.id === 'fuse')?.tone, 'attention')
    assert.equal(rows.find((r) => r.id === 'interop')?.tone, 'ok')

    // VBS running on Intel (no AMD conflict) reports 'ok', not 'off'; VBS off reports 'off'.
    const intelVbsOn = buildWinDiagnosticRows({
      state: 'ready',
      probe: READY_PROBE,
      host: { ...WIN11_HOST, vbs_running: true },
    })
    assert.equal(intelVbsOn.find((r) => r.id === 'vbs')?.tone, 'ok')
    const intelVbsOff = buildWinDiagnosticRows({
      state: 'ready',
      probe: READY_PROBE,
      host: { ...WIN11_HOST, vbs_running: false },
    })
    assert.equal(intelVbsOff.find((r) => r.id === 'vbs')?.tone, 'off')

    const engineErrRows = buildWinDiagnosticRows({
      state: 'engine_error',
      stage: 'probe',
      detail: 'timeout',
      host: null,
    })
    assert.equal(engineErrRows.find((r) => r.id === 'wsl2')?.tone, 'broken')
    assert.match(engineErrRows.find((r) => r.id === 'wsl2')?.value ?? '', /probe/)
    assert.equal(buildWinDiagnosticRows({ state: 'locked' }).find((r) => r.id === 'wsl2')?.tone, 'attention')
    assert.equal(
      buildWinDiagnosticRows({ state: 'engine_error', stage: 'daemon_disconnected', detail: '' }).find((r) => r.id === 'wsl2')?.tone,
      'attention',
    )

    // All 5 non-English win-engine catalogs share identical key sets.
    const refKeys = Object.keys(ruWinEngine).sort()
    for (const [lang, sub] of [['es', esWinEngine], ['zh', zhWinEngine], ['ja', jaWinEngine], ['ko', koWinEngine]] as const) {
      assert.deepEqual(Object.keys(sub).sort(), refKeys, `${lang} win-engine catalog keys diverged from ru`)
    }

    const catalogs = [
      ['ru', ru], ['es', es], ['zh', zh], ['ja', ja], ['ko', ko],
    ] as const
    const enTitle = describeWinReadiness(amdConflict)?.title
    const enErrTitle = describeWinReadiness({ state: 'engine_error', stage: 'import', detail: 'x' })?.title
    const enRemoteNote = t('Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.')
    const enWinQuitOne = quitBody({ runningLocal: 1, runningRemote: 0, openBrowsers: 0 }, true)
    const enWinQuitTwo = quitBody({ runningLocal: 2, runningRemote: 0, openBrowsers: 0 }, true)
    const enUnixQuitTwo = quitBody({ runningLocal: 2, runningRemote: 0, openBrowsers: 0 }, false)
    assert.match(enWinQuitOne, /WSL2/)
    assert.match(enWinQuitOne, /system tray/)
    assert.doesNotMatch(enWinQuitTwo, /keeps them running in the background/)
    assert.match(enUnixQuitTwo, /keeps them running in the background/)

    for (const [lang, catalog] of catalogs) {
      setLangForTests(lang, catalog)
      const localized = describeWinReadiness(amdConflict)
      assert.ok(localized && localized.title.length > 0 && localized.title !== enTitle, lang)
      const locErr = describeWinReadiness({ state: 'engine_error', stage: 'import', detail: 'x' })
      assert.ok(locErr && locErr.title !== enErrTitle && locErr.title.includes('import'), `${lang}: engine_error`)
      const locNote = t('Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.')
      assert.ok(locNote.length > 0 && locNote !== enRemoteNote, `${lang}: remote-only note`)
      const locWinQuitOne = quitBody({ runningLocal: 1, runningRemote: 0, openBrowsers: 0 }, true)
      const locWinQuitTwo = quitBody({ runningLocal: 2, runningRemote: 0, openBrowsers: 0 }, true)
      assert.ok(locWinQuitOne !== enWinQuitOne && locWinQuitOne.includes('1') && locWinQuitOne.includes('WSL2'), `${lang}: win quit 1`)
      assert.ok(locWinQuitTwo !== enWinQuitTwo && locWinQuitTwo.includes('2') && locWinQuitTwo.includes('WSL2'), `${lang}: win quit 2`)
      assert.notEqual(t('Stop machines & quit'), 'Stop machines & quit', `${lang}: stop & quit`)
      assert.notEqual(t('Quit anyway'), 'Quit anyway', `${lang}: quit anyway`)
      assert.notEqual(describeWinReadiness({ state: 'locked' })?.title, 'anclav is locked', `${lang}: locked`)
      assert.notEqual(
        describeWinReadiness({ state: 'engine_error', stage: 'daemon_disconnected', detail: '' })?.title,
        'WSL2 engine disconnected',
        `${lang}: daemon_disconnected`,
      )
      assert.notEqual(t('Starting WSL2 engine…'), 'Starting WSL2 engine…', `${lang}: checking`)
      assert.notEqual(t('How to fix'), 'How to fix', `${lang}: how to fix`)
      assert.notEqual(
        t('Managed automatically by Windows DPAPI (no keyfile on disk).'),
        'Managed automatically by Windows DPAPI (no keyfile on disk).',
        `${lang}: dpapi readonly`,
      )
      assert.notEqual(t('Local machines stop when anclav restarts.'), 'Local machines stop when anclav restarts.', `${lang}: restart stop`)
      const win10 = describeWinReadiness({
        state: 'remote_only',
        probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none' },
        cause: { reason: 'windows_too_old', build: 19045 },
      })
      assert.ok(win10?.description.includes('19045'), `${lang}: build placeholder`)
    }
  })
})
