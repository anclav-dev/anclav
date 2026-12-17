/* Settings → General → About → «System health» dialog powered by `api.runDoctor()`.
   Displays structured, sanitized health checks with status dots and 1-click
   fixes (enabling SSH config, clearing caches, or jumping straight to the
   relevant Settings section with a spotlight). */
import { useCallback, useEffect, useState } from 'react'
import { HeartPulseIcon, RefreshCwIcon } from 'lucide-react'

import {
  api, errorMessage, type AppSettings, type DoctorCheckStatus, type DoctorCheckView,
  type DoctorFixAction, type DoctorReportView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { requestSpotlight, type SpotlightTarget } from '~/shared/lib/spotlight'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { hashOfSection, type SettingsSectionId } from '../model'

function healthHint(status: DoctorCheckStatus): string {
  if (status === 'ok') return t('Fine: nothing to do')
  return status === 'warn' ? t('Works, but could be better') : t('Needs fixing: see what it says')
}

const STATUS_TONE: Record<DoctorCheckStatus, DotTone> = {
  ok: 'ok',
  warn: 'attention',
  fail: 'broken',
}

function statusWord(status: DoctorCheckStatus): string {
  switch (status) {
    case 'ok': return t('OK')
    case 'warn': return t('Warning')
    case 'fail': return t('Failed')
  }
}

function fixLabel(action: DoctorFixAction): string {
  switch (action) {
    case 'download_image': return t('Open Machines')
    case 'enable_ssh': return t('Enable SSH config')
    case 'open_integrations': return t('Open Integrations')
    case 'open_secrets': return t('Open Secret Store')
    case 'clear_caches': return t('Clear caches')
  }
}

function CheckRow({ check, busy, disabled, onFix }: {
  check: DoctorCheckView
  busy: boolean
  disabled: boolean
  onFix: (action: DoctorFixAction) => void
}) {
  const showDetail = Boolean(check.detail.trim() && check.detail.trim() !== check.summary.trim())
  const fixAction = check.status !== 'ok' ? check.fixAction : undefined
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 py-2.5">
      <div className="flex min-w-0 flex-1 items-start gap-2.5">
        <Dot tone={STATUS_TONE[check.status]} hint={healthHint(check.status)} aria-label={statusWord(check.status)} className="mt-1.5 shrink-0" />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">
            <VisibleText text={check.title} />
          </span>
          <span className="text-xs text-muted-foreground">
            <VisibleText text={check.summary} />
          </span>
          {showDetail ? (
            <span className="font-mono text-2xs text-muted-foreground">
              <VisibleText text={check.detail} />
            </span>
          ) : null}
        </div>
      </div>
      {fixAction ? (
        <Button size="xs" variant="outline" disabled={disabled} onClick={() => onFix(fixAction)}>
          {busy ? <Spinner size="xs" /> : null}
          {fixLabel(fixAction)}
        </Button>
      ) : null}
    </div>
  )
}

function navigateSettingsHash(section: SettingsSectionId) {
  window.location.hash = hashOfSection(section)
}

function useDoctorState(open: boolean) {
  const [seq, setSeq] = useState(0)
  const [settled, setSettled] = useState<{ seq: number; report: DoctorReportView | null; error: string | null } | null>(null)

  useEffect(() => {
    if (!open) return
    let active = true
    api.runDoctor().then(
      report => { if (active) setSettled({ seq, report, error: null }) },
      (e: unknown) => { if (active) setSettled({ seq, report: null, error: errorMessage(e) }) },
    )
    return () => { active = false }
  }, [open, seq])

  const rerun = useCallback(() => setSeq(n => n + 1), [])
  const loading = open && settled?.seq !== seq
  return {
    report: settled?.report ?? null,
    loadError: settled?.seq === seq ? settled.error : null,
    loading,
    rerun,
  }
}

export function SystemHealthDialog({
  open,
  onClose,
  onNavigate,
  onSettingsChange,
}: {
  open: boolean
  onClose: () => void
  onNavigate?: (section: SettingsSectionId, target: SpotlightTarget) => void
  onSettingsChange?: (next: AppSettings) => void
}) {
  const { report, loadError, loading, rerun } = useDoctorState(open)
  const [fixingId, setFixingId] = useState<string | null>(null)

  const jump = (section: SettingsSectionId, target: SpotlightTarget) => {
    requestSpotlight(target)
    if (onNavigate) onNavigate(section, target)
    else navigateSettingsHash(section)
    onClose()
  }

  const runFix = async (checkId: string, action: DoctorFixAction) => {
    if (fixingId !== null) return
    if (action === 'download_image') { jump('machines', 'settings:guest-image'); return }
    if (action === 'open_integrations') { jump('integrations', 'settings:browser-extension'); return }
    if (action === 'open_secrets') { jump('security', 'settings:secret-store'); return }
    setFixingId(checkId)
    try {
      if (action === 'enable_ssh') {
        const updated = await api.setSshConfig(true)
        onSettingsChange?.(updated)
        showToast(t('SSH config enabled'), 'success')
      } else if (action === 'clear_caches') {
        const cleared = await api.clearHarnessCache()
        onSettingsChange?.(cleared.settings)
        showToast(t('Caches cleared'), 'success')
      }
      rerun()
    } catch (e: unknown) {
      showError(e)
    } finally {
      setFixingId(null)
    }
  }

  const issueCount = report ? report.checks.filter(c => c.status !== 'ok').length : 0

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-md" fixedHeight>
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <HeartPulseIcon aria-hidden className="size-4 text-muted-foreground" />
            <span>{t('System health')}</span>
            {report ? (
              <Badge size="sm" variant={report.ok && issueCount === 0 ? 'success' : 'warning'}>
                {report.ok && issueCount === 0 ? t('All checks passed') : t('Attention needed')}
              </Badge>
            ) : null}
          </DialogTitle>
          <DialogDescription>
            {t('Checks runtime, guest image, secret store, integrations, and local disk space.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          {loadError ? (
            <div className="flex flex-col items-start gap-2 py-4 text-sm">
              <span className="text-destructive-foreground"><VisibleText text={loadError} /></span>
              <Button size="xs" variant="outline" onClick={rerun}>{t('Retry')}</Button>
            </div>
          ) : loading && !report ? (
            <SettingsRowsSkeleton rows={5} icon={false} dot description control="none" rowClassName="px-0" label={t('Running system health checks')} />
          ) : report ? (
            <div className="divide-y divide-border/60">
              {report.checks.map(check => (
                <CheckRow
                  key={check.id}
                  check={check}
                  busy={fixingId === check.id}
                  disabled={fixingId !== null}
                  onFix={action => { void runFix(check.id, action) }}
                />
              ))}
            </div>
          ) : null}
        </DialogPanel>
        <DialogFooter>
          <Button size="xs" variant="outline" disabled={loading || fixingId !== null} onClick={rerun}>
            {loading ? <Spinner size="xs" /> : <RefreshCwIcon aria-hidden />}
            {t('Run again')}
          </Button>
          <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
