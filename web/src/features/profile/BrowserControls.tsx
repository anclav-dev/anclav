/* Top actions («Transfer account», «Match device» and «New fingerprint») and the
   inline saved text field shared by the «Browser» tab's sections (`BrowserSection`). */
import { useState } from 'react'
import { ArrowRightLeftIcon, FingerprintIcon, MonitorCheckIcon } from 'lucide-react'

import { TransferAccountDialog } from '~/features/transfer'
import { api, type BrowserSettingsView, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { Input } from '~/shared/ui/input'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { Hint } from '~/shared/ui/hint'

/** Top actions on the Browser tab: «Transfer account», plus «Match this VM» and
 *  «New fingerprint» when fingerprint controls are surfaced up front. */
export function BrowserHeaderActions({
  profile,
  onView,
  onOpenTransfer,
  onOpenExtensionSettings,
  showFingerprintActions = true,
  showTransferAction = true,
}: {
  profile: ProfileDetail
  onView: (v: BrowserSettingsView) => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  showFingerprintActions?: boolean
  showTransferAction?: boolean
}) {
  const [transferring, setTransferring] = useState(false)
  const [matching, setMatching] = useState(false)
  const [asking, setAsking] = useState(false)
  const [drawing, setDrawing] = useState(false)
  const match = () => {
    setMatching(true)
    api.matchBrowserDevice(profile.id, true)
      .then(v => { onView(v); showToast(t('Matched to this VM')) }, (e: unknown) => showError(e))
      .finally(() => setMatching(false))
  }
  const renew = () => {
    setDrawing(true)
    api.newFingerprint(profile.id)
      .then(v => { onView(v); showToast(t('New fingerprint generated')) }, (e: unknown) => showError(e))
      .finally(() => setDrawing(false))
  }
  const handleReview = (transferId: string, profileId: string) => {
    if (onOpenTransfer) onOpenTransfer(transferId, profileId)
    else window.location.hash = `#transfer/${encodeURIComponent(transferId)}/${encodeURIComponent(profileId)}`
  }
  const handleSettings = () => {
    if (onOpenExtensionSettings) onOpenExtensionSettings()
    else {
      requestSpotlight('settings:browser-extension')
      window.location.hash = '#settings/integrations'
    }
  }
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {showTransferAction ? (
        <Hint text={t('Bring a signed-in site from your own browser into this one')}>
          <Button size="xs" variant="outline" onClick={() => setTransferring(true)}>
            <ArrowRightLeftIcon aria-hidden />
            {t('Transfer account')}
          </Button>
        </Hint>
      ) : null}
      {showFingerprintActions ? (
        <>
          <Hint wrap text={t('Set the browser\'s time zone and language to fit this machine\'s exit')}>
            <Button size="xs" variant="outline" disabled={matching || drawing} onClick={match}>
              {matching ? <Spinner /> : <MonitorCheckIcon aria-hidden />}
              {t('Match this VM')}
            </Button>
          </Hint>
          <Hint wrap text={t('Make the browser look like a different device from its next start')}>
            <Button size="xs" variant="outline" disabled={drawing || matching} onClick={() => setAsking(true)}>
              {drawing ? <Spinner /> : <FingerprintIcon aria-hidden />}
              {t('New fingerprint')}
            </Button>
          </Hint>
          <ConfirmDialog open={asking} title={t('Make a new fingerprint?')} action={t('Generate')}
            onClose={() => setAsking(false)} onConfirm={renew}>
            <span className="block">{t('Screen, WebGL, cores, fonts, media devices, voices and noise seeds are randomized for the active OS.')}</span>
            <span className="mt-2 block">{t('It applies at the next browser start. Sites may take it for a new device and ask you to sign in again.')}</span>
            <span className="mt-2 block">{t('Place settings (language, time zone, geolocation, WebRTC) stay untouched.')}</span>
          </ConfirmDialog>
        </>
      ) : null}
      {showTransferAction ? (
        <TransferAccountDialog
          open={transferring}
          profile={profile}
          onOpenChange={setTransferring}
          onReviewTransfer={handleReview}
          onOpenExtensionSettings={handleSettings}
        />
      ) : null}
    </div>
  )
}

/** A value saved when the field is left or Return is pressed; Esc puts it back. */
export function SavedField({ label, value, placeholder, className, onSave }: {
  label: string
  value: string
  placeholder?: string
  className?: string
  onSave: (text: string) => void
}) {
  const [text, setText] = useState(value)
  const [shown, setShown] = useState(value)
  if (shown !== value) {
    setShown(value)
    setText(value)
  }
  return (
    <Input aria-label={label} className={className} value={text} placeholder={placeholder}
      onChange={e => setText(e.currentTarget.value)}
      onBlur={() => { if (text.trim() !== value) onSave(text.trim()) }}
      onKeyDown={e => {
        if (e.key === 'Enter') e.currentTarget.blur()
        if (e.key === 'Escape') setText(value)
      }} />
  )
}
