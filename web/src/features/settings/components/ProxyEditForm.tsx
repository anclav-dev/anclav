/* Inline editor fold for a saved proxy row in Settings → Proxies. */
import { useState } from 'react'
import { GlobeIcon, KeyRoundIcon, NetworkIcon, ServerIcon, TagIcon, UserRoundIcon } from 'lucide-react'

import { api, type ProxyKind, type ProxyNames, type SavedProxyView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsFooter, SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

const KINDS: SelectOption<ProxyKind>[] = [
  { value: 'socks5', label: 'SOCKS5' },
  { value: 'http', label: 'HTTP' },
]

const NAMES: SelectOption<ProxyNames>[] = [
  { value: 'proxy', label: t('By the proxy') },
  { value: 'host', label: t('Through this computer') },
]

export function ProxyEditForm({ proxy, onSaved }: {
  proxy: SavedProxyView
  onSaved: (next: SavedProxyView) => void
}) {
  const [name, setName] = useState(proxy.name ?? '')
  const [kind, setKind] = useState<ProxyKind>(proxy.kind)
  const [endpoint, setEndpoint] = useState(proxy.endpoint)
  const [user, setUser] = useState(proxy.user ?? '')
  const [password, setPassword] = useState('')
  const [names, setNames] = useState<ProxyNames>(proxy.names)
  const [askHost, setAskHost] = useState(false)
  const [busy, setBusy] = useState(false)
  const keepsPassword = proxy.hasPassword && user === proxy.user && kind === proxy.kind
    && endpoint.trim().toLowerCase() === proxy.endpoint.toLowerCase()
  const needsPassword = Boolean(user && !keepsPassword && !password)

  const save = () => {
    setBusy(true)
    api.saveProxy({ id: proxy.id, name, kind, endpoint, user, password: password || undefined, names })
      .then(updated => { setPassword(''); showToast(proxy.profileCount ? t('Proxy saved. Restart running VMs to apply changes.') : t('Proxy saved'), 'success'); onSaved(updated) }, showError)
      .finally(() => setBusy(false))
  }

  return (
    <SettingsGroup variant="fold">
      <SettingsRow title={t('Name')} icon={<TagIcon />}
        control={<Input aria-label={t('Name')} value={name} placeholder={t('Optional label')} className="w-64"
          onChange={e => setName(e.currentTarget.value)} />} />
      <SettingsRow title={t('Type')} icon={<GlobeIcon />}
        control={<OptionSelect label={t('Type')} value={kind} options={KINDS} className="w-48" onChange={setKind} />} />
      <SettingsRow title={t('Address')} icon={<ServerIcon />}
        control={<Input font="mono" aria-label={t('Address')} value={endpoint} placeholder="host:port" className="w-64"
          onChange={e => setEndpoint(e.currentTarget.value)} />} />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={<Input aria-label={t('User')} value={user} placeholder={t('none')} className="w-64"
          onChange={e => setUser(e.currentTarget.value)} />} />
      <SettingsRow title={t('Password')} icon={<KeyRoundIcon />}
        description={needsPassword ? t('Enter the password for this proxy')
            : keepsPassword && password === '' ? t('Saved in the secret store') : undefined}
        control={<PasswordInput aria-label={t('Password')} value={password}
          placeholder={keepsPassword ? '••••••••' : t('none')} className="w-64" autoComplete="off"
          showLabel={t('Show the password')} hideLabel={t('Hide the password')}
          onCopySaved={keepsPassword ? () => api.copyProxyPassword({ kind: 'savedProxy', proxyId: proxy.id }) : undefined}
          onChange={e => setPassword(e.currentTarget.value)} />} />
      {kind === 'socks5' ? (
        <SettingsRow title={t('Site names')} icon={<NetworkIcon />}
          control={<OptionSelect label={t('Site names')} value={names} options={NAMES} className="w-48"
            onChange={v => (v === 'host' ? setAskHost(true) : setNames(v))} />} />
      ) : null}
      <SettingsFooter>
        <Button size="xs" variant="outline" className="ms-auto" disabled={busy || !endpoint.trim() || needsPassword} onClick={save}>
          {busy ? <Spinner /> : null}
          {t('Save')}
        </Button>
      </SettingsFooter>
      <ConfirmDialog open={askHost} destructive title={t('Look the site names up on this computer?')}
        cancel={t('Keep it through the proxy')} action={t('Switch anyway')}
        onClose={() => setAskHost(false)} onConfirm={() => setNames('host')}>
        {t('Visited domains leak to your local DNS and ISP instead of staying inside the proxy exit.')}
      </ConfirmDialog>
    </SettingsGroup>
  )
}
