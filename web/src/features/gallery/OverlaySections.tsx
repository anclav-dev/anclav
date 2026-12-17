import { CopyIcon, EllipsisIcon, LayersIcon, PencilIcon, TrashIcon } from 'lucide-react'

import { Button, IconButton } from '~/shared/ui/button'
import {
  Dialog,
  DialogClose,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
  DialogTrigger,
} from '~/shared/ui/dialog'
import { HeaderControls } from '~/shared/ui/header-controls'
import { Input } from '~/shared/ui/input'
import { Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'

import { Section, Specimen } from './Specimen'

const DIALOGS = [
  { className: 'max-w-dialog-sm', label: 'snug (sm)', fixedHeight: false, lines: 2 },
  { className: 'max-w-dialog-md dialog-h-sm', label: 'fixed md × sm', fixedHeight: true, lines: 24 },
  { className: 'max-w-dialog-lg dialog-h-md', label: 'fixed lg × md', fixedHeight: true, lines: 24 },
  { className: 'max-w-dialog-xl dialog-h-lg', label: 'fixed xl × lg', fixedHeight: true, lines: 24 },
] as const

export function DialogSection() {
  return (
    <Section title="Dialog" hint="Content-hugging by default (capped by --dialog-height); scrollable inspectors opt into fixedHeight">
      <Specimen label="sizes">
        {DIALOGS.map(d => (
          <Dialog key={d.label}>
            <DialogTrigger render={<Button variant="outline" />}>{d.label}</DialogTrigger>
            <DialogPopup fixedHeight={d.fixedHeight} className={d.className}>
              <DialogHeader>
                <DialogTitle>Rename profile</DialogTitle>
                <DialogDescription>Dialog {d.label}</DialogDescription>
              </DialogHeader>
              <DialogPanel>
                <Input defaultValue="work-laptop" aria-label="Name" />
                {Array.from({ length: d.lines }, (_, i) => (
                  <p key={i} className="text-sm text-muted-foreground">
                    Line {i + 1} of content that scrolls inside the dialog.
                  </p>
                ))}
              </DialogPanel>
              <DialogFooter>
                <DialogClose render={<Button variant="ghost" />}>Cancel</DialogClose>
                <DialogClose render={<Button />}>Save</DialogClose>
              </DialogFooter>
            </DialogPopup>
          </Dialog>
        ))}
      </Specimen>
    </Section>
  )
}

export function MenuSection() {
  return (
    <Section title="Menu">
      <Specimen label="row menu">
        <Menu>
          <MenuTrigger render={<IconButton label="More actions" />}>
            <EllipsisIcon aria-hidden />
          </MenuTrigger>
          <MenuPopup>
            <MenuGroup>
              <MenuGroupLabel>Profile</MenuGroupLabel>
              <MenuItem>
                <PencilIcon aria-hidden />
                Rename
              </MenuItem>
              <MenuItem>
                <CopyIcon aria-hidden />
                Duplicate
              </MenuItem>
              <MenuItem disabled>Export (disabled)</MenuItem>
            </MenuGroup>
            <MenuSeparator />
            <MenuItem variant="destructive">
              <TrashIcon aria-hidden />
              Remove
            </MenuItem>
          </MenuPopup>
        </Menu>
        <Menu>
          <MenuTrigger render={<Button variant="outline" />}>Open menu</MenuTrigger>
          <MenuPopup>
            <MenuItem>First</MenuItem>
            <MenuItem>Second</MenuItem>
          </MenuPopup>
        </Menu>
      </Specimen>
    </Section>
  )
}

const noop = () => {}

export function HeaderControlsSection() {
  return (
    <Section title="Window and panel controls" hint="Minimize keeps a window running, Expand and Collapse resize a panel, Close closes it and is always last">
      <Specimen label="window">
        <HeaderControls divided minimize={{ onMinimize: noop }} onClose={noop}>
          <IconButton label="Switch browser window"><LayersIcon aria-hidden /></IconButton>
        </HeaderControls>
      </Specimen>
      <Specimen label="panel">
        <HeaderControls expand={{ expanded: false, onToggle: noop }} onClose={noop} />
        <HeaderControls expand={{ expanded: true, onToggle: noop }} onClose={noop} />
      </Specimen>
      <Specimen label="full view">
        <HeaderControls onClose={noop}>
          <Button size="xs" variant="outline">Check now</Button>
        </HeaderControls>
      </Specimen>
    </Section>
  )
}
