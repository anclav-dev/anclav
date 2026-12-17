/* Per-profile «Customize hub» modal dialog opened from `ProfileMenu ⋯`:
   3 clean 1-line native pill `Switch` rows updating `ControlHub` live, plus
   «Reset to default» and «Done». Zero drag-and-drop bloat. */
import { RotateCcwIcon } from 'lucide-react'

import {
  defaultHubLayout, resetHubLayout, setHubBlock, useHubLayout,
  type HubBlockKey, type HubLayoutProfileInput,
} from '~/shared/hub-layout-store'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Switch } from '~/shared/ui/switch'

type BlockRow = {
  key: HubBlockKey
  title: string
  description: string
  checked: boolean
  onChange: (next: boolean) => void
}

export function CustomizeHubDialog({
  open,
  profile,
  onOpenChange,
}: {
  open: boolean
  profile: HubLayoutProfileInput
  onOpenChange: (open: boolean) => void
}) {
  const layout = useHubLayout(profile)
  const defaults = defaultHubLayout(profile)

  const toggleBlock = (block: HubBlockKey, next: boolean) => {
    setHubBlock(profile.id, block, next === defaults[block] ? undefined : next)
  }

  const rows: BlockRow[] = [
    {
      key: 'projects',
      title: t('Projects'),
      description: t('Synced folders and the bridge to this computer'),
      checked: layout.projects,
      onChange: next => toggleBlock('projects', next),
    },
    {
      key: 'isolatedBrowser',
      title: t('Browser'),
      description: t('Quick launch, Vault & session transfer bar'),
      checked: layout.isolatedBrowser,
      onChange: next => toggleBlock('isolatedBrowser', next),
    },
    {
      key: 'connectedModules',
      title: t('Connected modules'),
      description: t('Active module status list'),
      checked: layout.connectedModules,
      onChange: next => toggleBlock('connectedModules', next),
    },
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t('Customize hub')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <div data-customize-hub className="divide-y divide-border/60 border-y border-border/60">
            {rows.map(row => (
              <div
                key={row.key}
                data-hub-block-row={row.key}
                className="flex items-center justify-between gap-4 py-2.5"
              >
                <div className="min-w-0">
                  <div className="text-sm font-medium text-foreground">{row.title}</div>
                  <div className="text-xs text-muted-foreground">{row.description}</div>
                </div>
                <Switch
                  size="sm"
                  aria-label={row.title}
                  checked={row.checked}
                  onCheckedChange={row.onChange}
                />
              </div>
            ))}
          </div>
        </DialogPanel>
        <DialogFooter className="sm:items-center sm:justify-between">
          <Button
            size="sm"
            variant="ghost-muted"
            disabled={!layout.hasOverrides}
            onClick={() => resetHubLayout(profile.id)}
          >
            <RotateCcwIcon aria-hidden />
            <span>{t('Reset to default')}</span>
          </Button>
          <DialogClose render={<Button size="sm" variant="default" />}>
            {t('Done')}
          </DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
