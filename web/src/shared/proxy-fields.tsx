/* A proxy's fields, the same wherever one is set: a profile's network exit and
   a server's route. A proxy line pasted on top (`ProxyLineRow`) is read by the
   core and fills the fields below. A saved password is never sent to the page:
   an empty field with dots says it is kept, and the eye shows only what is in
   the field. Names looked up on this computer are asked about first. */
import { useState } from 'react'
import { KeyRoundIcon, NetworkIcon, ServerIcon, UserRoundIcon } from 'lucide-react'

import type { ExitView, ProxyLineParts, ProxyNames } from '~/shared/api'
import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import type { ProxyForm, ProxyKind } from '~/shared/proxy-form'
import { ProxyLineRow } from '~/shared/proxy-line-row'

const NAMES: SelectOption<ProxyNames>[] = [
  { value: 'proxy', label: t('By the proxy') },
  { value: 'host', label: t('Through this computer') },
]

const NAMES_HINT: Record<ProxyNames, string> = {
  proxy: t('The proxy looks the sites up itself: your provider and this computer do not see where the machine goes.'),
  host: t("This computer looks the sites up: faster, but its DNS sees the site names."),
}

export function ProxyFields({ kind, value, onChange, onKind, onCommit, saved, hidePasteRow = false, onCopySavedPassword }: {
  kind: ProxyKind
  value: ProxyForm
  onChange: (next: ProxyForm) => void
  /** A pasted line named its type. */
  onKind: (kind: ProxyKind) => void
  /** Called on blur / Enter / select change so callers can auto-save immediately. */
  onCommit?: (next?: ProxyForm) => void
  /** What is kept now, for the kept password's dots. */
  saved: ExitView
  /** Hide the inline paste row when a smart quick-paste bar is shown above. */
  hidePasteRow?: boolean
  /** Copies the saved proxy password straight to the OS clipboard via Rust. */
  onCopySavedPassword?: () => Promise<void>
}) {
  const [askHost, setAskHost] = useState(false)
  // The type changes only when the pasted line names one.
  const readLine = (found: ProxyLineParts) => {
    if (found.kind) onKind(found.kind)
    const next = { ...value, endpoint: found.endpoint, user: found.user ?? '', password: found.password ?? '' }
    onChange(next)
    onCommit?.(next)
  }
  const field = (key: keyof ProxyForm) => (e: React.ChangeEvent<HTMLInputElement>) => {
    onChange({ ...value, [key]: e.currentTarget.value })
  }
  const commitOnEnter = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') onCommit?.()
  }
  const setNames = (names: ProxyNames) => {
    const next = { ...value, names }
    onChange(next)
    onCommit?.(next)
  }
  // The core keeps a saved password for the same user (`exits.rs`).
  const keepsPassword = saved.hasPassword && value.user === (saved.user ?? '')
  return (
    <>
      {hidePasteRow ? null : <ProxyLineRow onRead={readLine} />}
      <SettingsRow title={t('Address')} icon={<ServerIcon />}
        description={t('Local proxies on 127.0.0.1 (for example, ssh -D or a local proxy client) are also supported.')}
        control={<Input font="mono" aria-label={t('Address')} value={value.endpoint} placeholder="host:port"
          className="w-64" onChange={field('endpoint')} onBlur={() => onCommit?.()} onKeyDown={commitOnEnter} />} />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={<Input aria-label={t('User')} value={value.user} placeholder={t('none')} className="w-64"
          onChange={field('user')} onBlur={() => onCommit?.()} onKeyDown={commitOnEnter} />} />
      <SettingsRow title={t('Password')} icon={<KeyRoundIcon />}
        description={keepsPassword && value.password === '' ? t('Saved in the secret store') : undefined}
        control={<PasswordInput aria-label={t('Password')} value={value.password}
          placeholder={keepsPassword ? '••••••••' : t('none')} className="w-64" autoComplete="off"
          showLabel={t('Show the password')} hideLabel={t('Hide the password')}
          onCopySaved={keepsPassword ? onCopySavedPassword : undefined}
          onChange={field('password')} onBlur={() => onCommit?.()} onKeyDown={commitOnEnter} />} />
      {kind === 'socks5' ? (
        <SettingsRow title={t('Site names')} icon={<NetworkIcon />}
          description={NAMES_HINT[value.names]}
          control={<OptionSelect label={t('Site names')} className="w-48" value={value.names} options={NAMES}
            onChange={names => (names === 'host' ? setAskHost(true) : setNames(names))} />} />
      ) : null}
      <ConfirmDialog open={askHost} destructive title={t('Look the site names up on this computer?')}
        cancel={t('Keep it through the proxy')} action={t('Switch anyway')}
        onClose={() => setAskHost(false)} onConfirm={() => setNames('host')}>
        {t('Visited domains leak to your local DNS and ISP instead of staying inside the proxy exit.')}
      </ConfirmDialog>
    </>
  )
}
