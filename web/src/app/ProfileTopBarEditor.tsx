/* Primary «Open in <Editor> ▾» split CTA and lazy `ConnectEditorDialog` host
   used by `ProfileTopBar` for running developer profiles (`AI Agent`, `Clean Linux`). */
import { useEffect, useMemo, useRef, useState } from 'react'
import { ChevronDownIcon, ChevronRightIcon, SquareTerminalIcon } from 'lucide-react'

import { ConnectEditorDialog, ExternalAppIcon } from '~/features/profile'
import { api, type ExternalAppView, type ProfileDetail } from '~/shared/api'
import {
  appDisplayTitle, dualModeAgent, externalAppLaunchToast, pickPrimaryEditor, rememberLastEditor, useExternalAppsCatalog,
} from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import {
  Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuItemDetail, MenuPopup, MenuSeparator, MenuTrigger,
} from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

/** Lazy `ProfileDetail` loader fetched only when opening `ConnectEditorDialog`. */
export function ConnectDialogHost({ profileId, open, initialAppId, onClose, onOpenProviders }: {
  profileId: string
  open: boolean
  initialAppId?: string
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

  if (!open || loaded?.id !== profileId) return null
  return (
    <ConnectEditorDialog
      profile={loaded.detail}
      open={open}
      initialAppId={initialAppId}
      onClose={onClose}
      onProfileChange={next => setLoaded({ id: next.id, detail: next })}
      onOpenProviders={onOpenProviders}
    />
  )
}

/** Brand-orange 1-click launch into preferred installed `directRemote` IDE + chevron menu. */
export function EditorPrimaryButton({ profileId, onOpenConnectDialog }: {
  profileId: string
  onOpenConnectDialog: (initialAppId?: string) => void
}) {
  const { apps, lastEditorId } = useExternalAppsCatalog()
  const [launchingId, setLaunchingId] = useState<string | null>(null)
  const primary = useMemo(() => pickPrimaryEditor(apps, lastEditorId), [apps, lastEditorId])
  const installedEditors = useMemo(
    () => apps.filter(a => a.installed && a.directRemote && a.id !== primary?.id),
    [apps, primary?.id],
  )
  const otherInstalled = useMemo(
    () => apps.filter(a => (a.installed || dualModeAgent(a.id) !== null) && !a.directRemote && a.id !== primary?.id),
    [apps, primary?.id],
  )

  const launchEditor = async (app: ExternalAppView) => {
    if (launchingId !== null) return
    setLaunchingId(app.id)
    try {
      const res = await api.connectExternalApp(profileId, app.id, null)
      if (res.directRemote) rememberLastEditor(app.id)
      showToast(externalAppLaunchToast(app, res.directRemote), 'success')
    } catch (e: unknown) {
      showError(e)
    } finally {
      setLaunchingId(null)
    }
  }

  const busy = launchingId !== null
  return (
    <div data-editor-cta className="inline-flex shrink-0 items-center gap-px">
      <Button
        size="xs"
        variant="default"
        className="rounded-e-none"
        disabled={busy}
        onClick={() => {
          if (primary) void launchEditor(primary)
          else onOpenConnectDialog()
        }}
      >
        {busy ? <Spinner size="xs" /> : primary ? <ExternalAppIcon app={primary} size="sm" /> : null}
        <span className="max-w-36 truncate">
          {primary ? t('Open in {app}', { app: primary.title }) : t('Connect editor')}
        </span>
      </Button>
      <Menu>
        <MenuTrigger
          render={(
            <Button
              size="xs"
              variant="default"
              aria-label={t('Choose editor')}
              disabled={busy}
              className="rounded-s-none px-1.5"
            />
          )}
        >
          <ChevronDownIcon aria-hidden className="size-3" />
        </MenuTrigger>
        <MenuPopup align="end">
          {installedEditors.length > 0 ? (
            <MenuGroup>
              <MenuGroupLabel>{t('Direct SSH')}</MenuGroupLabel>
              {installedEditors.map(app => (
                <MenuItem key={app.id} onClick={() => { void launchEditor(app) }}>
                  <ExternalAppIcon app={app} size="sm" />
                  <span>{t('Open in {app}', { app: app.title })}</span>
                </MenuItem>
              ))}
            </MenuGroup>
          ) : null}
          {installedEditors.length > 0 && otherInstalled.length > 0 ? <MenuSeparator /> : null}
          {otherInstalled.length > 0 ? (
            <MenuGroup>
              <MenuGroupLabel>{t('Connect via SSH')}</MenuGroupLabel>
              {otherInstalled.map(app => (
                <MenuItem key={app.id} onClick={() => onOpenConnectDialog(app.id)}>
                  <ExternalAppIcon app={app} size="sm" />
                  <span>{appDisplayTitle(app)}</span>
                  <MenuItemDetail aria-hidden className="inline-flex items-center gap-0.5 text-xs">
                    {dualModeAgent(app.id) ? t('CLI · SSH') : t('Guide')}
                    <ChevronRightIcon aria-hidden className="size-3" />
                  </MenuItemDetail>
                </MenuItem>
              ))}
            </MenuGroup>
          ) : null}
          {installedEditors.length > 0 || otherInstalled.length > 0 ? <MenuSeparator /> : null}
          <MenuItem onClick={() => onOpenConnectDialog()}>
            <SquareTerminalIcon aria-hidden />
            <span>{t('All apps & SSH…')}</span>
          </MenuItem>
        </MenuPopup>
      </Menu>
    </div>
  )
}
