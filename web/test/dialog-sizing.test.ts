/* Dialog sizing: default `DialogPopup` and `AlertDialogPopup` hug their content
   snugly (`max-h-[...]`), while scrollable inspectors opt into `fixedHeight`
   (`h-[...]`) explicitly. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, waitFor } from './render.ts'
import {
  AlertDialog, AlertDialogDescription, AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '../src/shared/ui/alert-dialog.tsx'
import {
  Dialog, DialogAction, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '../src/shared/ui/dialog.tsx'
import { Input } from '../src/shared/ui/input.tsx'
import { DIALOG_FIXED_SIZE_CLASS, DIALOG_MAX_SIZE_CLASS } from '../src/shared/ui/dialog-styles.ts'

describe('dialog sizing', () => {
  it('hugs content snugly by default without forcing fixed height', async () => {
    await act(async () => {
      renderUi(
        h(Dialog, { open: true },
          h(DialogPopup, { className: 'max-w-dialog-md dialog-h-lg' },
            h(DialogHeader, null, h(DialogTitle, null, 'Form dialog')),
            h(DialogPanel, null, 'Body'),
            h(DialogFooter, null, 'Actions'),
          ),
        ),
      )
    })
    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup, 'dialog popup renders')
    assert.equal(popup.hasAttribute('data-fixed-height'), false)
    assert.equal(popup.classList.contains(DIALOG_MAX_SIZE_CLASS), true, 'caps height without forcing it')
    assert.equal(popup.classList.contains(DIALOG_FIXED_SIZE_CLASS), false, 'does not force fixed height')
  })

  it('opts into steady fixed height when fixedHeight is set', async () => {
    await act(async () => {
      renderUi(
        h(Dialog, { open: true },
          h(DialogPopup, { fixedHeight: true, className: 'max-w-dialog-lg dialog-h-lg' },
            h(DialogHeader, null, h(DialogTitle, null, 'Log dialog')),
            h(DialogPanel, null, 'Rows'),
            h(DialogFooter, null, 'Close'),
          ),
        ),
      )
    })
    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup, 'dialog popup renders')
    assert.equal(popup.getAttribute('data-fixed-height'), 'true')
    assert.equal(popup.classList.contains(DIALOG_FIXED_SIZE_CLASS), true, 'uses fixed height class')
    assert.equal(popup.classList.contains(DIALOG_MAX_SIZE_CLASS), false)
  })

  it('hugs content snugly in AlertDialogPopup', async () => {
    await act(async () => {
      renderUi(
        h(AlertDialog, { open: true },
          h(AlertDialogPopup, null,
            h(AlertDialogHeader, null,
              h(AlertDialogTitle, null, 'Confirm?'),
              h(AlertDialogDescription, null, 'Short description.'),
            ),
          ),
        ),
      )
    })
    const popup = document.querySelector<HTMLElement>('[data-slot="alert-dialog-popup"]')
    assert.ok(popup, 'alert dialog popup renders')
    assert.equal(popup.classList.contains(DIALOG_MAX_SIZE_CLASS), true, 'alert dialog caps height snugly')
    assert.equal(popup.classList.contains(DIALOG_FIXED_SIZE_CLASS), false)
    assert.equal(popup.classList.contains('dialog-h-xs'), false, 'no forced fixed xs height')
    assert.equal(popup.getAttribute('tabindex'), '-1')
  })

  it('preserves autoFocus inputs when present', async () => {
    await act(async () => {
      renderUi(
        h(Dialog, { open: true },
          h(DialogPopup, null,
            h(DialogHeader, null, h(DialogTitle, null, 'Search')),
            h(DialogPanel, null, h(Input, { autoFocus: true, 'aria-label': 'Query' })),
          ),
        ),
      )
    })
    const input = document.querySelector<HTMLInputElement>('input[aria-label="Query"]')
    assert.ok(input)
    await new Promise(r => setTimeout(r, 30))
    assert.equal(document.activeElement === input, true, 'autoFocus descendant keeps focus')
  })

  it('focuses explicit DialogAction when present', async () => {
    await act(async () => {
      renderUi(
        h(Dialog, { open: true },
          h(DialogPopup, null,
            h(DialogHeader, null, h(DialogTitle, null, 'Prompt')),
            h(DialogFooter, null, h(DialogAction, null, 'Safe choice')),
          ),
        ),
      )
    })
    const actionBtn = document.querySelector<HTMLButtonElement>('[data-slot="dialog-action"]')
    assert.ok(actionBtn)
    await waitFor(() => assert.equal(document.activeElement === actionBtn, true))
  })
})
