import { Tooltip as TooltipPrimitive } from "@base-ui/react/tooltip";
import {
  createContext,
  use,
  useEffect,
  useRef,
  useState,
  type ComponentProps,
  type ReactNode,
  type RefObject,
} from "react";

import { createTooltipHoverTracker } from '~/shared/lib/tooltip-hover';
import { cn } from '~/shared/lib/cn';
import { HINT_COLLISION_AVOIDANCE } from './hint-placement';
import { Kbd } from './kbd';

// Base UI's default, restated because a padding object zeroes the sides it omits.
const COLLISION_PADDING = 5;


/** How long the pointer rests on a control before its hint opens. */
export const HINT_DELAY_MS = 450;
/** A hint opened within this time after another one closed opens at once, so
 *  moving along a toolbar or a menu reads every hint without waiting again. */
export const HINT_REOPEN_MS = 400;

/** One timing for every hint in a window (docs/DESIGN.md §15). */
function TooltipProvider({
  delay = HINT_DELAY_MS,
  timeout = HINT_REOPEN_MS,
  closeDelay = 0,
  ...props
}: TooltipPrimitive.Provider.Props) {
  return <TooltipPrimitive.Provider delay={delay} timeout={timeout} closeDelay={closeDelay} {...props} />;
}

type TooltipActionsRef = RefObject<TooltipPrimitive.Root.Actions | null>;

type TooltipHoverTracker = ReturnType<typeof createTooltipHoverTracker>;
const TooltipHoverContext = createContext<TooltipActionsRef | null>(null);
const TooltipScrollContext = createContext<TooltipHoverTracker | null>(null);

function TooltipScrollDismissArea({ onScrollCapture, ...props }: ComponentProps<"div">) {
  const [tracker] = useState(createTooltipHoverTracker);
  return (
    <TooltipScrollContext value={tracker}>
      <div
        {...props}
        onScrollCapture={(event) => {
          onScrollCapture?.(event);
          tracker.dismissUnfocused();
        }}
      />
    </TooltipScrollContext>
  );
}

function Tooltip<Payload>(props: TooltipPrimitive.Root.Props<Payload>) {
  const tracker = use(TooltipScrollContext);
  const localActionsRef = useRef<TooltipPrimitive.Root.Actions | null>(null);
  const actionsRef = props.actionsRef ?? localActionsRef;
  // releases this tooltip from the scroll tracker on unmount
  useEffect(() => () => tracker?.release(actionsRef), [actionsRef, tracker]);

  if (!tracker) return <TooltipPrimitive.Root {...props} />;
  return (
    <TooltipHoverContext value={actionsRef}>
      <TooltipPrimitive.Root
        {...props}
        actionsRef={actionsRef}
        onOpenChange={(open, details) => {
          props.onOpenChange?.(open, details);
          if (!open && !details.isCanceled) tracker.release(actionsRef);
        }}
      />
    </TooltipHoverContext>
  );
}

function TooltipTrigger(props: TooltipPrimitive.Trigger.Props) {
  const tracker = use(TooltipScrollContext);
  const actionsRef = use(TooltipHoverContext);
  if (!tracker || !actionsRef) {
    return <TooltipPrimitive.Trigger data-slot="tooltip-trigger" {...props} />;
  }
  return (
    <TooltipPrimitive.Trigger
      data-slot="tooltip-trigger"
      {...props}
      onMouseEnter={(event) => {
        props.onMouseEnter?.(event);
        tracker.hover(event.currentTarget, actionsRef);
      }}
    />
  );
}

function TooltipPositioner(props: TooltipPrimitive.Positioner.Props) {
  return (
    <TooltipPrimitive.Positioner
      className="pointer-events-none z-tooltip max-w-(--available-width) transition-transform data-instant:transition-none motion-reduce:transition-none"
      collisionPadding={COLLISION_PADDING}
      collisionAvoidance={HINT_COLLISION_AVOIDANCE}
      data-slot="tooltip-positioner"
      {...props}
    />
  );
}

function TooltipPopup({
  className,
  align = "center",
  sideOffset = 8,
  side = "top",
  variant = "default",
  anchor,
  hint,
  shortcut,
  children,
  ...props
}: TooltipPrimitive.Popup.Props & {
  /** The second line in grey — a clarification (as in Claude Code
   *  tooltips). */
  hint?: ReactNode;
  /** The keys that do the same, as a keycap at the right end (formatted
   *  already, or a live `ActionKeys`). */
  shortcut?: ReactNode;
  align?: TooltipPrimitive.Positioner.Props["align"];
  side?: TooltipPrimitive.Positioner.Props["side"];
  sideOffset?: TooltipPrimitive.Positioner.Props["sideOffset"];
  variant?: "default" | "code";
  anchor?: TooltipPrimitive.Positioner.Props["anchor"];
}) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPositioner align={align} anchor={anchor} side={side} sideOffset={sideOffset}>
        <TooltipPrimitive.Popup
          className={cn(
            // Tooltip (docs/DESIGN.md): radius 4, 11 px medium text on the
            // popup surface (its border) and the popup shadow; the second line
            // (`hint`) in grey.
            "relative flex origin-(--transform-origin) popup-surface rounded-sm font-medium text-2xs text-popover-foreground shadow-popup transition-[opacity,scale,transform] duration-popup ease-out data-ending-style:duration-press motion-reduce:transition-none data-ending-style:scale-[0.97] data-starting-style:scale-[0.97] data-ending-style:opacity-0 data-starting-style:opacity-0 data-instant:duration-0",
            variant === "code"
              ? "max-w-[min(30rem,var(--available-width))] wrap-anywhere text-left font-mono font-normal leading-relaxed"
              : "max-w-[min(25rem,var(--available-width))] wrap-anywhere whitespace-normal leading-snug",
            className,
          )}
          data-slot="tooltip-popup"
          {...props}
        >
          <div className={cn("flex min-w-0 items-start gap-2", variant === "code" ? "px-2 py-1" : "px-1.5 py-1")} data-slot="tooltip-viewport">
            <div className="min-w-0">
              {children}
              {hint ? <div className="mt-0.5 font-normal text-muted-foreground" data-slot="tooltip-hint">{hint}</div> : null}
            </div>
            {shortcut ? (
              <Kbd className="-my-0.5 h-4 min-w-4 shrink-0 rounded-xs px-1 text-3xs" data-slot="tooltip-shortcut">{shortcut}</Kbd>
            ) : null}
          </div>
        </TooltipPrimitive.Popup>
      </TooltipPositioner>
    </TooltipPrimitive.Portal>
  );
}

export { TooltipProvider, Tooltip, TooltipTrigger, TooltipPopup, TooltipScrollDismissArea };
