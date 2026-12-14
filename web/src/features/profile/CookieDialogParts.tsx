/* Shared domain-selection checklist and browser/device fingerprint summary
   card used by `CookieImportDialog` and `CookieExportDialog`. */
import { MonitorIcon } from 'lucide-react'

import type { BrowserDeviceSnapshot, CookieDomainCount, ImportedFingerprint } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { VisibleText } from '~/shared/ui/visible-text'

import { osDisplayName, selectedCookieCount } from './cookie-dialog-model'

export function DomainChecklist({
  domains, deselected, omittedDomains = 0, includeOmitted = true, disabled,
  onToggle, onSelectAll, onSelectNone,
}: {
  domains: CookieDomainCount[]
  deselected: ReadonlySet<string>
  omittedDomains?: number
  includeOmitted?: boolean
  disabled: boolean
  onToggle: (domain: string, checked: boolean) => void
  onSelectAll: () => void
  onSelectNone: () => void
}) {
  const chosenCount = selectedCookieCount(domains, deselected)
  const chosenDomains = domains.length - deselected.size
  const allSelected = deselected.size === 0 && (omittedDomains === 0 || includeOmitted)
  const noneSelected = chosenDomains === 0 && (omittedDomains === 0 || !includeOmitted)
  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-foreground">
          {t('Domains')}
          <span className="ms-1.5 font-normal text-muted-foreground">
            {t('{selected} of {total}', { selected: chosenDomains, total: domains.length })}
            {' · '}
            {tn(chosenCount, { one: '{n} cookie', other: '{n} cookies' })}
          </span>
        </span>
        <div className="flex items-center gap-2">
          <InlineButton tone="muted" disabled={disabled || allSelected} onClick={onSelectAll}>
            {t('Select all')}
          </InlineButton>
          <InlineButton tone="muted" disabled={disabled || noneSelected} onClick={onSelectNone}>
            {t('Select none')}
          </InlineButton>
        </div>
      </div>
      <div className="max-h-48 divide-y divide-border/60 overflow-y-auto rounded-md border border-border bg-card">
        {domains.map(entry => {
          const checked = !deselected.has(entry.domain)
          return (
            <label key={entry.domain}
              className="flex cursor-pointer items-center justify-between gap-3 px-3 py-2 transition-colors hover:bg-accent/60">
              <span className="flex min-w-0 items-center gap-2.5">
                <Checkbox checked={checked} disabled={disabled}
                  onCheckedChange={next => onToggle(entry.domain, Boolean(next))} />
                <span className="truncate font-mono text-xs text-foreground">
                  <VisibleText text={entry.domain} />
                </span>
              </span>
              <Badge size="sm" variant="quiet">{entry.count}</Badge>
            </label>
          )
        })}
      </div>
      {omittedDomains > 0 ? (
        <p className="text-2xs text-muted-foreground">
          {includeOmitted
            ? tn(omittedDomains, {
              one: '+{n} more domain included (not listed)',
              other: '+{n} more domains included (not listed)',
            })
            : tn(omittedDomains, {
              one: '+{n} more domain excluded (not listed)',
              other: '+{n} more domains excluded (not listed)',
            })}
        </p>
      ) : null}
    </div>
  )
}

type FingerprintField = { label: string; value: string; mono?: boolean }

function snapshotFields(snapshot: BrowserDeviceSnapshot): FingerprintField[] {
  const fields: FingerprintField[] = [
    { label: t('System'), value: osDisplayName(snapshot.os) },
    { label: t('Screen'), value: `${snapshot.screen[0]} × ${snapshot.screen[1]}` },
    { label: t('Available screen'), value: `${snapshot.availScreen[0]} × ${snapshot.availScreen[1]}` },
    { label: t('Time zone'), value: snapshot.timezone },
    { label: t('Language'), value: snapshot.languages.length > 0 ? snapshot.languages.join(', ') : snapshot.locale },
    { label: t('Cores'), value: String(snapshot.cores) },
    { label: t('Device'), value: `${snapshot.hostname} (${snapshot.arch})`, mono: true },
  ]
  if (snapshot.webglRenderer) {
    fields.push({
      label: t('Graphics (WebGL)'),
      value: snapshot.webglVendor ? `${snapshot.webglVendor} · ${snapshot.webglRenderer}` : snapshot.webglRenderer,
    })
  }
  if (snapshot.exitCountry) {
    fields.push({ label: t('Exit country'), value: snapshot.exitCountry })
  }
  return fields
}

function importedFields(fp: ImportedFingerprint): FingerprintField[] {
  const fields: FingerprintField[] = []
  if (fp.os) fields.push({ label: t('System'), value: osDisplayName(fp.os) })
  if (fp.screen) fields.push({ label: t('Screen'), value: `${fp.screen[0]} × ${fp.screen[1]}` })
  if (fp.timezone) fields.push({ label: t('Time zone'), value: fp.timezone })
  if (fp.locale) fields.push({ label: t('Language'), value: fp.locale })
  if (fp.cores !== null) fields.push({ label: t('Cores'), value: String(fp.cores) })
  if (fp.webglRenderer) {
    fields.push({
      label: t('Graphics (WebGL)'),
      value: fp.webglVendor ? `${fp.webglVendor} · ${fp.webglRenderer}` : fp.webglRenderer,
    })
  }
  if (fp.exitCountry) fields.push({ label: t('Exit country'), value: fp.exitCountry })
  return fields
}

export function FingerprintSummaryCard({ snapshot, imported }: {
  snapshot?: BrowserDeviceSnapshot
  imported?: ImportedFingerprint
}) {
  const fields = snapshot ? snapshotFields(snapshot) : imported ? importedFields(imported) : []
  const userAgent = snapshot ? snapshot.userAgent : imported?.userAgent ?? null
  return (
    <div className="space-y-2 rounded-md border border-border/60 bg-field p-3">
      <div className="flex items-center gap-1.5 text-xs font-medium text-foreground">
        <MonitorIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
        <span>{t('Browser & device fingerprint')}</span>
      </div>
      <div className="grid grid-cols-2 gap-x-4 gap-y-1.5 text-xs">
        {fields.map(field => (
          <div key={field.label} className="min-w-0">
            <div className="text-2xs text-muted-foreground">{field.label}</div>
            <div className={field.mono ? 'truncate font-mono text-foreground' : 'truncate text-foreground'}>
              <VisibleText text={field.value} />
            </div>
          </div>
        ))}
      </div>
      {userAgent ? (
        <div className="min-w-0 border-t border-border/60 pt-1.5">
          <div className="text-2xs text-muted-foreground">{t('User-Agent')}</div>
          <div className="truncate font-mono text-2xs text-muted-foreground">
            <VisibleText text={userAgent} />
          </div>
        </div>
      ) : null}
    </div>
  )
}
