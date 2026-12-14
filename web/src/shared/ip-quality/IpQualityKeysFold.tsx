/* Collapsed BYOK «Optional API keys» section inside the IP quality modal.
   Keys are stored strictly in encrypted `vault.enc` (`VaultId::ip_reputation`);
   the UI only ever receives boolean presence flags. */
import { useState } from 'react'
import { ChevronRightIcon, KeyRoundIcon } from 'lucide-react'

import { api, type IpQualityByokProvider, type IpQualityKeysStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { showError } from '~/shared/ui/error-toast'
import { PasswordInput } from '~/shared/ui/password-input'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

const PROVIDERS: readonly { id: IpQualityByokProvider; name: string }[] = [
  { id: 'ipqs', name: 'IPQualityScore' },
  { id: 'ipdata', name: 'ipdata.co' },
  { id: 'abuseipdb', name: 'AbuseIPDB' },
]

function KeyRow({
  provider,
  name,
  saved,
  onUpdated,
}: {
  provider: IpQualityByokProvider
  name: string
  saved: boolean
  onUpdated: (status: IpQualityKeysStatus) => void
}) {
  const [draft, setDraft] = useState('')
  const [busy, setBusy] = useState(false)

  const save = (next: string | null) => {
    setBusy(true)
    api.setIpQualityKey(provider, next)
      .then(
        status => {
          setDraft('')
          onUpdated(status)
          showToast(next ? t('API key saved in vault') : t('API key removed'), 'success')
        },
        showError,
      )
      .finally(() => setBusy(false))
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 py-2">
      <div className="flex min-w-0 items-center gap-2">
        <span className="text-xs font-medium text-foreground">{name}</span>
        {saved ? <Badge variant="success" size="sm">{t('Saved in vault')}</Badge> : null}
      </div>
      <div className="flex items-center gap-1.5">
        <PasswordInput
          aria-label={name}
          value={draft}
          placeholder={saved ? '••••••••' : t('Paste API key')}
          className="w-44"
          autoComplete="off"
          showLabel={t('Show key')}
          hideLabel={t('Hide key')}
          onChange={e => setDraft(e.currentTarget.value)}
        />
        <Button size="xs" variant="outline" disabled={busy || !draft.trim()} onClick={() => save(draft.trim())}>
          {busy ? <Spinner size="xs" /> : null}
          {t('Save')}
        </Button>
        {saved ? (
          <Button size="xs" variant="ghost" disabled={busy} onClick={() => save(null)}>
            {t('Clear')}
          </Button>
        ) : null}
      </div>
    </div>
  )
}

export function IpQualityKeysFold({
  status,
  onChange,
}: {
  status: IpQualityKeysStatus
  onChange: (next: IpQualityKeysStatus) => void
}) {
  const [open, setOpen] = useState(false)
  const configured = Number(status.ipqs) + Number(status.ipdata) + Number(status.abuseipdb)

  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger className="group/keys flex w-full items-center gap-1.5 rounded-sm py-1 text-xs font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
        <ChevronRightIcon
          aria-hidden
          className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/keys:rotate-90"
        />
        <KeyRoundIcon aria-hidden className="size-3.5 shrink-0" />
        <span>{t('Optional API keys')}</span>
        {configured > 0 ? (
          <span className="ms-auto tabular-nums text-2xs text-muted-foreground">
            {configured}/3
          </span>
        ) : null}
      </CollapsibleTrigger>
      <CollapsiblePanel>
        <div className="pt-2">
          <p className="pb-1.5 text-xs text-muted-foreground">
            {t('Keys are kept encrypted in your vault and sent only through the checked exit.')}
          </p>
          <div className="divide-y divide-border">
            {PROVIDERS.map(p => (
              <KeyRow
                key={p.id}
                provider={p.id}
                name={p.name}
                saved={status[p.id]}
                onUpdated={onChange}
              />
            ))}
          </div>
        </div>
      </CollapsiblePanel>
    </Collapsible>
  )
}
