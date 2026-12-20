/* Pure form state and key-selection helpers shared by `EditServerDialog` and
   `AddServerDialog`'s post-add inline edit mode. */
import type { ServerKeyUpdate, ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { storeName } from '~/shared/secret-store-words'
import type { SelectOption } from '~/shared/ui/option-select'

export const KEEP_KEY = '\u0000keep'
export const GENERATE_KEY = '\u0000generate'

export type EditServerForm = {
  name: string
  host: string
  port: string
  user: string
  key: string
}

export function editFormFromServer(server: ServerView): EditServerForm {
  return {
    name: server.name,
    host: server.host,
    port: String(server.port),
    user: server.user,
    key: KEEP_KEY,
  }
}

export function editKeyOptions(keys: readonly string[]): SelectOption<string>[] {
  const isWin = desktopPlatform() === 'windows'
  return [
    { value: KEEP_KEY, label: t('Keep current key') },
    ...keys.map(k => ({ value: k, label: isWin ? `%USERPROFILE%\\.ssh\\${k}` : `~/.ssh/${k}` })),
    { value: GENERATE_KEY, label: t('New key in {store}', { store: storeName('keychain') }) },
  ]
}

export function toServerKeyUpdate(key: string): ServerKeyUpdate {
  if (key === KEEP_KEY) return { kind: 'keep' }
  if (key === GENERATE_KEY) return { kind: 'generate' }
  return { kind: 'own', name: key }
}

export function isValidServerPort(raw: string): boolean {
  const n = Number(raw.trim())
  return Number.isInteger(n) && n >= 1 && n <= 65535
}
