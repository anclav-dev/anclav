/* Whether a modal dialog (`Dialog` / `AlertDialog`) is currently open in this
   document, so global and profile keyboard shortcuts never fire behind it. */

const OPEN_MODAL_SELECTOR = [
  '[data-slot="dialog-popup"]:not([data-closed]):not([hidden])',
  '[data-slot="alert-dialog-popup"]:not([data-closed]):not([hidden])',
  '[role="dialog"]:not([data-closed]):not([hidden]):not([data-slot="toast"]):not([data-slot="popover-popup"]):not([data-slot="combobox-popup"]):not([data-profile-settings-panel])',
  '[role="alertdialog"]:not([data-closed]):not([hidden]):not([data-slot="toast"])',
].join(', ')

export function hasOpenModal(root: Pick<Document, 'querySelector'> = document): boolean {
  return root.querySelector(OPEN_MODAL_SELECTOR) !== null
}
