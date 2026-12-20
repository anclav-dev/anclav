/* Settings → Secrets (ADR 0021): where the profiles' secrets are kept — the
   Keychain (the default), 1Password or Bitwarden — and how each stands. Picking
   another store opens the move: every secret is copied there, the store is
   switched, the old copies are removed; a failure puts everything back. */
import { useEffect, useRef, useState } from 'react'
import { CheckIcon, KeyRoundIcon, ShieldCheckIcon } from 'lucide-react'

import { api, type MasterKeyBackend, type SecretStoreView, type StoreKind } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { storeName } from '~/shared/secret-store-words'
import { askUnlock } from '~/shared/secret-unlock'
import { useLoad } from '~/shared/lib/use-load'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { StatusLine } from '~/shared/ui/status-line'
import { StoreIcon } from '~/shared/ui/store-icons'
import { showToast } from '~/shared/ui/toast'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import { MoveSecretsDialog } from './MoveSecretsDialog'
import { RestoreRecoveryKeyDialog, ShowRecoveryKeyDialog } from './RecoveryKeyDialogs'
import { stateWords } from './store-state'
import { StoreHint } from './StoreStatus'
import { Hint } from '~/shared/ui/hint'

const KINDS: StoreKind[] = ['keychain', '1password', 'bitwarden']

function describe(kind: StoreKind): string {
  switch (kind) {
    case 'keychain': return t('Built into this computer. The default.')
    case '1password': return t('Through its command line; the 1Password app asks you.')
    case 'bitwarden': return t('Through its command line; unlocked once per run.')
  }
}

function MasterKeyStorageRow({ backend, switching, onSwitch }: {
  backend: MasterKeyBackend
  switching: boolean
  onSwitch: (next: MasterKeyBackend) => void
}) {
  if (backend === 'dpapi') {
    return (
      <SettingsRow
        title={t('Master key storage')}
        icon={<KeyRoundIcon />}
        description={t('Managed automatically by Windows DPAPI (no keyfile on disk).')}
        control={<span className="text-xs font-medium text-foreground">{t('Windows DPAPI')}</span>}
      />
    )
  }
  const platform = desktopPlatform()
  const keychainLabel = platform === 'windows'
    ? t('Windows DPAPI')
    : platform === 'linux'
      ? t('System Keychain')
      : t('macOS Keychain')
  const description = backend === 'keyfile'
    ? t('Stored in ~/.config/anclav/keys (mode 0600) outside the data folder. No OS Keychain prompts after app updates.')
    : t('Stored in the OS Keychain. Unsigned open-source updates may prompt again to allow access.')

  return (
    <SettingsRow
      title={t('Master key storage')}
      icon={<KeyRoundIcon />}
      description={description}
      control={(
        <>
          {switching ? <Spinner size="xs" aria-hidden /> : null}
          <ToggleGroup
            variant="segmented"
            aria-label={t('Master key storage')}
            disabled={switching}
            value={[backend]}
            onValueChange={next => {
              const picked = next[0]
              if (picked === 'keyfile' || picked === 'keychain') onSwitch(picked)
            }}
          >
            <Hint text={t('The key lives in a private file; no system prompts after updates')}>
              <Toggle value="keyfile">{t('Local key file')}</Toggle>
            </Hint>
            <Hint text={t('The key lives in the system keychain; it may ask again after updates')}>
              <Toggle value="keychain">{keychainLabel}</Toggle>
            </Hint>
          </ToggleGroup>
        </>
      )}
    />
  )
}

function useSecretStoreState() {
  const epochRef = useRef(0)
  const liveRef = useRef(false)
  useEffect(() => {
    liveRef.current = true
    return () => { liveRef.current = false }
  }, [])

  const { state, reload } = useLoad(async () => {
    const startedAt = epochRef.current
    const value = await api.secretStore()
    return { value, startedAt }
  }, 'secret-store')

  // While «Check» asks again, what was shown stays; explicit backend switches
  // bump `epoch` so any older in-flight `Check` cannot overwrite fresh state.
  const [epoch, setEpoch] = useState(0)
  const [loaded, setLoaded] = useState<{ value: SecretStoreView; startedAt: number } | null>(null)
  const [shown, setShown] = useState<SecretStoreView | null>(null)
  const [switching, setSwitching] = useState(false)

  if (state.status === 'ready' && state.value !== loaded) {
    setLoaded(state.value)
    if (state.value.startedAt === epoch) setShown(state.value.value)
  }

  const switchBackend = async (next: MasterKeyBackend) => {
    if (switching || !shown || next === shown.masterKeyBackend) return
    const switchEpoch = ++epochRef.current
    setEpoch(switchEpoch)
    setSwitching(true)
    const platform = desktopPlatform()
    try {
      const updated = await api.setMasterKeyBackend(next)
      if (!liveRef.current || switchEpoch !== epochRef.current) return
      setShown(updated)
      showToast(
        next === 'keyfile'
          ? t('Switched master key storage to Local key file')
          : platform === 'windows'
            ? t('Switched master key storage to Windows DPAPI')
            : platform === 'linux'
              ? t('Switched master key storage to System Keychain')
              : t('Switched master key storage to macOS Keychain'),
        'success',
      )
    } catch (e: unknown) {
      if (liveRef.current && switchEpoch === epochRef.current) showError(e)
    } finally {
      if (liveRef.current && switchEpoch === epochRef.current) setSwitching(false)
    }
  }

  return { state, reload, view: shown, checking: state.status === 'loading', switching, switchBackend }
}

export function SecretsSettings() {
  const { state, reload, view, checking, switching, switchBackend } = useSecretStoreState()
  const [moving, setMoving] = useState<StoreKind | null>(null)
  const [showingKey, setShowingKey] = useState(false)
  const [restoringKey, setRestoringKey] = useState(false)

  if (!view) {
    return state.status === 'error' ? (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{state.message}</span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    ) : (
      <SettingsGroupSkeleton rows={4} title headerAction description control="button" label={t('Loading the secret stores')} />
    )
  }
  const inUse = view.chosen.kind
  const row = view.stores.find(s => s.kind === inUse) ?? { kind: inUse, version: null, state: 'ready' as const }
  const words = stateWords(row)
  return (
    <Spotlight target="settings:secret-store">
      <SettingsSection title={t('Secret Store')} icon={<KeyRoundIcon aria-hidden />}
        headerAction={(
          <Button size="xs" variant="ghost" disabled={checking || switching} onClick={reload}>
            {checking ? <Spinner /> : null}
            {t('Check')}
          </Button>
        )}>
        <div role="radiogroup" aria-label={t('Secret Store')} className="divide-y divide-border/60 overflow-hidden rounded-t-lg">
          {KINDS.map(kind => {
            const s = view.stores.find(r => r.kind === kind)
            const selected = kind === inUse
            return (
              <ListRowButton
                key={kind}
                flush
                role="radio"
                aria-checked={selected}
                selected={selected}
                disabled={switching}
                leading={<StoreIcon kind={kind} className="size-4" />}
                label={<span className="font-medium text-foreground">{storeName(kind)}</span>}
                note={s && kind !== 'keychain' ? [stateWords(s).headline, s.version].filter(Boolean).join(' · ') : undefined}
                description={describe(kind)}
                trailing={selected ? (
                  <span className="inline-flex items-center gap-1.5">
                    <Hint text={t('Your secrets are kept here now')}><Badge size="sm" variant="success">{t('Active')}</Badge></Hint>
                    <CheckIcon aria-hidden className="size-4 text-foreground" />
                  </span>
                ) : undefined}
                onClick={() => { if (!selected && !switching) setMoving(kind) }}
              />
            )
          })}
        </div>
        <SettingsNote>
          <div className="flex flex-col gap-2">
            <StatusLine tone={words.tone} headline={`${storeName(inUse)}: ${words.headline}`}
              detail={row.version ?? undefined}
              action={row.state === 'locked' ? (
                <Button size="xs" variant="outline" onClick={() => askUnlock({ kind: inUse, retry: reload })}>
                  {t('Unlock')}
                </Button>
              ) : null} />
            <StoreHint row={row} masterKeyBackend={view.masterKeyBackend} />
          </div>
        </SettingsNote>
        {inUse === 'keychain' && view.masterKeyBackend ? (
          <MasterKeyStorageRow
            backend={view.masterKeyBackend}
            switching={switching}
            onSwitch={next => void switchBackend(next)}
          />
        ) : null}
        {inUse === 'keychain' ? (
          <SettingsRow
            title={t('Recovery key')}
            icon={<ShieldCheckIcon />}
            description={desktopPlatform() !== 'mac' || view.masterKeyBackend === 'keyfile' || view.masterKeyBackend === 'dpapi'
              ? t('Back up or restore the master key for the local Secret Store.')
              : t('Back up or restore the master key for the Secret Store in macOS Keychain.')}
            control={(
              <>
                <Button size="xs" variant="outline" onClick={() => setShowingKey(true)}>
                  {t('Show recovery key…')}
                </Button>
                <Button size="xs" variant="outline" onClick={() => setRestoringKey(true)}>
                  {t('Restore from recovery key…')}
                </Button>
              </>
            )}
          />
        ) : null}
        <MoveSecretsDialog to={moving} view={view} onClose={() => setMoving(null)}
          onMoved={() => { setMoving(null); reload() }} />
        <ShowRecoveryKeyDialog open={showingKey} onClose={() => setShowingKey(false)} />
        <RestoreRecoveryKeyDialog
          open={restoringKey}
          masterKeyBackend={view.masterKeyBackend}
          onClose={() => setRestoringKey(false)}
          onRestored={() => { setRestoringKey(false); reload() }}
        />
      </SettingsSection>
    </Spotlight>
  )
}
