const DIALOG_BACKDROP_BASE_CLASS =
  "fixed inset-0 z-dialog transition-opacity duration-surface ease-out data-ending-style:duration-hover data-ending-style:opacity-0 data-starting-style:opacity-0 motion-reduce:transition-none";

const DIALOG_BACKDROP_CLASS = `dialog-backdrop ${DIALOG_BACKDROP_BASE_CLASS}`;

const DIALOG_POPUP_BASE_CLASS =
  "-translate-y-[calc(1.25rem*var(--nested-dialogs))] relative flex min-h-0 w-full min-w-0 scale-[calc(1-0.1*var(--nested-dialogs))] flex-col opacity-[calc(1-0.1*var(--nested-dialogs))] outline-none transition-[scale,opacity,translate] duration-surface ease-out data-ending-style:duration-hover will-change-transform motion-reduce:transition-none data-nested:data-ending-style:translate-y-8 data-nested:data-starting-style:translate-y-8 data-nested-dialog-open:origin-top data-ending-style:translate-y-1 data-starting-style:translate-y-2 data-ending-style:scale-[0.97] data-starting-style:scale-[0.96] data-ending-style:opacity-0 data-starting-style:opacity-0";

// The dialog surface: crisp 12 px radius (`rounded-2xl`), matching `SettingsGroup` and `dialog-glass`.
const DIALOG_POPUP_CLASS = `dialog-glass ${DIALOG_POPUP_BASE_CLASS} rounded-2xl`;

const DIALOG_MOBILE_SHEET_CLASS =
  "max-sm:max-w-none max-sm:rounded-none max-sm:border-x-0 max-sm:border-t max-sm:border-b-0 max-sm:opacity-[calc(1-min(var(--nested-dialogs),1))] max-sm:data-ending-style:translate-y-4 max-sm:data-starting-style:translate-y-4";

/* Default dialogs hug their content snugly, capped by `--dialog-height`
   (default 40rem) and the viewport so forms and confirmations never leave
   empty voids while overflowing bodies still scroll inside `DialogPanel`.
   Scrollable lists, logs and inspectors opt into `fixedHeight` so the window
   keeps a steady height across loading, filtering and tab switches. */
const DIALOG_MAX_SIZE_CLASS =
  "max-h-[min(var(--dialog-height,40rem),calc(100dvh-2rem))]";
const DIALOG_MAX_SIZE_MOBILE_SHEET_CLASS = "max-sm:max-h-[calc(100dvh-3rem)]";

const DIALOG_FIXED_SIZE_CLASS =
  "h-[min(var(--dialog-height,40rem),calc(100dvh-2rem))]";
const DIALOG_FIXED_SIZE_MOBILE_SHEET_CLASS = "max-sm:h-[calc(100dvh-3rem)]";

export {
  DIALOG_BACKDROP_CLASS,
  DIALOG_FIXED_SIZE_CLASS,
  DIALOG_FIXED_SIZE_MOBILE_SHEET_CLASS,
  DIALOG_MAX_SIZE_CLASS,
  DIALOG_MAX_SIZE_MOBILE_SHEET_CLASS,
  DIALOG_MOBILE_SHEET_CLASS,
  DIALOG_POPUP_CLASS,
};
