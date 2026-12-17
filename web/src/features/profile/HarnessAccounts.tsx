/* Several accounts of a harness in one profile (ADR 0037), on its «Access»
   row: the account in use names the status line and opens a small menu
   (switching, adding, renaming, signing out of all); «Sign out» beside the
   row signs out of the account in use. Each account is the tool's own folder
   in the machine; new sessions take the one in use, running ones keep
   theirs. The names are the person's and stay on this computer. */
import { useState } from 'react'
import { ChevronDownIcon } from 'lucide-react'

import type { HarnessAccountSet, HarnessRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Hint } from '~/shared/ui/hint'
import { Input } from '~/shared/ui/input'
import { Menu, MenuItem, MenuPopup, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  ACCOUNTS_MAX, type AccountsAsked, accountName, accountsPart, type ChangeAccounts, leaveHint, nextAccountName,
  SLOT_NAME_MAX,
} from './account-words'
import type { Work } from './providers-work'

/** The account in use, as the start of the «Access» status line: its name
 *  opens the menu of the harness's accounts. */
export function AccountSwitcher({ h, set, work, signedIn, change, ask }: {
  h: HarnessRow
  set: HarnessAccountSet
  work: Work
  /** Whether the account in use is signed in. */
  signedIn: boolean
  change: ChangeAccounts
  ask: (asked: AccountsAsked) => void
}) {
  const active = set.slots.find(s => s.id === set.active)
  const full = set.slots.length >= ACCOUNTS_MAX
  return (
    <Menu>
      <Hint wrap text={t('Switch accounts; sessions already running keep theirs')}>
        <MenuTrigger disabled={work.busy !== null} render={<InlineButton />}>
          {work.busy === accountsPart(h) ? <Spinner /> : null}
          <span className="max-w-32 truncate"><VisibleText text={active?.name ?? ''} /></span>
          <ChevronDownIcon aria-hidden className="size-3.5" />
        </MenuTrigger>
      </Hint>
      <MenuPopup align="start">
        <MenuRadioGroup value={set.active}
          onValueChange={v => { if (typeof v === 'number' && v !== set.active) void change({ do: 'switch', slot: v }) }}>
          {set.slots.map(s => (
            <MenuRadioItem key={s.id} value={s.id}>
              <span className="block truncate"><VisibleText text={s.name} /></span>
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
        <MenuSeparator />
        <MenuItem disabled={full} onClick={() => ask('add')}
          hint={full ? t('At most {count} accounts per agent', { count: ACCOUNTS_MAX }) : undefined}>
          {t('Add account…')}
        </MenuItem>
        <MenuItem onClick={() => ask('rename')}>{t('Rename this account…')}</MenuItem>
        <MenuSeparator />
        {signedIn ? null : (
          <MenuItem variant="destructive" onClick={() => ask('leave')} hint={leaveHint(set)}>
            {t('Sign out of this account')}
          </MenuItem>
        )}
        <MenuItem variant="destructive" onClick={() => ask('leaveAll')}
          hint={t('Signs out of the first and removes the others with their history')}>
          {t('Sign out of all accounts')}
        </MenuItem>
      </MenuPopup>
    </Menu>
  )
}

/** «Add account» beside «Sign out» for a harness signed in to one account. */
export function AddAccountButton({ work, ask }: { work: Work; ask: (asked: AccountsAsked) => void }) {
  return (
    <Hint wrap text={t('Another sign-in for this agent')}>
      <Button size="xs" variant="outline" disabled={work.busy !== null} onClick={() => ask('add')}>
        {t('Add account')}
      </Button>
    </Hint>
  )
}

/** The dialogs the «Access» row asks for: naming, renaming and the sign-outs. */
export function AccountDialogs({ h, work, asked, change, onClose, onAdded, onSignOut }: {
  h: HarnessRow
  work: Work
  asked: AccountsAsked | null
  change: ChangeAccounts
  onClose: () => void
  /** Runs the new account's sign-in in the terminal. */
  onAdded: () => void
  /** The sign-out of a harness with one account. */
  onSignOut: () => void
}) {
  const set = h.accounts ?? null
  const active = set?.slots.find(s => s.id === set.active)
  const next = set?.slots.find(s => s.id !== set.active)
  return (
    <>
      <AccountNameDialog open={asked === 'add' || asked === 'rename'} h={h} work={work}
        renaming={asked === 'rename' ? active?.name ?? '' : null}
        onClose={onClose}
        onSubmit={async names => {
          const ok = names.rename !== undefined
            ? await change({ do: 'rename', slot: set?.active ?? 1, name: names.rename })
            : await change({ do: 'add', first: names.first ?? accountName(1), name: names.name ?? '' })
          if (ok && names.rename === undefined) onAdded()
          return ok
        }} />
      <ConfirmDialog open={asked === 'signOut'} title={t('Sign out of {tool}?', { tool: h.title })} action={t('Sign out')}
        destructive onClose={onClose} onConfirm={onSignOut}>
        {t('{tool} forgets its sign-in in this machine. To use it again, sign in once more.', { tool: h.title })}
      </ConfirmDialog>
      <ConfirmDialog open={asked === 'leave'} title={<VisibleText text={t('Sign out of {name}?', { name: active?.name ?? '' })} />}
        action={t('Sign out')} destructive onClose={onClose}
        onConfirm={() => { void change({ do: 'leave', all: false }) }}>
        <VisibleText text={active?.id === 1
          ? t('{tool} signs out of {name}; its history and settings stay. New sessions use {next}.',
            { tool: h.title, name: active.name, next: next?.name ?? '' })
          : t('{name} is removed with its history and settings. New sessions use {next}.',
            { name: active?.name ?? '', next: next?.name ?? '' })} />
      </ConfirmDialog>
      <ConfirmDialog open={asked === 'leaveAll'} title={t('Sign out of all accounts of {tool}?', { tool: h.title })}
        action={t('Sign out of all')} destructive onClose={onClose}
        onConfirm={() => { void change({ do: 'leave', all: true }) }}>
        {t('{tool} signs out of its first account and removes the others with their history and settings. To use it again, sign in once more.', { tool: h.title })}
      </ConfirmDialog>
    </>
  )
}

type Names = { first?: string; name?: string; rename?: string }

/** Names a new account (and, the first time, the current one), or renames
 *  the one in use; fixed size. Only adding says that accounts of one profile
 *  can be linked. */
function AccountNameDialog({ open, h, work, renaming, onClose, onSubmit }: {
  open: boolean
  h: HarnessRow
  work: Work
  /** The name being changed; null: a new account. */
  renaming: string | null
  onClose: () => void
  onSubmit: (names: Names) => Promise<boolean>
}) {
  const first = !h.accounts && renaming === null
  const [names, setNames] = useState<Names>({})
  const [shownFor, setShownFor] = useState<string | null>(null)
  const key = open ? `${renaming ?? 'new'}:${h.accounts?.slots.length ?? 0}` : null
  if (key !== shownFor) {
    setShownFor(key)
    setNames(renaming !== null ? { rename: renaming }
      : { first: accountName(1), name: nextAccountName(h.accounts ?? null) })
  }
  const busy = work.busy === accountsPart(h)
  const filled = Object.values(names).every(v => (v ?? '').trim().length > 0)
  const submit = () => {
    if (!filled || busy) return
    void onSubmit(names).then(ok => { if (ok) onClose() })
  }
  const field = (label: string, which: keyof Names) => (
    <SettingsField label={label}>
      <Input value={names[which] ?? ''} maxLength={SLOT_NAME_MAX} disabled={busy} autoFocus={which !== 'first'}
        onChange={e => { const v = e.currentTarget.value; setNames(n => ({ ...n, [which]: v })) }}
        onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) submit() }} />
    </SettingsField>
  )
  return (
    <Dialog open={open} onOpenChange={next => { if (!next && !busy) onClose() }}>
      <DialogPopup className="max-w-dialog-sm dialog-h-sm" fixedHeight>
        <DialogHeader>
          <DialogTitle>{renaming !== null ? t('Rename account') : t('Add an account to {tool}', { tool: h.title })}</DialogTitle>
          {renaming === null ? (
            <DialogDescription>
              {t('Accounts in one profile share its network exit, browser and machine, so the services can link them. For separate identities, use separate profiles.')}
            </DialogDescription>
          ) : null}
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-3">
            {first ? field(t('Name of the current account'), 'first') : null}
            {renaming !== null ? field(t('Name'), 'rename') : field(t('Name of the new account'), 'name')}
            {renaming === null ? (
              <p className="text-2xs text-muted-foreground">
                {t('New sessions use the new account: sign in to it in the terminal. Sessions already running keep theirs.')}
              </p>
            ) : null}
            {work.failed(accountsPart(h))}
          </div>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={busy} />}>{t('Cancel')}</DialogClose>
          <Button disabled={!filled || busy} onClick={submit}>
            {busy ? <Spinner /> : null}
            {renaming !== null ? t('Rename') : t('Add and sign in')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
