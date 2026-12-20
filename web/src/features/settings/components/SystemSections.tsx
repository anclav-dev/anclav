/* Settings → Keyboard (veil's `KeybindingsSettingsPanel`; the rebindings are
   the core's) and Connection log (kept in the data directory). */
import { useEffect, useState } from 'react'
import {
  Columns2Icon, CompassIcon, DatabaseIcon, EraserIcon, FolderTreeIcon, HistoryIcon, KeyboardIcon,
  ListOrderedIcon, LockIcon, Maximize2Icon, PanelLeftIcon, PanelRightIcon, PlusIcon, PowerIcon, SearchIcon,
  Settings2Icon, SettingsIcon, ShieldCheckIcon, SquareTerminalIcon, TerminalIcon, XIcon, type LucideIcon,
} from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { panicLockSummary } from '~/shared/secret-store-words'
import {
  KEY_ACTIONS, SCOPE_LABEL, conflicts, fixedKeysOf, isMacPlatform, rebind, reservedBySystem, shortcutLabel, shortcutOfEvent, withBinding,
} from '~/shared/lib/keybindings'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { useKeybindings } from '~/shared/lib/use-keybindings'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Kbd } from '~/shared/ui/kbd'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingResetButton, SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spotlight } from '~/shared/ui/spotlight'
import { StatusLine } from '~/shared/ui/status-line'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { showToast } from '~/shared/ui/toast'
import { showError } from '~/shared/ui/error-toast'
import { Hint } from '~/shared/ui/hint'
import { MIB, sizeText } from '~/shared/format'

/** Each action's icon, as its row leads with one (DESIGN §7). */
const ICON: Record<string, LucideIcon> = {
  'sidebar.toggle': PanelLeftIcon,
  'settings.open': SettingsIcon,
  'profile.new': PlusIcon,
  'switcher.open': SearchIcon,
  'app.lockAll': LockIcon,
  'profile.nth': ListOrderedIcon,
  'machine.toggle': PowerIcon,
  'profile.settings': Settings2Icon,
  'panel.toggle': PanelRightIcon,
  'panel.expand': Maximize2Icon,
  'panes.split': Columns2Icon,
  'terminal.show': TerminalIcon,
  'terminal.open': SquareTerminalIcon,
  'files.show': FolderTreeIcon,
  'browser.show': CompassIcon,
  'pane.close': XIcon,
}

/** «⌘W» from «mod+w», «⌘1…9» from «mod+1…9». */
function fixedLabel(keys: string, mac: boolean): string {
  const [first, rest] = keys.split('…')
  return rest ? `${shortcutLabel(first, mac)}…${rest}` : shortcutLabel(first, mac)
}

export function KeyboardSettings() {
  const { overrides, bindings, save } = useKeybindings()
  const [capture, setCapture] = useState('')
  const mac = isMacPlatform()
  const clash = conflicts(bindings)
  const name = (id: string) => KEY_ACTIONS.find(a => a.id === id)?.label || id

  // Recording a shortcut: the next press (other than a single modifier) is
  // the new one; Esc — cancel, Backspace — «no shortcut».
  useEffect(() => {
    if (!capture) return
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      if (e.key === 'Escape' && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) { setCapture(''); return }
      if ((e.key === 'Backspace' || e.key === 'Delete') && !e.metaKey && !e.ctrlKey && !e.altKey) {
        save(withBinding(overrides, capture, ''))
        setCapture('')
        return
      }
      const value = shortcutOfEvent(e, mac)
      if (!value) return
      const done = rebind(overrides, capture, value, mac)
      if (done.refused) {
        showToast(t('{mac} is kept for «{name}»', { mac: shortcutLabel(value, mac), name: name(done.by) }))
        return
      }
      save(done.overrides)
      showToast(done.swapped.length
        ? t('Shortcut: {mac}; «{name}» takes the old one', { mac: shortcutLabel(value, mac), name: done.swapped.map(name).join('», «') })
        : t('Shortcut: {mac}', { mac: shortcutLabel(value, mac) }))
      setCapture('')
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [capture, overrides, save, mac])

  return (
    <SettingsSection
      headerAction={Object.keys(overrides).length ? (
        <Button size="xs" variant="ghost" onClick={() => { save({}); showToast(t('All shortcuts — default')) }}>
          {t('Reset all')}
        </Button>
      ) : null}>
      {KEY_ACTIONS.map(action => {
        const value = bindings[action.id]
        const own = overrides[action.id] !== undefined
        const recording = capture === action.id
        const Icon = ICON[action.id] ?? KeyboardIcon
        const row = (
          <SettingsRow key={action.id} data-keybinding-action={action.id} data-keybinding-capture={recording ? '' : undefined}
            title={action.label} icon={<Icon />}
            description={recording ? t('Press a new shortcut… Esc — cancel, Backspace — no shortcut.')
              : `${SCOPE_LABEL[action.scope]}${action.hint ? ` · ${action.hint}` : ''}`}
            status={clash[action.id] ? (
              <StatusLine tone="warn" headline={t('Clashes')}
                detail={t('with «{name}»: give one of them another shortcut', { name: clash[action.id].map(name).join('», «') })} />
            ) : mac && reservedBySystem(value) ? (
              <StatusLine tone="warn" headline={t('May not arrive')} detail={t('macOS keeps this shortcut for itself')} />
            ) : undefined}
            resetAction={own ? (
              <SettingResetButton ariaLabel={t('{label}: default', { label: action.label })}
                tooltip={t('Default: {mac}', { mac: shortcutLabel(action.default, mac) || t('no shortcut') })}
                onClick={() => save(withBinding(overrides, action.id, null))} />
            ) : null}
            control={action.fixed ? (
              <Hint wrap text={t('This shortcut is fixed and can\'t be changed')}>
                <Kbd className="min-w-10 justify-center">{fixedLabel(fixedKeysOf(action, mac), mac)}</Kbd>
              </Hint>
            ) : (
              <>
                {value ? <Kbd className="min-w-10 justify-center">{shortcutLabel(value, mac)}</Kbd>
                  : <span className="text-xs text-muted-foreground">{t('Not set')}</span>}
                <Button size="sm" variant={recording ? 'default' : 'outline'}
                  aria-label={recording ? undefined : t('Edit the shortcut «{name}»', { name: action.label })}
                  onClick={() => setCapture(recording ? '' : action.id)}>
                  {recording ? t('Waiting for keys…') : value ? t('Edit') : t('Set shortcut')}
                </Button>
              </>
            )} />
        )
        return action.id === 'app.lockAll' ? (
          <Spotlight key={action.id} target="settings:keybinding:lock-all" variant="row">
            {row}
          </Spotlight>
        ) : row
      })}
    </SettingsSection>
  )
}

const DAYS: SelectOption<string>[] = [1, 7, 30, 90].map(n => ({
  value: String(n),
  label: tn(n, { one: '{n} day', other: '{n} days' }),
}))

const LOG_FILE_MIBS = [1, 5, 10, 25, 50, 100, 250] as const

function logSizeOption(mib: number): SelectOption<string> {
  return {
    value: String(mib),
    label: t('{size} per machine', { size: sizeText(mib * 2 * MIB) }),
  }
}

/** Privacy settings: panic lock, upload metadata stripping, and connection log retention/size. */
export function PrivacySettings({ value, onChange, onOpenShortcut }: {
  value: AppSettings['privacy']
  onChange: (s: AppSettings) => void
  onOpenShortcut?: () => void
}) {
  const { state: profilesState } = useProfiles()
  const { bindings } = useKeybindings()
  const mac = isMacPlatform()
  const lockShortcut = bindings['app.lockAll'] ?? ''
  const [clearing, setClearing] = useState(false)
  const [confirmLock, setConfirmLock] = useState(false)
  const [locking, setLocking] = useState(false)
  const [pendingStrip, setPendingStrip] = useState<boolean | null>(null)
  const failed = (e: unknown) => showError(e)
  const strip = pendingStrip ?? value.stripUploadMetadata
  const runningLocal = profilesState.status === 'ready'
    ? profilesState.profiles.some(p => p.location !== 'server' && (p.state === 'running' || p.state === 'starting'))
    : false
  const openLockShortcut = () => {
    requestSpotlight('settings:keybinding:lock-all')
    if (onOpenShortcut) onOpenShortcut()
    else window.location.hash = '#settings/keyboard'
  }
  const runPanicLock = () => {
    if (locking) return
    setLocking(true)
    api.panicLockAll().then(res => {
      showToast(panicLockSummary(res), res.errors.length > 0 ? 'error' : 'success')
    }, failed).finally(() => setLocking(false))
  }
  const toggleStrip = (next: boolean) => {
    setPendingStrip(next)
    api.setStripUploadMetadata(next).then(s => { setPendingStrip(null); onChange(s) }, e => { setPendingStrip(null); failed(e) })
  }
  const days = DAYS.some(d => d.value === String(value.keepDays))
    ? DAYS
    : [...DAYS, { value: String(value.keepDays), label: tn(value.keepDays, { one: '{n} day', other: '{n} days' }) }]
  const presetSizes = LOG_FILE_MIBS.map(logSizeOption)
  const logSizes = presetSizes.some(o => o.value === String(value.fileMib))
    ? presetSizes
    : [...presetSizes, logSizeOption(value.fileMib)]
  return (
    <SettingsSection title={t('Privacy')} icon={<ShieldCheckIcon aria-hidden />}>
      <SettingsRow title={t('Lock all machines')} icon={<LockIcon />}
        description={t('Immediately stops all running local machines, closes their windows, locks every encrypted disk, and clears cached vault keys from memory.')}
        control={(
          <>
            <Button
              size="xs"
              variant="ghost-muted"
              data-panic-lock-shortcut
              aria-label={lockShortcut ? t('Edit the shortcut «{name}»', { name: t('Lock all machines') }) : undefined}
              onClick={openLockShortcut}
            >
              <KeyboardIcon aria-hidden />
              {lockShortcut ? <Kbd>{shortcutLabel(lockShortcut, mac)}</Kbd> : <span>{t('Set shortcut')}</span>}
            </Button>
            <Button size="xs" variant="destructive-outline" disabled={locking}
              onClick={() => { if (runningLocal) setConfirmLock(true); else runPanicLock() }}>
              {locking ? <Spinner /> : null}
              {locking ? t('Locking all…') : t('Lock all')}
            </Button>
          </>
        )} />
      <SettingsRow title={t('Strip metadata on upload')} icon={<EraserIcon />}
        description={t('Removes EXIF, GPS, comments, and Office author fields from JPEG, PNG, and Office files copied into a machine. Files on this computer are untouched.')}
        control={<Switch aria-label={t('Strip metadata on upload')} checked={strip}
          onCheckedChange={v => toggleStrip(Boolean(v))} />} />
      <SettingsRow title={t('Keep the connection log')} icon={<HistoryIcon />}
        description={t('Which hosts each machine reached and when; never what it sent.')}
        control={<OptionSelect label={t('Keep the connection log')} className="w-48" value={String(value.keepDays)}
          options={days} onChange={v => { api.setLogDays(Number(v)).then(onChange, failed) }} />} />
      <SettingsRow title={t('Log size limit')} icon={<DatabaseIcon />}
        description={t('The oldest entries go first when the log reaches it.')}
        control={<OptionSelect label={t('Log size limit')} className="w-48" value={String(value.fileMib)}
          options={logSizes} onChange={v => { api.setLogFileMib(Number(v)).then(onChange, failed) }} />} />
      <SettingsFooter>
        <span className="text-xs text-muted-foreground">
          {t('{used} used', { used: sizeText(value.usedMib * MIB) })}
        </span>
        <Button size="xs" variant="destructive-outline" onClick={() => setClearing(true)}>{t('Clear logs…')}</Button>
      </SettingsFooter>
      <ConfirmDialog open={clearing} title={t('Clear the connection logs?')} action={t('Clear logs')} destructive
        onClose={() => setClearing(false)}
        onConfirm={() => { api.clearLogs().then(next => { onChange(next); showToast(t('Logs cleared')) }, failed) }}>
        {t('Every machine’s connection log is deleted. Machines keep running.')}
      </ConfirmDialog>
      <ConfirmDialog open={confirmLock} title={t('Lock all machines?')} action={t('Lock all')} destructive
        onClose={() => setConfirmLock(false)}
        onConfirm={runPanicLock}>
        {t('Stops all running local machines, closes their windows, locks encrypted disks, and clears cached vault keys.')}
      </ConfirmDialog>
    </SettingsSection>
  )
}
