/* The gallery's display and feedback pieces carried over from veil: alerts
   and status lines, the empty state, toasts, key caps, chips and closable
   tabs, folds, facts and code, avatars and progress, a table, a popover, the
   confirmation, the right-click menu and the folded sidebar rail. */
import { useRef, useState } from 'react'
import { BoxIcon, BoxesIcon, FileIcon, HouseIcon, InboxIcon, SettingsIcon } from 'lucide-react'

import { SidebarRail } from '~/features/sidebar-rail'
import { Alert, AlertAction, AlertDescription, AlertTitle } from '~/shared/ui/alert'
import { AnimatedHeight } from '~/shared/ui/animated-height'
import { Button } from '~/shared/ui/button'
import { Chip } from '~/shared/ui/chip'
import { ClosableTab } from '~/shared/ui/closable-tab'
import { CommandBlock, InlineCode } from '~/shared/ui/code'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { useContextItems } from '~/shared/ui/context-menu'
import { Avatar, ProgressBar } from '~/shared/ui/dot'
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '~/shared/ui/empty'
import { FactRow } from '~/shared/ui/fact-row'
import { Fold } from '~/shared/ui/fold'
import { Kbd, KbdGroup } from '~/shared/ui/kbd'
import { Popover, PopoverPopup, PopoverTitle, PopoverTrigger } from '~/shared/ui/popover'
import { StatusLine } from '~/shared/ui/status-line'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '~/shared/ui/table'
import { showToast } from '~/shared/ui/toast'
import { WordmarkButton } from '~/shared/ui/wordmark'

import { Section, Specimen } from './Specimen'

export function AlertsSection() {
  return (
    <Section title="Alert and status line">
      {(['default', 'info', 'success', 'warning', 'error'] as const).map(variant => (
        <Alert key={variant} variant={variant}>
          <AlertTitle>{variant}</AlertTitle>
          <AlertDescription>One or two sentences about what happened and what to do.</AlertDescription>
          <AlertAction>
            <Button size="xs" variant="outline">Retry</Button>
          </AlertAction>
        </Alert>
      ))}
      <Specimen label="status line">
        <StatusLine tone="ok" headline="Works" detail="checked 2 min ago" />
        <StatusLine tone="warn" headline="Not answering" detail="the proxy times out" />
        <StatusLine tone="bad" headline="Error" detail="disk is full" />
      </Specimen>
    </Section>
  )
}

export function EmptyAndToastSection() {
  return (
    <Section title="Empty state, toast, keys">
      <Empty className="rounded-lg border border-border/60">
        <EmptyHeader>
          <EmptyMedia variant="icon"><InboxIcon /></EmptyMedia>
          <EmptyTitle>Nothing found</EmptyTitle>
          <EmptyDescription>No connection matches the filter.</EmptyDescription>
        </EmptyHeader>
      </Empty>
      <Specimen label="toast">
        <Button variant="outline" onClick={() => showToast('Saved')}>Plain</Button>
        <Button variant="outline" onClick={() => showToast('Profile started', 'success')}>Success</Button>
        <Button variant="outline" onClick={() => showToast('Could not start', 'error')}>Error</Button>
      </Specimen>
      <Specimen label="kbd">
        <Kbd>⌘B</Kbd>
        <KbdGroup><Kbd>⌘</Kbd><Kbd>,</Kbd></KbdGroup>
      </Specimen>
    </Section>
  )
}

export function ChipsSection() {
  const [tabs, setTabs] = useState(['main.rs', 'lib.rs'])
  const [active, setActive] = useState('main.rs')
  return (
    <Section title="Chips and closable tabs">
      <Specimen label="chip">
        <Chip icon={<FileIcon className="size-3" />} removeLabel="Remove" onRemove={() => {}}>notes.md</Chip>
        <Chip mono note="read only" removeLabel="Remove" onRemove={() => {}}>~/.ssh/config</Chip>
      </Specimen>
      <Specimen label="closable tab">
        {(['chip', 'editor'] as const).map(look => (
          <div key={look} role="tablist" aria-label={look} className="flex items-center gap-1">
            {tabs.map(tab => (
              <ClosableTab key={tab} look={look} active={tab === active} closeLabel={`Close ${tab}`}
                onActivate={() => setActive(tab)} onClose={() => setTabs(all => all.filter(x => x !== tab))}>
                <FileIcon className="size-3.5" />
                {tab}
              </ClosableTab>
            ))}
          </div>
        ))}
      </Specimen>
    </Section>
  )
}

export function FactsSection() {
  const [more, setMore] = useState(false)
  return (
    <Section title="Facts, code, folds, progress">
      <div className="flex w-full max-w-md flex-col gap-1">
        <FactRow label="Host name" mono>vm-3a91c2</FactRow>
        <FactRow label="Kernel">Linux 6.12.48</FactRow>
      </div>
      <Specimen label="code">
        <span className="text-sm">Run <InlineCode>ssh client-a</InlineCode> from any app.</span>
      </Specimen>
      <Specimen label="command">
        <div className="w-80"><CommandBlock command="Include ~/.anclav/ssh_config" /></div>
      </Specimen>
      <Specimen label="fold">
        <Fold title="Details">The raw error text lives under a fold.</Fold>
      </Specimen>
      <Specimen label="animated height">
        <div className="w-80">
          <Button size="xs" variant="outline" onClick={() => setMore(v => !v)}>{more ? 'Less' : 'More'}</Button>
          <AnimatedHeight>
            <p className="pt-2 text-xs text-muted-foreground">
              {more ? 'A longer text that grows the box smoothly, then shrinks it back. '.repeat(4) : 'A short text.'}
            </p>
          </AnimatedHeight>
        </div>
      </Specimen>
      <Specimen label="avatar / progress">
        <Avatar>e</Avatar>
        <ProgressBar value={64} label="Disk used" className="w-48" />
      </Specimen>
    </Section>
  )
}

export function TableSection() {
  return (
    <Section title="Table">
      <Table>
        <TableHeader>
          <TableRow><TableHead>Host</TableHead><TableHead>Port</TableHead><TableHead>Bytes</TableHead></TableRow>
        </TableHeader>
        <TableBody>
          <TableRow><TableCell>api.anthropic.com</TableCell><TableCell>443</TableCell><TableCell>47 KB</TableCell></TableRow>
          <TableRow><TableCell>deb.debian.org</TableCell><TableCell>80</TableCell><TableCell>8.7 MB</TableCell></TableRow>
        </TableBody>
      </Table>
    </Section>
  )
}

export function PopupsSection() {
  const [confirm, setConfirm] = useState(false)
  const area = useRef<HTMLDivElement>(null)
  useContextItems(area, () => [
    { label: 'Open', run: () => showToast('Open') },
    { label: 'Rename', shortcut: '⌘R', run: () => showToast('Rename') },
    'sep',
    { label: 'Delete', danger: true, run: () => showToast('Delete') },
  ])
  return (
    <Section title="Popover, confirmation, right click">
      <Specimen label="popover">
        <Popover>
          <PopoverTrigger render={<Button variant="outline" />}>Open popover</PopoverTrigger>
          <PopoverPopup className="w-64">
            <PopoverTitle>Popover</PopoverTitle>
            <p className="text-xs text-muted-foreground">A small surface for a few controls.</p>
          </PopoverPopup>
        </Popover>
      </Specimen>
      <Specimen label="confirm">
        <Button variant="destructive-outline" onClick={() => setConfirm(true)}>Delete…</Button>
        <ConfirmDialog open={confirm} title="Delete the profile?" action="Delete profile" destructive
          onClose={() => setConfirm(false)} onConfirm={() => showToast('Deleted')}>
          Its machine, disk and keys are removed.
        </ConfirmDialog>
      </Specimen>
      <Specimen label="right click">
        <div ref={area} className="flex h-16 w-80 items-center justify-center rounded-md border border-dashed border-border text-xs text-muted-foreground">
          Right-click here: this place's own menu
        </div>
      </Specimen>
    </Section>
  )
}

export function RailSection() {
  return (
    <Section title="Sidebar rail" hint="The sidebar folded to icons (Settings on a window up to 1440 px)">
      <div data-app-sidebar className="h-96 w-14 rounded-lg bg-sidebar">
        <SidebarRail home={<WordmarkButton markOnly label="Home" onClick={() => {}} />} onUnfold={() => {}}
          items={[
            { label: 'Overview', icon: <HouseIcon aria-hidden />, active: true, onClick: () => {} },
            { label: 'Settings', icon: <SettingsIcon aria-hidden />, onClick: () => {} },
          ]}
          list={{ label: 'Profiles', icon: <BoxesIcon aria-hidden /> }}
          account={<Avatar aria-hidden><BoxIcon className="size-3.5" /></Avatar>} />
      </div>
    </Section>
  )
}
