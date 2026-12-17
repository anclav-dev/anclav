/* Combined 1-line «Ready check» row on the profile Overview: runs guest
   isolation (`probe`) and network reachability (`reach`) in one pass, with an
   expandable fold for findings and per-endpoint details. */
import { useEffect, useRef, useState } from 'react'
import { ShieldCheckIcon, TriangleAlertIcon } from 'lucide-react'

import { api, type ExitKind, type ProfileDetail, type ReadyCheckView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { whyWords } from '~/shared/network-words'
import { findingText } from '~/shared/profile-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Fold } from '~/shared/ui/fold'
import { Spinner } from '~/shared/ui/spinner'
import { SummaryRow } from '~/shared/ui/summary-row'
import { VisibleText } from '~/shared/ui/visible-text'

import { reachHostName } from './network-views-model'
import { reachOk, reachReason } from './reach-words'
import { hasReadyDetails, readySummary, readyTone, readyToneHint } from './ready-words'
import { Hint } from '~/shared/ui/hint'

export function ReadyCheckRow({ profile, running, onNetwork }: {
  profile: ProfileDetail
  running: boolean
  onNetwork?: () => void
}) {
  const [fresh, setFresh] = useState<{ id: string; report: ReadyCheckView } | null>(null)
  const [checkingId, setCheckingId] = useState<string | null>(null)
  const [prevId, setPrevId] = useState(profile.id)

  const mountedRef = useRef(true)
  const activeIdRef = useRef(profile.id)
  const seqRef = useRef(0)

  if (prevId !== profile.id) {
    setPrevId(profile.id)
    setCheckingId(null)
  }

  useEffect(() => {
    mountedRef.current = true
    activeIdRef.current = profile.id
    seqRef.current += 1
    return () => {
      mountedRef.current = false
      seqRef.current += 1
    }
  }, [profile.id])

  const checking = running && checkingId === profile.id
  const report = running && fresh?.id === profile.id ? fresh.report : null

  const runCheck = () => {
    const id = profile.id
    const seq = ++seqRef.current
    const isCurrent = () => mountedRef.current && seqRef.current === seq && activeIdRef.current === id
    setCheckingId(id)
    api.profileReadyCheck(id)
      .then(
        next => { if (isCurrent()) setFresh({ id, report: next }) },
        (e: unknown) => { if (isCurrent()) showError(e) },
      )
      .finally(() => {
        if (isCurrent()) setCheckingId(curr => (curr === id ? null : curr))
      })
  }

  const summary = report
    ? readySummary(report)
    : running
      ? t('Not checked yet')
      : t('Stopped')

  const hint = checking
    ? undefined
    : !running
      ? t('Start the machine to run a ready check.')
      : report
        ? undefined
        : t('Verify isolation and network reachability in one check.')

  const networkIssue = Boolean(report && !checking && hasNetworkIssue(report))
  const openNetwork = onNetwork ? () => { requestSpotlight('profile:exit'); onNetwork() } : undefined
  const showDetails = Boolean(report && !checking && hasReadyDetails(report))

  return (
    <SummaryRow
      icon={<ShieldCheckIcon />}
      title={t('Ready check')}
      dot={<Dot tone={readyTone(report, checking)} hint={readyToneHint(readyTone(report, checking))} />}
      summary={summary}
      after={networkIssue && !showDetails && openNetwork ? (
        <InlineButton onClick={openNetwork}>{t('Open Network')}</InlineButton>
      ) : null}
      hint={hint}
      control={
        <Hint wrap text={running ? t('Test that traffic leaves only through the exit, and agents\' sites answer') : t('Start the machine first')}>
          <Button size="xs" variant="outline" disabled={!running || checking} onClick={runCheck}>
            {checking ? <Spinner /> : null}
            {checking ? t('Checking…') : report ? t('Re-check') : t('Check')}
          </Button>
        </Hint>
      }
    >
      {report && showDetails ? (
        <ReadyDetails report={report} exit={profile.exitView.kind} onOpenNetwork={networkIssue ? openNetwork : undefined} />
      ) : null}
    </SummaryRow>
  )
}

function hasNetworkIssue(report: ReadyCheckView): boolean {
  if (report.network.state === 'exitDown') return true
  if (report.network.state === 'endpoints' && report.network.reachable < report.network.total) return true
  return (report.network.hosts ?? []).some(h => !reachOk(h))
}

function ReadyDetails({ report, exit, onOpenNetwork }: {
  report: ReadyCheckView
  exit: ExitKind
  onOpenNetwork?: () => void
}) {
  const findings = report.isolation.findings ?? []
  const hosts = report.network.hosts ?? []
  const exitDownReason = report.network.state === 'exitDown'
    ? (report.network.why && whyWords(report.network.why)) || t('The exit does not work')
    : null

  return (
    <div className="ps-6 pb-2">
      <Fold
        key={`${report.at}:${report.status}:${report.elapsedMs}`}
        title={t('Details')}
        defaultOpen={report.status === 'fail' || report.status === 'warn'}
      >
        <div className="flex flex-col gap-1.5">
          {findings.length > 0 ? (
            <ul className="flex flex-col gap-1 text-destructive-foreground">
              {findings.map((f, i) => (
                <li key={i}>
                  <VisibleText text={findingText(f)} />
                </li>
              ))}
            </ul>
          ) : null}
          {exitDownReason ? (
            <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-warning-foreground">
              <span className="inline-flex items-center gap-1.5">
                <TriangleAlertIcon aria-hidden className="size-3.5 shrink-0" />
                <VisibleText text={exitDownReason} />
              </span>
              {onOpenNetwork ? <InlineButton onClick={onOpenNetwork}>{t('Open Network')}</InlineButton> : null}
            </div>
          ) : null}
          {hosts.length > 0 ? (
            <ul className="flex flex-col gap-1">
              {hosts.map(h => {
                const name = reachHostName(h)
                const ok = reachOk(h)
                const reason = reachReason(h, exit)
                return (
                  <li key={`${h.host}:${h.port}`} className="flex items-center gap-1.5">
                    <Dot tone={ok ? 'ok' : 'attention'} />
                    <span className="font-mono text-foreground/80">
                      <VisibleText text={name} />
                    </span>
                    <span className={ok ? 'text-muted-foreground' : 'text-warning-foreground'}>
                      {ok ? t('Reachable') : <VisibleText text={reason ?? ''} />}
                    </span>
                  </li>
                )
              })}
            </ul>
          ) : null}
          {!exitDownReason && onOpenNetwork ? (
            <div>
              <InlineButton onClick={onOpenNetwork}>{t('Open Network')}</InlineButton>
            </div>
          ) : null}
          {report.isolation.checks > 0 ? (
            <div className="text-2xs text-muted-foreground tabular-nums">
              {t('{n} checks · {ms} ms', { n: report.isolation.checks, ms: report.elapsedMs })}
            </div>
          ) : null}
        </div>
      </Fold>
    </div>
  )
}
