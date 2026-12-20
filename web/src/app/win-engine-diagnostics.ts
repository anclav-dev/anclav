/* Pure diagnostic copy and check-row builders for Windows WSL2 / nested KVM readiness. */
import type { QuitRequestInfo } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'
import { isWindowsDesktop, type EngineProbe, type HostSummary, type KvmUnavailableReason, type WslReadiness } from '~/shared/win-bridge'

export type BannerTone = 'info' | 'warning' | 'error'

export interface WinBannerCopy {
  title: string
  description: string
  variant: BannerTone
  fixCommand?: string
  canRetry: boolean
  retryLabel: string
}

export interface WinDiagnosticRow {
  id: string
  label: string
  value: string
  tone: DotTone
}

const WIN11_MIN_BUILD = 22000

function describeKvmCause(cause: KvmUnavailableReason): WinBannerCopy {
  switch (cause.reason) {
    case 'windows_too_old':
      return {
        title: t('Remote servers only on Windows 10'),
        description: t('Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.', { build: cause.build }),
        variant: 'info',
        canRetry: false,
        retryLabel: t('Re-check'),
      }
    case 'unsupported_arch':
      return {
        title: t('Remote servers only on {arch}', { arch: cause.arch }),
        description: t('Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.'),
        variant: 'info',
        canRetry: false,
        retryLabel: t('Re-check'),
      }
    case 'bios_virtualization_disabled':
      return {
        title: t('Hardware virtualization disabled in BIOS'),
        description: t('VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.'),
        variant: 'warning',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'disabled_in_wsl_config':
      return {
        title: t('Nested virtualization disabled in .wslconfig'),
        description: t('Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.'),
        variant: 'warning',
        fixCommand: 'notepad %USERPROFILE%\\.wslconfig',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'amd_vbs_conflict':
      return {
        title: t('AMD nested KVM blocked by Core Isolation'),
        description: t('Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.'),
        variant: 'warning',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'permission_denied':
      return {
        title: t('Permission denied on /dev/kvm'),
        description: t('/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.'),
        variant: 'warning',
        fixCommand: 'wsl --shutdown',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'bios_or_hypervisor_unavailable':
      return {
        title: t('Nested KVM unavailable'),
        description: t('Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.'),
        variant: 'warning',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
  }
}

function lockedBanner(): WinBannerCopy {
  return {
    title: t('anclav is locked'),
    description: t('All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.'),
    variant: 'warning',
    canRetry: true,
    retryLabel: t('Unlock'),
  }
}

/** Returns banner copy for any Windows readiness state that needs user attention,
 *  or `null` when the host is completely healthy (ready + `/dev/fuse` rw) or non-Windows. */
export function describeWinReadiness(r: WslReadiness): WinBannerCopy | null {
  switch (r.state) {
    case 'checking':
    case 'not_applicable':
      return null
    case 'locked':
      return lockedBanner()
    case 'ready':
      if (r.probe.fuse_rw) return null
      return {
        title: t('FUSE device unavailable in WSL2'),
        description: t('Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.'),
        variant: 'warning',
        fixCommand: 'wsl --update',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'wsl_not_installed':
      return {
        title: t('WSL2 is not installed'),
        description: t('WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.'),
        variant: 'warning',
        fixCommand: 'wsl --install --no-distribution',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'reboot_required':
      if (r.reason === 'bios_virtualization_disabled') {
        return {
          title: t('Restart and enable virtualization in BIOS'),
          description: t('The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.'),
          variant: 'warning',
          canRetry: true,
          retryLabel: t('Re-check'),
        }
      }
      return {
        title: t('Restart Windows to finish WSL2 setup'),
        description: t('Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.'),
        variant: 'warning',
        fixCommand: 'bcdedit /set hypervisorlaunchtype auto',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'wsl_update_required':
      return {
        title: t('WSL2 update required'),
        description: r.current_version
          ? t('Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.', { version: r.current_version })
          : t('Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.'),
        variant: 'warning',
        fixCommand: 'wsl --update',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'engine_not_imported':
      return {
        title: t('Local WSL2 engine not initialized'),
        description: t('The local WSL2 engine is not initialized yet. Click Retry setup to import it.'),
        variant: 'info',
        canRetry: true,
        retryLabel: t('Retry setup'),
      }
    case 'engine_error':
      if (r.stage === 'locked') return lockedBanner()
      if (r.stage === 'daemon_disconnected') {
        return {
          title: t('WSL2 engine disconnected'),
          description: t('Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.'),
          variant: 'warning',
          canRetry: true,
          retryLabel: t('Retry'),
        }
      }
      return {
        title: r.stage
          ? t('WSL2 engine failed ({stage})', { stage: r.stage })
          : t('WSL2 engine error'),
        description: r.detail || t('Could not start the local WSL2 engine. Click Retry setup to try again.'),
        variant: 'error',
        canRetry: true,
        retryLabel: t('Retry setup'),
      }
    case 'insecure_interop':
      return {
        title: t('WSL2 Windows interop must be blocked'),
        description: t('WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.'),
        variant: 'error',
        fixCommand: 'wsl --shutdown',
        canRetry: true,
        retryLabel: t('Re-check'),
      }
    case 'remote_only':
      return describeKvmCause(r.cause)
  }
}

function pushHostRows(rows: WinDiagnosticRow[], host: HostSummary, r: WslReadiness): void {
  const arch = host.host_arch || 'x64'
  const archOk = !host.host_arch || /^(amd64|x86_64)$/i.test(host.host_arch)
  const buildOk = host.windows_build === 0 || host.windows_build >= WIN11_MIN_BUILD
  rows.push({
    id: 'windows',
    label: t('Windows OS'),
    value: host.windows_build > 0
      ? `${t('Build {build}', { build: host.windows_build })} · ${arch}`
      : arch,
    tone: archOk && buildOk ? 'ok' : 'attention',
  })
  if (host.hypervisor_present !== undefined) {
    rows.push({
      id: 'hypervisor',
      label: t('Windows hypervisor'),
      value: host.hypervisor_present ? t('Active') : t('Not running'),
      tone: host.hypervisor_present ? 'ok' : 'broken',
    })
  }
  if (host.virtualization_firmware_enabled === false && host.hypervisor_present !== true) {
    rows.push({
      id: 'bios_virt',
      label: t('BIOS virtualization'),
      value: t('Disabled (VT-x / AMD-V)'),
      tone: 'broken',
    })
  }
  if (host.vbs_running !== undefined) {
    const amdConflict = r.state === 'remote_only' && r.cause.reason === 'amd_vbs_conflict'
    rows.push({
      id: 'vbs',
      label: t('Core Isolation (VBS)'),
      value: host.vbs_running ? t('Active') : t('Off'),
      tone: host.vbs_running ? (amdConflict ? 'attention' : 'ok') : 'off',
    })
  }
  if (host.wslconfig_nested_disabled) {
    rows.push({
      id: 'wslconfig',
      label: '.wslconfig',
      value: 'nestedVirtualization=false',
      tone: 'broken',
    })
  }
}

function pushProbeRows(rows: WinDiagnosticRow[], probe: EngineProbe, host?: HostSummary): void {
  const cpuLabel = probe.cpu_virt === 'intel_vmx'
    ? 'Intel (vmx)'
    : probe.cpu_virt === 'amd_svm'
      ? 'AMD (svm)'
      : host?.cpu_vendor
        ? `${host.cpu_vendor} · ${t('None')}`
        : t('None')
  rows.push({
    id: 'kernel',
    label: t('WSL2 kernel'),
    value: host?.wsl_version ? `${host.wsl_version} · ${probe.kernel}` : probe.kernel,
    tone: 'ok',
  })
  rows.push({
    id: 'cpu_virt',
    label: t('Nested CPU virt'),
    value: cpuLabel,
    tone: probe.cpu_virt === 'none' && probe.kvm !== 'read_write' ? 'attention' : 'ok',
  })
  rows.push({
    id: 'kvm',
    label: '/dev/kvm',
    value: probe.kvm === 'read_write'
      ? t('Read/write')
      : probe.kvm === 'permission_denied'
        ? t('Permission denied')
        : t('Unavailable'),
    tone: probe.kvm === 'read_write' ? 'ok' : probe.kvm === 'permission_denied' ? 'broken' : 'attention',
  })
  rows.push({
    id: 'fuse',
    label: '/dev/fuse',
    value: probe.fuse_rw ? t('Read/write') : t('Missing'),
    tone: probe.fuse_rw ? 'ok' : 'attention',
  })
  rows.push({
    id: 'interop',
    label: t('Windows interop'),
    value: probe.interop_blocked ? t('Blocked') : t('Exposed'),
    tone: probe.interop_blocked ? 'ok' : 'broken',
  })
}

/** Builds structured diagnostic rows for the expandable System check details drawer. */
export function buildWinDiagnosticRows(r: WslReadiness): WinDiagnosticRow[] {
  if (r.state === 'not_applicable' || r.state === 'checking') return []
  const rows: WinDiagnosticRow[] = []
  if (r.host) pushHostRows(rows, r.host, r)
  if (r.state === 'ready' || r.state === 'remote_only' || r.state === 'insecure_interop') {
    pushProbeRows(rows, r.probe, r.host)
  } else {
    const isSoftWarning = r.state === 'engine_not_imported'
      || r.state === 'locked'
      || (r.state === 'engine_error' && (r.stage === 'locked' || r.stage === 'daemon_disconnected'))
    const wslValue = r.state === 'locked'
      ? t('Locked')
      : r.state === 'wsl_not_installed'
        ? t('Not installed')
        : r.state === 'wsl_update_required'
          ? (r.current_version ?? t('Update required'))
          : r.state === 'reboot_required'
            ? t('Restart required')
            : r.state === 'engine_error'
              ? (r.stage === 'locked'
                ? t('Locked')
                : r.stage === 'daemon_disconnected'
                  ? t('Disconnected')
                  : r.stage
                    ? t('Error ({stage})', { stage: r.stage })
                    : t('Error'))
              : t('Not imported')
    rows.push({
      id: 'wsl2',
      label: 'WSL2',
      value: wslValue,
      tone: isSoftWarning ? 'attention' : 'broken',
    })
  }
  return rows
}

/** Builds platform-accurate quit confirmation copy (WSL2 stops idle local VMs on Windows exit). */
export function quitBody(info: QuitRequestInfo, onWindows = isWindowsDesktop()): string {
  if (info.runningLocal > 0) {
    if (onWindows) {
      return tn(info.runningLocal, {
        one: '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.',
        other: '{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.',
      })
    }
    return tn(info.runningLocal, {
      one: '{n} local machine is running. Leaving anclav keeps it running in the background, or you can stop it now. Open terminals and browser views will close.',
      other: '{n} local machines are running. Leaving anclav keeps them running in the background, or you can stop them now. Open terminals and browser views will close.',
    })
  }
  if (info.runningRemote > 0) {
    return t('Open terminals and browser views will close. Remote machines stay running on their servers.')
  }
  return t('Open terminals and browser views will close.')
}

/** Skips intercepting Ctrl+Q inside xterm terminals (XON) or editable text fields. */
export function shouldIgnoreQuitShortcut(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.isContentEditable) return true
  if (target.tagName === 'TEXTAREA' || target.tagName === 'INPUT') return true
  return target.closest('.xterm, textarea.xterm-helper-textarea, [contenteditable="true"], [contenteditable=""]') !== null
}
