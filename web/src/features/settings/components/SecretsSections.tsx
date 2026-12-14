/* Settings → Secrets (ADR 0021): where the profiles' secrets are kept — the
   Keychain (the default), 1Password or Bitwarden — and how each stands. Picking
   another store opens the move: every secret is copied there, the store is
   switched, the old copies are removed; a failure puts everything back. */
import { useState } from 'react'
import { CheckIcon, KeyRoundIcon, ShieldCheckIcon } from 'lucide-react'

import { api, type SecretStoreView, type StoreKind } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { storeName } from '~/shared/secret-store-words'
import { askUnlock } from '~/shared/secret-unlock'
import { useLoad } from '~/shared/lib/use-load'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { ListRowButton } from '~/shared/ui/list-row'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { StatusLine } from '~/shared/ui/status-line'
import { StoreIcon } from '~/shared/ui/store-icons'

import { MoveSecretsDialog } from './MoveSecretsDialog'
import { RestoreRecoveryKeyDialog, ShowRecoveryKeyDialog } from './RecoveryKeyDialogs'
import { stateWords } from './store-state'
import { StoreHint } from './StoreStatus'

const KINDS: StoreKind[] = ['keychain', '1password', 'bitwarden']

function describe(kind: StoreKind): string {
  switch (kind) {
    case 'keychain': return t('Built into this computer. The default.')
    case '1password': return t('Through its command line; the 1Password app asks you.')
    case 'bitwarden': return t('Through its command line; unlocked once per run.')
  }
}

export function SecretsSettings() {
  const { state, reload } = useLoad(() => api.secretStore(), 'secret-store')
  // While «Check» asks again, what was shown stays.
  const [shown, setShown] = useState<SecretStoreView | null>(null)
  if (state.status === 'ready' && state.value !== shown) setShown(state.value)
  const view = state.status === 'ready' ? state.value : shown
  const checking = state.status === 'loading'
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
      <div className="flex flex-col gap-2.5" aria-busy="true" aria-label={t('Loading the secret stores')}>
        <Skeleton shape="card" className="h-40 w-full" />
      </div>
    )
  }
  const inUse = view.chosen.kind
  const row = view.stores.find(s => s.kind === inUse) ?? { kind: inUse, version: null, state: 'ready' as const }
  const words = stateWords(row)
  return (
    <Spotlight target="settings:secret-store">
      <SettingsSection title={t('Secret Store')} icon={<KeyRoundIcon aria-hidden />}
        headerAction={(
          <Button size="xs" variant="ghost" disabled={checking} onClick={reload}>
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
                leading={<StoreIcon kind={kind} className="size-4" />}
                label={<span className="font-medium text-foreground">{storeName(kind)}</span>}
                note={s && kind !== 'keychain' ? [stateWords(s).headline, s.version].filter(Boolean).join(' · ') : undefined}
                description={describe(kind)}
                trailing={selected ? (
                  <span className="inline-flex items-center gap-1.5">
                    <Badge size="sm" variant="success">{t('Active')}</Badge>
                    <CheckIcon aria-hidden className="size-4 text-foreground" />
                  </span>
                ) : undefined}
                onClick={() => { if (!selected) setMoving(kind) }}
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
            <StoreHint row={row} />
          </div>
        </SettingsNote>
        {inUse === 'keychain' ? (
          <SettingsRow
            title={t('Recovery key')}
            icon={<ShieldCheckIcon />}
            description={desktopPlatform() === 'linux'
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
        <RestoreRecoveryKeyDialog open={restoringKey} onClose={() => setRestoringKey(false)}
          onRestored={() => { setRestoringKey(false); reload() }} />
      </SettingsSection>
    </Spotlight>
  )
}
