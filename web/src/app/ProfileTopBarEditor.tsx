/* Primary «Open in app» CTA and lazy `ConnectEditorDialog` host used by
   `ProfileTopBar` for running developer profiles (`AI Agent`, `Clean Linux`). */
import { useEffect, useRef, useState } from 'react'
import { UnplugIcon } from 'lucide-react'

import { ConnectEditorDialog } from '~/features/profile'
import { api, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Hint } from '~/shared/ui/hint'

/** Lazy `ProfileDetail` loader fetched only when opening `ConnectEditorDialog`. */
export function ConnectDialogHost({ profileId, open, onClose, onOpenProviders }: {
  profileId: string
  open: boolean
  onClose: () => void
  onOpenProviders?: () => void
}) {
  const [loaded, setLoaded] = useState<{ id: string; detail: ProfileDetail } | null>(null)
  const onCloseRef = useRef(onClose)
  useEffect(() => { onCloseRef.current = onClose }, [onClose])
  useEffect(() => {
    if (!open) return
    let active = true
    api.getProfile(profileId).then(
      detail => { if (active) setLoaded({ id: profileId, detail }) },
      (e: unknown) => {
        if (active) {
          showError(e)
          onCloseRef.current()
        }
      },
    )
    return () => { active = false }
  }, [open, profileId])

  if (loaded?.id !== profileId) return null
  return (
    <ConnectEditorDialog
      profile={loaded.detail}
      open={open}
      onClose={onClose}
      onProfileChange={next => setLoaded({ id: next.id, detail: next })}
      onOpenProviders={onOpenProviders}
    />
  )
}

/** Brand-orange primary CTA opening the «Connect external app» modal directly. */
export function EditorPrimaryButton({ onOpenConnectDialog }: {
  onOpenConnectDialog: () => void
}) {
  return (
    <Hint side="bottom" text={t('Open this machine\'s projects in an editor or AI app on your computer')}>
    <Button
      data-editor-cta
      size="xs"
      variant="default"
      className="connect-cta-beam shrink-0"
      onClick={onOpenConnectDialog}
    >
      <UnplugIcon aria-hidden />
      <span>{t('Connect app')}</span>
    </Button>
    </Hint>
  )
}
