/* A pop-up message at the bottom right.

   The look is the popups' (`popup-surface`), a shadow, sliding in from below,
   leaving downwards or by swiping, a circled cross in the corner, an icon
   by type. The logic is ours and as before: one message at a time (a new
   one pushes out the old one), 3.5 s, the place — the bottom right corner,
   as it was. T3 also has a stack of messages here, binding to
   conversations, «copy error» buttons and expanding details — the console
   does not need these, they were not taken. */
import { Toast } from "@base-ui/react/toast";
import { CircleAlertIcon, CircleCheckIcon, InfoIcon, XIcon } from "lucide-react";
import type { ReactNode } from "react";

import { toastTimeout } from '~/shared/appearance';
import { cn } from '~/shared/lib/cn';
import { buttonVariants } from "./button";
import { t } from '~/shared/i18n'

const TOAST_TIMEOUT_MS = 3500;

const toastManager = Toast.createToastManager();

type ToastType = "info" | "success" | "error";

/** A button in the message («Undo» on the phone after «Archive»). */
type ToastAction = { label: string; onClick: () => void; timeout?: number };

/** Show a message. Without a type — just text, no icon; with `action` —
 *  also a button on the right (the console has it nowhere, the phone page
 *  needs it). */
function showToast(title: string, type?: ToastType, action?: ToastAction) {
  toastManager.add({
    title,
    type,
    // «Settings → Appearance → Pop-up messages»: «until I close it» — without a
    // timer.
    timeout: toastTimeout(action?.timeout ?? TOAST_TIMEOUT_MS),
    ...(action
      ? {
          actionProps: { children: action.label, onClick: action.onClick },
        }
      : {}),
  });
}

const TOAST_ICONS = {
  error: CircleAlertIcon,
  info: InfoIcon,
  success: CircleCheckIcon,
} as const;

const toastCornerDismissClass = "absolute z-sticky -top-1.5 -right-1.5";
const toastCornerOrbClass = cn(
  "inline-flex size-5 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-border bg-popover text-muted-foreground outline-none",
  "transition-colors hover:text-foreground",
  "focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background",
);

function ToastProvider({ children, compact = false }: { children: ReactNode; compact?: boolean }) {
  return (
    <Toast.Provider limit={1} timeout={TOAST_TIMEOUT_MS} toastManager={toastManager}>
      {children}
      <Toasts compact={compact} />
    </Toast.Provider>
  );
}

/* Classes — from T3's `Toasts` for the `bottom-right` position, without
   the stack: there is always one message, so the stack's index and offsets
   are always zero. */
function Toasts({ compact }: { compact: boolean }) {
  const { toasts } = Toast.useToastManager();
  return (
    <Toast.Portal data-slot="toast-portal">
      <Toast.Viewport
        aria-label={t('Notifications')}
        // On a narrow window the message spans the width: it stands above the
        // input field's row, not over «Compare» and the send button (R1 §9).
        // In the compact tray window (`compact`), no bottom lift is applied so
        // toasts never clip above short trays.
        className={cn(
          "fixed right-(--toast-inset) bottom-[calc(var(--toast-inset)+var(--toast-lift,0px)+env(safe-area-inset-bottom,0px))] z-toast mx-auto flex w-[calc(100%-var(--toast-inset)*2)] max-w-90",
          compact
            ? "[--toast-inset:--spacing(2)]"
            : "[--toast-inset:--spacing(4)] max-sm:[--toast-lift:10rem] sm:[--toast-inset:--spacing(8)]",
        )}
        data-slot="toast-viewport"
      >
        {toasts.map((toast) => {
          const Icon = toast.type ? TOAST_ICONS[toast.type as ToastType] : null;
          return (
            <Toast.Root
              className={cn(
                "popup-surface absolute right-0 bottom-0 left-auto top-auto w-full origin-bottom overflow-visible select-none rounded-lg text-popover-foreground shadow-popup [transition:transform_.5s_cubic-bezier(.22,1,.36,1),opacity_.5s,height_.15s]",
                "transform-[translateX(var(--toast-swipe-movement-x))_translateY(var(--toast-swipe-movement-y))]",
                "data-limited:opacity-0",
                "data-starting-style:transform-[translateY(calc(100%+var(--toast-inset)))]",
                "data-ending-style:opacity-0",
                "data-ending-style:not-data-limited:not-data-swipe-direction:transform-[translateY(calc(100%+var(--toast-inset)))]",
                "data-ending-style:data-[swipe-direction=right]:transform-[translateX(calc(var(--toast-swipe-movement-x)+100%+var(--toast-inset)))_translateY(var(--toast-swipe-movement-y))]",
                "data-ending-style:data-[swipe-direction=down]:transform-[translateY(calc(var(--toast-swipe-movement-y)+100%+var(--toast-inset)))]",
              )}
              data-slot="toast"
              key={toast.id}
              swipeDirection={["right", "down"]}
              toast={toast}
            >
              <div className={toastCornerDismissClass}>
                <Toast.Close
                  aria-label={t('Close the notification')}
                  className={toastCornerOrbClass}
                  data-slot="toast-close"
                >
                  <XIcon className="size-3" strokeWidth={2.25} />
                </Toast.Close>
              </div>
              <Toast.Content className="pointer-events-auto flex min-h-0 items-center justify-between gap-1.5 overflow-y-visible py-3 pr-3.5 pl-3.5 text-sm [overflow-x:clip]">
                <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-0.5">
                  <div className="flex min-w-0 gap-2 pr-6">
                    {Icon ? (
                      <div
                        className="[&>svg]:h-lh [&>svg]:w-4 [&_svg]:pointer-events-none [&_svg]:shrink-0"
                        data-slot="toast-icon"
                      >
                        <Icon className="in-data-[type=error]:text-destructive in-data-[type=warning]:text-warning" />
                      </div>
                    ) : null}
                    <Toast.Title
                      className="min-w-0 wrap-break-word font-medium"
                      data-slot="toast-title"
                    />
                  </div>
                </div>
                {toast.actionProps ? (
                  <Toast.Action
                    className={cn(buttonVariants({ size: "xs", variant: "outline" }), "me-5 shrink-0")}
                    data-slot="toast-action"
                  />
                ) : null}
              </Toast.Content>
            </Toast.Root>
          );
        })}
      </Toast.Viewport>
    </Toast.Portal>
  );
}

export { ToastProvider, showToast, type ToastType };
