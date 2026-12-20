/* On-demand Carbon modal for checking exit or saved-proxy IP reputation across
   multiple independent JSON providers, routed fail-closed through the chosen exit. */
import { useCallback, useEffect, useState } from 'react'
import {
  ChevronRightIcon, ExternalLinkIcon, RadarIcon, RefreshCwIcon,
  ShieldAlertIcon, TriangleAlertIcon,
} from 'lucide-react'

import {
  api, errorMessage, type ExitKind, type IpQualityKeysStatus, type IpQualityProviderObservation,
  type IpQualityReport,
} from '~/shared/api'
import { Flag } from '~/shared/ui/flag'
import { showInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { readStored, STORAGE_KEYS, writeStored } from '~/shared/storage'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Dot } from '~/shared/ui/dot'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { IpQualityKeysFold } from './IpQualityKeysFold'
import {
  activeFlagLabels, ipqsLookupUrl, networkTypeLabel, providerDisplayName,
  providerStatusLabel, providerStatusTone, scamalyticsLookupUrl, verdictLabel, verdictTone,
} from './ip-quality-words'

export type IpQualityTarget =
  | { kind: 'profile'; profileId: string; label: string; exitKind: ExitKind; browserReady: boolean }
  | { kind: 'savedProxy'; proxyId: string; label: string }

const EMPTY_KEYS: IpQualityKeysStatus = { ipqs: false, ipdata: false, abuseipdb: false }

function ProviderRow({ item }: { item: IpQualityProviderObservation }) {
  const geo = [item.country, item.timezone].filter(Boolean).join(' · ')
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 py-2 text-xs">
      <div className="flex min-w-0 items-center gap-2">
        <Dot tone={providerStatusTone(item.status)} aria-label={providerStatusLabel(item.status)} />
        <span className="font-medium text-foreground">{providerDisplayName(item.provider)}</span>
        <span className="text-muted-foreground">{providerStatusLabel(item.status)}</span>
      </div>
      <div className="flex min-w-0 items-center gap-2.5 text-muted-foreground">
        {item.riskScore !== undefined ? (
          <span className="font-mono tabular-nums text-foreground">{item.riskScore}/100</span>
        ) : null}
        {geo ? (
          <span className="truncate font-mono text-2xs"><VisibleText text={geo} /></span>
        ) : null}
        {item.error ? (
          <span className="truncate text-2xs text-destructive-foreground"><VisibleText text={item.error} /></span>
        ) : null}
      </div>
    </div>
  )
}

function ConsistencyLine({ report }: { report: IpQualityReport }) {
  const { countryMismatch, timezoneMismatch, countries, timezones } = report.consistency
  if (!countryMismatch && !timezoneMismatch) {
    return (
      <div className="flex items-center gap-2 text-xs text-muted-foreground">
        <Dot tone="ok" className="shrink-0" />
        <span>{t('Country and timezone match across providers.')}</span>
      </div>
    )
  }
  const parts: string[] = []
  if (countryMismatch) parts.push(t('Countries: {list}', { list: countries.join(' / ') }))
  if (timezoneMismatch) parts.push(t('Timezones: {list}', { list: timezones.join(' / ') }))
  return (
    <div className="flex items-start gap-2 text-xs text-warning-foreground">
      <TriangleAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0" />
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="font-medium">{t('Database geo mismatch (possible broadcast IP)')}</span>
        <span className="font-mono text-2xs text-muted-foreground">
          <VisibleText text={parts.join(' · ')} />
        </span>
      </div>
    </div>
  )
}

function ReportBody({
  report,
  browserProfileId,
  onOpenBrowser,
}: {
  report: IpQualityReport
  browserProfileId: string | null
  onOpenBrowser: (profileId: string, url: string) => void
}) {
  const [providersOpen, setProvidersOpen] = useState(false)
  const flags = activeFlagLabels(report.flags)
  const locationText = [report.country, report.timezone].filter(Boolean).join(' · ')
  const asnOrg = [report.asn, report.org].filter(Boolean).join(' ')
  const scamUrl = scamalyticsLookupUrl(report.ip)
  const ipqsUrl = ipqsLookupUrl(report.ip)
  const okCount = report.providers.filter(p => p.status === 'ok').length

  return (
    <div className="flex flex-col divide-y divide-border">
      <div className="flex flex-wrap items-center justify-between gap-3 pb-3.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <Dot tone={verdictTone(report.verdict)} className="shrink-0" />
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-semibold text-foreground">{verdictLabel(report.verdict)}</span>
            <span className="font-mono text-xs tabular-nums text-muted-foreground">
              <VisibleText text={report.ip} />
            </span>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Badge variant="outline" size="default">{networkTypeLabel(report.networkType)}</Badge>
          <Badge
            variant={report.verdict === 'cleanIsp' ? 'success' : report.verdict === 'datacenter' ? 'warning' : 'error'}
            size="default"
          >
            {t('Risk {score}/100', { score: String(report.riskScore) })}
          </Badge>
        </div>
      </div>

      <dl className="grid grid-cols-[minmax(6rem,auto)_1fr] gap-x-4 gap-y-2 py-3 text-xs">
        <dt className="text-muted-foreground">{t('Location')}</dt>
        <dd className="min-w-0 truncate text-foreground">
          <Flag code={report.country} className="me-1.5 align-[-2px]" />
          {locationText ? <VisibleText text={locationText} /> : '—'}
        </dd>
        <dt className="text-muted-foreground">{t('ASN / Org')}</dt>
        <dd className="min-w-0 truncate font-mono text-2xs text-foreground">
          {asnOrg ? <VisibleText text={asnOrg} /> : '—'}
        </dd>
        <dt className="text-muted-foreground">{t('Flags')}</dt>
        <dd className="flex flex-wrap items-center gap-1.5">
          {flags.length > 0 ? flags.map(f => (
            <Badge key={f} variant="secondary" size="sm">{f}</Badge>
          )) : <span className="text-muted-foreground">{t('No risk flags')}</span>}
        </dd>
      </dl>

      <div className="py-3">
        <ConsistencyLine report={report} />
      </div>

      <div className="py-2.5">
        <Collapsible open={providersOpen} onOpenChange={setProvidersOpen}>
          <CollapsibleTrigger className="group/prov flex w-full items-center gap-1.5 rounded-sm py-1 text-xs font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
            <ChevronRightIcon
              aria-hidden
              className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/prov:rotate-90"
            />
            <span>{t('Provider breakdown')}</span>
            <span className="ms-auto tabular-nums text-2xs text-muted-foreground">
              {okCount}/{report.providers.length}
            </span>
          </CollapsibleTrigger>
          <CollapsiblePanel>
            <div className="divide-y divide-border pt-1.5">
              {report.providers.map(p => <ProviderRow key={p.provider} item={p} />)}
            </div>
          </CollapsiblePanel>
        </Collapsible>
      </div>

      {browserProfileId && scamUrl && ipqsUrl ? (
        <div className="flex flex-wrap items-center justify-between gap-2 pt-3 text-xs text-muted-foreground">
          <span>{t('Inspect in profile browser')}</span>
          <div className="flex items-center gap-3">
            <InlineButton onClick={() => onOpenBrowser(browserProfileId, scamUrl)}>
              Scamalytics
              <ExternalLinkIcon aria-hidden className="ms-1 inline size-3" />
            </InlineButton>
            <InlineButton onClick={() => onOpenBrowser(browserProfileId, ipqsUrl)}>
              IPQS
              <ExternalLinkIcon aria-hidden className="ms-1 inline size-3" />
            </InlineButton>
          </div>
        </div>
      ) : null}
    </div>
  )
}

function ConsentNotice({
  isSystemExit,
  remember,
  onRememberChange,
}: {
  isSystemExit: boolean
  remember: boolean
  onRememberChange: (checked: boolean) => void
}) {
  return (
    <div className="flex flex-col gap-3.5 text-sm">
      <div className="flex items-start gap-2.5">
        <ShieldAlertIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <p className="text-muted-foreground">
          {isSystemExit
            ? t('This profile uses your computer’s direct internet. Running this check sends requests to third-party IP reputation services (ipapi.is, proxycheck.io, ipinfo.io, ipwho.is) from your own IP.')
            : t('This check sends requests to third-party IP reputation services (ipapi.is, proxycheck.io, ipinfo.io, ipwho.is) strictly through the selected exit. Your computer’s direct IP is never used.')}
        </p>
      </div>
      <label className="flex cursor-pointer items-center gap-2 text-xs text-muted-foreground select-none">
        <Checkbox checked={remember} onCheckedChange={v => onRememberChange(Boolean(v))} />
        <span>{t("Don't ask again")}</span>
      </label>
    </div>
  )
}

function IpQualityModalBody({ target, onClose }: { target: IpQualityTarget; onClose: () => void }) {
  const [remember, setRemember] = useState(false)
  const [consented, setConsented] = useState(() => readStored(STORAGE_KEYS.ipQualityConsent) === '1')
  const [seq, setSeq] = useState(0)
  const [settled, setSettled] = useState<{ key: string; report: IpQualityReport | null; error: string | null } | null>(null)
  const [keysStatus, setKeysStatus] = useState<IpQualityKeysStatus>(EMPTY_KEYS)

  const targetKind = target.kind
  const targetId = target.kind === 'profile' ? target.profileId : target.proxyId
  const requestKey = `${targetKind}:${targetId}:${seq}`

  useEffect(() => {
    let active = true
    api.ipQualityKeysStatus().then(next => { if (active) setKeysStatus(next) }, () => {})
    return () => { active = false }
  }, [])

  useEffect(() => {
    if (!consented) return
    let active = true
    const key = `${targetKind}:${targetId}:${seq}`
    const req = targetKind === 'profile'
      ? api.checkProfileIpQuality(targetId)
      : api.checkSavedProxyIpQuality(targetId)
    req.then(
      next => { if (active) setSettled({ key, report: next, error: null }) },
      (e: unknown) => { if (active) setSettled({ key, report: null, error: errorMessage(e) }) },
    )
    return () => { active = false }
  }, [consented, seq, targetKind, targetId])

  const loading = consented && settled?.key !== requestKey
  const report = settled?.key === requestKey ? settled.report : null
  const loadError = settled?.key === requestKey ? settled.error : null

  const confirmAndRun = () => {
    if (remember) writeStored(STORAGE_KEYS.ipQualityConsent, '1')
    setConsented(true)
  }

  const rerun = useCallback(() => setSeq(n => n + 1), [])

  const openInBrowser = (profileId: string, url: string) => {
    showInProfileBrowser(profileId, url)
    onClose()
  }

  const isSystemExit = target.kind === 'profile' && target.exitKind === 'system'
  const browserProfileId = target.kind === 'profile' && target.browserReady ? target.profileId : null

  return (
    <>
      <DialogPanel>
        <div className="flex flex-col gap-3">
          {!consented ? (
            <ConsentNotice
              isSystemExit={isSystemExit}
              remember={remember}
              onRememberChange={setRemember}
            />
          ) : loading ? (
            <div role="status" aria-busy="true" aria-label={t('Checking IP reputation through exit…')} className="flex flex-col divide-y divide-border">
              <div className="flex items-center justify-between gap-3 pb-3.5">
                <div className="flex items-center gap-2 text-xs text-muted-foreground">
                  <Spinner size="xs" />
                  <span>{t('Checking IP reputation through exit…')}</span>
                </div>
                <div className="flex items-center gap-1.5">
                  <Skeleton shape="control" className="h-5 w-16" />
                  <Skeleton shape="control" className="h-5 w-16" />
                </div>
              </div>
              <div className="grid grid-cols-[minmax(6rem,auto)_1fr] gap-x-4 gap-y-2.5 py-3">
                <Skeleton className="h-3 w-16" />
                <Skeleton className="h-3 w-40" />
                <Skeleton className="h-3 w-20" />
                <Skeleton className="h-3 w-48" />
                <Skeleton className="h-3 w-14" />
                <Skeleton className="h-3 w-28" />
              </div>
            </div>
          ) : loadError ? (
            <div className="flex flex-col gap-2 py-2 text-sm">
              <span className="font-medium text-destructive-foreground">{t('IP quality check failed')}</span>
              <p className="text-xs text-muted-foreground"><VisibleText text={loadError} /></p>
            </div>
          ) : report ? (
            <ReportBody
              report={report}
              browserProfileId={browserProfileId}
              onOpenBrowser={openInBrowser}
            />
          ) : null}

          <div className="border-t border-border pt-2.5">
            <IpQualityKeysFold status={keysStatus} onChange={setKeysStatus} />
          </div>
        </div>
      </DialogPanel>

      <DialogFooter>
        <DialogClose render={<Button size="xs" variant="ghost">{t('Close')}</Button>} />
        {!consented ? (
          <Button size="xs" onClick={confirmAndRun}>
            {t('Run check')}
          </Button>
        ) : (
          <Button size="xs" variant="outline" disabled={loading} onClick={rerun}>
            {loading ? <Spinner size="xs" /> : <RefreshCwIcon />}
            {t('Re-check')}
          </Button>
        )}
      </DialogFooter>
    </>
  )
}

export function IpQualityModal({
  open,
  target,
  onClose,
}: {
  open: boolean
  target: IpQualityTarget
  onClose: () => void
}) {
  return (
    <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <DialogPopup className="max-w-lg">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <RadarIcon aria-hidden className="size-4 text-muted-foreground" />
            <span>{t('Check IP quality')}</span>
          </DialogTitle>
          <DialogDescription>
            <VisibleText text={target.label} />
          </DialogDescription>
        </DialogHeader>
        {open ? <IpQualityModalBody target={target} onClose={onClose} /> : null}
      </DialogPopup>
    </Dialog>
  )
}
