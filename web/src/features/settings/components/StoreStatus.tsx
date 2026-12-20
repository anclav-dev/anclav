/* What a secret store needs or how its one-time unlock works (ADR 0021):
   macOS Keychain's single master key, or a manager's CLI install / sign-in. */
import type { MasterKeyBackend, StoreRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { installCommand, signInHint } from '~/shared/secret-store-words'
import { CommandBlock } from '~/shared/ui/code'

/** Calm hint shown under the selected or target store in Settings → Secrets. */
export function StoreHint({ row, masterKeyBackend }: { row: StoreRow; masterKeyBackend?: MasterKeyBackend }) {
  if (row.kind === 'keychain') {
    const platform = desktopPlatform()
    const text = masterKeyBackend === 'keyfile'
      ? t('anclav stores a single master key in a private local key file (~/.config/anclav/keys, mode 0600). All proxy passwords, server keys, and API keys are encrypted locally with it.')
      : masterKeyBackend === 'dpapi' || platform === 'windows'
        ? t('anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.')
        : platform === 'linux'
          ? t('anclav stores a single master key in your system Secret Service (or a private local keyfile on headless sessions). All proxy passwords, server keys, and API keys are encrypted locally with it.')
          : t("macOS asks once for your password or Touch ID for a single master key in Keychain. All proxy passwords, server keys, and API keys are encrypted locally with it — you won't be asked again.")
    return (
      <span className="text-xs text-muted-foreground">
        {text}
      </span>
    )
  }
  const command = installCommand(row.kind)
  if (row.state === 'noProgram' && command) {
    return (
      <div className="flex flex-col gap-1.5 text-xs text-muted-foreground">
        <span>{t('Install it in Terminal, then press «Check»:')}</span>
        <CommandBlock command={command} />
      </div>
    )
  }
  if (row.state === 'signedOut') return <span className="text-xs text-muted-foreground">{signInHint(row.kind)}</span>
  return null
}
