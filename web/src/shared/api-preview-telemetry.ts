/* Opt-in telemetry & redacted error-report fallback for browser preview
   (`api-preview-settings.ts`). Never used by the app with its core. */
import type { CoreApi, ErrorReportPreview, TelemetryView } from './api-types'

const PREVIEW_TELEMETRY_ENDPOINT = 'https://telemetry.anclav.sh/v1/ping'
const PREVIEW_ERROR_ENDPOINT = 'https://telemetry.anclav.sh/v1/error-report'

type TelemetryApiKeys =
  | 'telemetryState'
  | 'setTelemetry'
  | 'resetTelemetryId'
  | 'buildErrorReport'
  | 'sendErrorReport'

function isPreviewPromptForced(): boolean {
  if (typeof window === 'undefined' || '__TAURI_INTERNALS__' in window) return false
  return new URLSearchParams(window.location.search).get('telemetryPrompt') === '1'
}

function nextUuid(seq: number): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  const suffix = String(seq).padStart(12, '0')
  return `00000000-0000-4000-8000-${suffix}`
}

function buildPreviewJson(
  version: string,
  installId: string | null,
  firstRunError: string | null = null,
): string {
  return JSON.stringify({
    schema_version: 1,
    event: 'heartbeat',
    install_id: installId ?? '<generated-on-opt-in>',
    app_version: version,
    os: 'macos',
    arch: 'aarch64',
    locale: 'en',
    profile_count: 4,
    location_types: ['direct', 'local'],
    installed_harnesses: ['claude-code', 'codex'],
    browser_enabled_count: 2,
    session_minutes_bucket: '<5m',
    exit_modes: ['system', 'tor', 'wireguard'],
    install_channel: 'dmg',
    feature_flags: ['anclav_mcp', 'encrypted_profile', 'has_synced_project', 'host_tools_mcp'],
    connected_editors: ['cursor', 'orca'],
    onboarding_milestones: ['image_ready', 'profile_created', 'vm_booted_ok'],
    ...(firstRunError ? { first_run_error: firstRunError } : {}),
  }, null, 2)
}

function redactPreviewText(text: string): string {
  return text
    .replace(/(?:\/Users|\/home)\/[^\s/:"']+/g, '/<user>')
    .replace(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, '<ip>')
    .replace(/\b(?:sk-[A-Za-z0-9_-]{8,}|ghp_[A-Za-z0-9]{8,}|Bearer\s+[A-Za-z0-9._-]{8,})\b/g, '<redacted>')
}

export function previewTelemetryApi(
  later: <T>(value: T) => Promise<T>,
  version: string,
): Pick<CoreApi, TelemetryApiKeys> {
  let seq = 1
  let enabled = false
  let asked = !isPreviewPromptForced()
  let installId: string | null = null

  const snapshot = (): TelemetryView => ({
    enabled,
    asked,
    envDisabled: false,
    installId,
    endpoint: PREVIEW_TELEMETRY_ENDPOINT,
    previewJson: buildPreviewJson(version, installId),
  })

  return {
    telemetryState: () => later(snapshot()),
    setTelemetry(nextEnabled, nextAsked) {
      enabled = nextEnabled
      asked = nextAsked
      installId = nextEnabled ? (installId ?? nextUuid(seq++)) : null
      return later(snapshot())
    },
    resetTelemetryId() {
      if (enabled) installId = nextUuid(seq++)
      return later(snapshot())
    },
    buildErrorReport(code, message, detail) {
      const payload = {
        schema_version: 1,
        event: 'error_report',
        app_version: version,
        os: 'macos',
        arch: 'aarch64',
        ...(code ? { error_code: redactPreviewText(code) } : {}),
        message: redactPreviewText(message),
        ...(detail ? { detail: redactPreviewText(detail) } : {}),
      }
      const preview: ErrorReportPreview = {
        endpoint: PREVIEW_ERROR_ENDPOINT,
        json: JSON.stringify(payload, null, 2),
      }
      return later(preview)
    },
    sendErrorReport: () => later(undefined),
  }
}
