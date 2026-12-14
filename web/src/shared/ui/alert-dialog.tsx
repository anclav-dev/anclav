import { AlertDialog as AlertDialogPrimitive } from "@base-ui/react/alert-dialog";
import { useRender } from "@base-ui/react/use-render";
import * as React from "react";

import { cn } from '~/shared/lib/cn';
import {
  DIALOG_BACKDROP_CLASS,
  DIALOG_MAX_SIZE_CLASS,
  DIALOG_MAX_SIZE_MOBILE_SHEET_CLASS,
  DIALOG_MOBILE_SHEET_CLASS,
  DIALOG_POPUP_CLASS,
} from '~/shared/ui/dialog-styles';
import {
  ControlledOpenContext,
  DialogAction,
  renderRetainedPopup,
  useDialogActionInitialFocus,
} from '~/shared/ui/dialog';

/** A click past the window closes it, as every other dialog does.
 *  Base UI's alert dialog never closes that way and has no switch for it,
 *  so the viewport asks the owner itself — the owner's own `onOpenChange`
 *  still decides (a busy dialog stays). */
const AlertDismissContext = React.createContext<(() => void) | null>(null);

function AlertDialog<Payload>(props: AlertDialogPrimitive.Root.Props<Payload>) {
  const { onOpenChange } = props;
  const dismiss = React.useCallback(
    () => (onOpenChange as ((open: boolean, details?: unknown) => void) | undefined)?.(false),
    [onOpenChange],
  );
  return (
    <ControlledOpenContext value={props.open}>
      <AlertDismissContext value={dismiss}>
        <AlertDialogPrimitive.Root {...props} />
      </AlertDismissContext>
    </ControlledOpenContext>
  );
}

const AlertDialogPortal = AlertDialogPrimitive.Portal;

function AlertDialogBackdrop({ className, ...props }: AlertDialogPrimitive.Backdrop.Props) {
  return (
    <AlertDialogPrimitive.Backdrop
      forceRender
      className={cn(DIALOG_BACKDROP_CLASS, className)}
      data-slot="alert-dialog-backdrop"
      {...props}
    />
  );
}

function AlertDialogViewport({ className, onClick, ...props }: AlertDialogPrimitive.Viewport.Props) {
  const dismiss = React.useContext(AlertDismissContext);
  return (
    <AlertDialogPrimitive.Viewport
      onClick={event => {
        onClick?.(event);
        // Only the empty space around the window, not a click inside it.
        if (event.target === event.currentTarget) dismiss?.();
      }}
      className={cn(
        "fixed inset-0 z-dialog grid grid-rows-[1fr_auto_1fr] justify-items-center p-4",
        className,
      )}
      data-slot="alert-dialog-viewport"
      {...props}
    />
  );
}

function AlertDialogPopup({
  className,
  bottomStickOnMobile = true,
  portalContainer,
  ...props
}: AlertDialogPrimitive.Popup.Props & {
  bottomStickOnMobile?: boolean;
  portalContainer?: AlertDialogPrimitive.Portal.Props["container"];
}) {
  const { popupRef, initialFocus } = useDialogActionInitialFocus();
  const popup = useRender({
    ref: popupRef,
    render: (
      <AlertDialogPrimitive.Popup
        className={cn(
          DIALOG_POPUP_CLASS,
          "row-start-2 max-w-dialog-sm text-popover-foreground",
          DIALOG_MAX_SIZE_CLASS,
          bottomStickOnMobile && DIALOG_MOBILE_SHEET_CLASS,
          bottomStickOnMobile && DIALOG_MAX_SIZE_MOBILE_SHEET_CLASS,
          className,
        )}
        data-slot="alert-dialog-popup"
        initialFocus={initialFocus}
        render={renderRetainedPopup}
        tabIndex={-1}
        {...props}
      />
    ),
  });
  return (
    <AlertDialogPortal container={portalContainer}>
      <AlertDialogBackdrop />
      <AlertDialogViewport
        className={cn(bottomStickOnMobile && "max-sm:grid-rows-[1fr_auto] max-sm:p-0 max-sm:pt-12")}
      >
        {popup}
      </AlertDialogViewport>
    </AlertDialogPortal>
  );
}

function AlertDialogHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      className={cn(
        "flex min-h-0 flex-col gap-1.5 p-4 text-center sm:text-left",
        className,
      )}
      data-slot="alert-dialog-header"
      {...props}
    />
  );
}

function AlertDialogFooter({
  className,
  variant = "default",
  ...props
}: React.ComponentProps<"div"> & {
  variant?: "default" | "bare";
}) {
  return (
    <div
      className={cn(
        "flex shrink-0 flex-col-reverse gap-2 px-4 sm:flex-row sm:justify-end",
        variant === "default" && "border-t border-border/60 py-3",
        variant === "bare" && "pb-3",
        className,
      )}
      data-slot="alert-dialog-footer"
      {...props}
    />
  );
}

function AlertDialogTitle({ className, ...props }: AlertDialogPrimitive.Title.Props) {
  return (
    <AlertDialogPrimitive.Title
      className={cn("wrap-anywhere shrink-0 font-medium text-md", className)}
      data-slot="alert-dialog-title"
      {...props}
    />
  );
}

function AlertDialogDescription({ className, ...props }: AlertDialogPrimitive.Description.Props) {
  return (
    <AlertDialogPrimitive.Description
      className={cn(
        "wrap-anywhere max-h-[min(24rem,60dvh)] min-h-0 overflow-y-auto overscroll-none text-muted-foreground text-sm select-text",
        className,
      )}
      data-slot="alert-dialog-description"
      {...props}
    />
  );
}

function AlertDialogClose(props: AlertDialogPrimitive.Close.Props) {
  return <AlertDialogPrimitive.Close data-slot="alert-dialog-close" {...props} />;
}

export {
  AlertDialog,
  AlertDialogPortal,
  AlertDialogBackdrop,
  AlertDialogPopup,
  AlertDialogHeader,
  AlertDialogFooter,
  AlertDialogTitle,
  AlertDialogDescription,
  AlertDialogClose,
  DialogAction as AlertDialogAction,
  AlertDialogViewport,
};
