/* Defense-in-depth UI URL allowlist mirroring Rust `anclav_release::validate_release_url`. */

const APP_RELEASES_URL_PREFIX = 'https://github.com/anclav-dev/anclav/releases/'
const SAFE_SEGMENT = /^[A-Za-z0-9._+-]+$/

function hasUnsafeChar(raw: string): boolean {
  for (let i = 0; i < raw.length; i++) {
    const code = raw.charCodeAt(i)
    if (code <= 0x20 || code === 0x7f || code === 0x5c) return true
  }
  return false
}

/** Returns true iff `raw` is a clean HTTPS release page URL under `anclav-dev/anclav/releases/`. */
export function isSafeAppReleaseUrl(raw: string): boolean {
  if (!raw.startsWith(APP_RELEASES_URL_PREFIX) || raw.length <= APP_RELEASES_URL_PREFIX.length) return false
  if (hasUnsafeChar(raw)) return false
  const suffix = raw.slice(APP_RELEASES_URL_PREFIX.length)
  if (suffix.includes('?') || suffix.includes('#')) return false
  const segments = suffix.split('/')
  if (segments.some(seg => seg.length === 0 || seg === '.' || seg === '..' || !SAFE_SEGMENT.test(seg))) {
    return false
  }
  try {
    const parsed = new URL(raw)
    return parsed.protocol === 'https:'
      && parsed.hostname === 'github.com'
      && parsed.port === ''
      && parsed.username === ''
      && parsed.password === ''
      && parsed.search === ''
      && parsed.hash === ''
      && parsed.pathname === `/anclav-dev/anclav/releases/${suffix}`
  } catch {
    return false
  }
}
