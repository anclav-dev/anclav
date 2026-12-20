/* The secret stores in words (ADR 0021): their names, how to install their
   command line and how to sign in, and their failures. */
import type { PanicLockResult, StoreKind } from './api-types-secrets'
import { t, tn } from './i18n'
import { desktopPlatform } from './lib/platform'

export function storeName(kind: string): string {
  switch (kind) {
    case 'keychain': {
      const platform = desktopPlatform()
      if (platform === 'windows') return t('Windows DPAPI')
      return platform === 'linux' ? t('Secret Service') : t('Keychain')
    }
    case '1password': return '1Password'
    case 'bitwarden': return 'Bitwarden'
    default: return kind
  }
}

/** The command that installs a manager's command line (Anclav never runs it). */
export function installCommand(kind: StoreKind): string | null {
  if (desktopPlatform() !== 'mac') {
    if (kind === 'bitwarden') return 'npm install -g @bitwarden/cli'
    return null
  }
  if (kind === '1password') return 'brew install 1password-cli'
  if (kind === 'bitwarden') return 'brew install bitwarden-cli'
  return null
}

export function signInHint(kind: string): string {
  return kind === '1password'
    ? t('In the 1Password app turn on Settings → Developer → «Integrate with 1Password CLI».')
    : t('Sign in once in Terminal: bw login')
}

/** A secret store's failure, or null for another code. */
export function storeErrorWords(code: string, p: Record<string, string>): string | null {
  const store = storeName(p.store ?? '')
  switch (code) {
    case 'storeLocked': return t('{store} is locked: unlock it, then try again.', { store })
    case 'storePassword': return t('The master password of {store} is not right.', { store })
    case 'storeSignedOut': return `${t('{store} is not signed in.', { store })} ${signInHint(p.store ?? '')}`
    case 'storeMissing': {
      const command = installCommand((p.store ?? '') as StoreKind)
      return command
        ? t('The command line of {store} is not installed. Install it in Terminal: {command}', { store, command })
        : t('The command line of {store} is not installed.', { store })
    }
    case 'storeLate': return t('{store} did not answer in time: confirm in its app, then try again.', { store })
    case 'storeFailed': return t('{store} could not keep or read the secrets.', { store })
    case 'storeSame': return t('The secrets are kept there already, under another name.')
    case 'storePlace': return p.why === 'collection'
      ? t('A collection id is letters, digits and dashes.')
      : t('A vault or folder needs a name of up to 100 characters, not starting with «-».')
    case 'recoveryKey': return recoveryKeyErrorWords(p.why ?? '')
    default: return null
  }
}

function recoveryKeyErrorWords(why: string): string {
  switch (why) {
    case 'invalidFormat': return t('Enter a valid recovery key in ANCL-XXXXX-… format.')
    case 'invalidChecksum': return t('The recovery key has a typo (checksum mismatch). Check every character and try again.')
    case 'vaultMismatch': return t('This recovery key does not match this data directory’s Secret Store.')
    case 'unsupportedStore': return desktopPlatform() === 'mac'
      ? t('Recovery keys are only available when using macOS Keychain.')
      : t('Recovery keys are only available when using the local Secret Store.')
    default: return t('Something went wrong.')
  }
}

/** Concise toast summary after a Panic Lock All sweep, surfacing any failures. */
export function panicLockSummary(res: PanicLockResult): string {
  const machines = tn(res.stoppedMachines, { one: '{n} machine', other: '{n} machines' })
  const disks = tn(res.lockedContainers, { one: '{n} encrypted disk', other: '{n} encrypted disks' })
  const summary = t('Stopped {machines} · Locked {disks}', { machines, disks })
  if (res.errors.length === 0) return summary
  const failed = tn(res.errors.length, { one: '{n} failed', other: '{n} failed' })
  return t('{summary} · {failed}: {detail}', { summary, failed, detail: res.errors.join('; ') })
}
