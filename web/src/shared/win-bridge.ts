/* Windows thin-shell command router (`anclav-desktop.exe` <-> WSL2 `anclav-daemon`).
   `WIN_HOST_COMMANDS` MUST stay in exact 1:1 lockstep with `apps/desktop/src/win_app/commands.rs`:
   only commands registered on the Windows host execute locally; every other command
   forwards cleanly to `anclav-daemon --stdio` via `daemon_call`. */
import { isTauri } from '@tauri-apps/api/core'

export type CpuVirt = 'intel_vmx' | 'amd_svm' | 'none'
export type KvmStatus = 'read_write' | 'permission_denied' | 'missing'

export interface EngineProbe {
  arch: string
  kernel: string
  cpu_virt: CpuVirt
  kvm: KvmStatus
  fuse_rw: boolean
  interop_blocked: boolean
  engine_version: string
  bundle_sha256?: string
}

export interface HostSummary {
  windows_build: number
  host_arch: string
  cpu_vendor?: string
  wsl_version?: string
  virtualization_firmware_enabled?: boolean
  hypervisor_present?: boolean
  virtual_machine_platform_enabled?: boolean
  vbs_running?: boolean
  wslconfig_nested_disabled?: boolean
}

export type KvmUnavailableReason =
  | { reason: 'windows_too_old'; build: number }
  | { reason: 'unsupported_arch'; arch: string }
  | { reason: 'bios_virtualization_disabled' }
  | { reason: 'disabled_in_wsl_config' }
  | { reason: 'amd_vbs_conflict' }
  | { reason: 'permission_denied' }
  | { reason: 'bios_or_hypervisor_unavailable'; cpu_virt: CpuVirt }

export type WslReadiness =
  | { state: 'checking' }
  | { state: 'ready'; probe: EngineProbe; host?: HostSummary }
  | { state: 'remote_only'; probe: EngineProbe; cause: KvmUnavailableReason; host?: HostSummary }
  | { state: 'locked'; host?: HostSummary }
  | { state: 'insecure_interop'; probe: EngineProbe; host?: HostSummary }
  | { state: 'reboot_required'; reason: string; host?: HostSummary }
  | { state: 'wsl_update_required'; current_version?: string; host?: HostSummary }
  | { state: 'engine_not_imported'; host?: HostSummary }
  | { state: 'wsl_not_installed'; host?: HostSummary }
  | { state: 'engine_error'; stage: string; detail: string; host?: HostSummary | null }
  | { state: 'not_applicable' }

/** Exact set of commands registered natively in `apps/desktop/src/win_app/commands.rs`. */
export const WIN_HOST_COMMANDS: ReadonlySet<string> = new Set([
  'daemon_call',
  'win_engine_status',
  'win_engine_setup',
  'log_error',
  'host_pressure',
  'confirm_app_quit',
  'cancel_app_quit',
  'app_settings',
  'set_launch_at_login',
  'view_ws_open',
  'browser_embedded_hidden',
  'browser_close',
  'terminal_open',
  'terminal_write',
  'terminal_drawn',
  'terminal_resize',
  'terminal_close',
  'terminal_type',
  'terminal_greeting',
  'terminal_fonts',
  'open_in_terminal',
  'ssh_command',
  'clipboard_text',
  'clipboard_write',
  'browser_paste',
  'browser_copy',
  'choose_project_folder',
  'add_project',
  'remove_project',
  'delete_profile',
  'port_open',
  'port_close',
  'open_forwarded_port',
  'open_app_release_url',
  'open_github_repo',
  'list_mcp_clients',
  'install_mcp_client',
  'uninstall_mcp_client',
  'set_ssh_config',
  'list_external_apps',
  'connect_external_app',
  'native_host_status',
  'install_native_host',
  'uninstall_native_host',
  'reveal_extension_folder',
  'open_browser_extensions',
  'browser_icons',
  'run_doctor',
  'copy_diagnostics',
  'list_host_dirs',
  'choose_host_dir',
  'panic_lock_all',
  'tray_open_main',
  'tray_open_settings',
  'tray_open_profile',
  'tray_quit',
  'tray_fit',
  'tray_close',
])

export interface RoutedInvoke {
  command: string
  args: Record<string, unknown> | Uint8Array | undefined
  headers?: Record<string, string>
}

/** Detects a Windows Tauri desktop WebView2 host safely (never throws in Node/SSR). */
export function isWindowsDesktop(): boolean {
  if (!isTauri() || typeof navigator === 'undefined') return false
  return /Windows/i.test(navigator.userAgent)
}

/** Routes a Tauri command for the Windows thin shell.
 *  Host-local commands pass through unchanged; all other commands are wrapped
 *  into `daemon_call` for forwarding over the WSL2 stdio bridge. */
export function routeWindowsCommand(
  command: string,
  args?: Record<string, unknown> | Uint8Array,
  headers?: Record<string, string>,
): RoutedInvoke {
  if (WIN_HOST_COMMANDS.has(command)) {
    return headers ? { command, args, headers } : { command, args }
  }
  if (args instanceof Uint8Array) {
    throw new Error(`binary payload command "${command}" must be handled on the Windows host`)
  }
  return {
    command: 'daemon_call',
    args: {
      command,
      args: args ?? {},
      headers: headers ? Object.entries(headers) : [],
    },
  }
}

/** True only when the WSL2 engine is hardened and `/dev/kvm` is read/write. */
export function canCreateLocalProfiles(readiness: WslReadiness): boolean {
  return readiness.state === 'ready'
}

/** True whenever the WSL2 engine is hardened (even without `/dev/kvm`, remote VPS works). */
export function canUseRemoteServers(readiness: WslReadiness): boolean {
  return readiness.state === 'ready' || readiness.state === 'remote_only'
}
