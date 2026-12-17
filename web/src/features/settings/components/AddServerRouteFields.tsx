/* «Add server»'s route fields once the way is picked: the WireGuard file,
   a proxy from the person's list (or a new one added to it), or another of
   their servers to go through. */
import type { PickedWireGuardView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useProxyLibrary } from '~/shared/proxy-library'
import { ProxyPicker } from '~/shared/proxy-pick'
import { Button } from '~/shared/ui/button'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { ViaSelect } from './route-choices'
import { useViaServers } from './route-sources'

export function WireGuardRouteField({ wireguard, disabled, picking, onPick, onPaste, onClear }: {
  wireguard: PickedWireGuardView | null
  disabled: boolean
  picking: boolean
  onPick: () => void
  onPaste: (text: string) => Promise<void>
  onClear: () => void
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <span className="text-xs font-medium text-foreground">{t('WireGuard file')}</span>
      {wireguard ? (
        <div className="flex items-center gap-2 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="truncate font-mono text-xs text-foreground"><VisibleText text={wireguard.endpoint} /></span>
            <span className="truncate font-mono text-xs text-muted-foreground"><VisibleText text={wireguard.address} /></span>
          </div>
          <PasteWireGuardButton disabled={disabled} onApply={onPaste} />
          <Button type="button" size="xs" variant="outline" disabled={disabled} onClick={onPick}>
            {picking ? <Spinner /> : null}
            {t('Replace…')}
          </Button>
          <Button type="button" size="xs" variant="ghost" disabled={disabled} onClick={onClear}>
            {t('Clear')}
          </Button>
        </div>
      ) : (
        <div className="flex items-center gap-1.5">
          <PasteWireGuardButton disabled={disabled} onApply={onPaste} />
          <Button type="button" size="xs" variant="outline" disabled={disabled} onClick={onPick}>
            {picking ? <Spinner /> : null}
            {t('Choose .conf…')}
          </Button>
        </div>
      )}
      <span className="text-xs text-muted-foreground">
        {t('A WireGuard .conf file with one peer; its keys stay in anclav.')}
      </span>
    </div>
  )
}

export function ProxyRouteField({ proxyId, disabled, onProxy }: {
  proxyId: string
  disabled: boolean
  onProxy: (id: string) => void
}) {
  const library = useProxyLibrary(true)
  return (
    <SettingsField label={t('Proxy')}>
      <ProxyPicker proxies={library.proxies} value={proxyId || null} forEntryHop disabled={disabled}
        onAdded={library.add} onPick={p => onProxy(p.id)} />
    </SettingsField>
  )
}

export function ViaRouteField({ viaId, disabled, onVia }: { viaId: string; disabled: boolean; onVia: (id: string) => void }) {
  const servers = useViaServers(true, null)
  return (
    <SettingsField label={t('Through server')}>
      <ViaSelect servers={servers} value={viaId} disabled={disabled} onPick={onVia} />
    </SettingsField>
  )
}
