/* Which tooltip is currently open by hover — and close it when the list
   under it is scrolled (otherwise the tooltip hangs over someone else's
   row).

   Moved out of `components/ui/tooltip.tsx` so `npm test` can check the
   rule without a browser: the element and the tooltip actions come from
   outside, there is no global DOM here. */

/** Exactly what's needed from the trigger element (a fake in the test). */
export interface HoverTrigger {
  readonly ownerDocument: { readonly activeElement: Element | null };
  contains(other: Node | null): boolean;
}

/** A reference to the base-ui tooltip actions (`actionsRef`). */
export interface HoverActionsRef {
  readonly current: { close(): void } | null;
}

// The compiler freezes context values; update hovered tooltips through calls instead of shared ref writes.
export function createTooltipHoverTracker() {
  let hovered: { trigger: HoverTrigger; actionsRef: HoverActionsRef } | null = null;
  return {
    hover(trigger: HoverTrigger, actionsRef: HoverActionsRef) {
      hovered = { trigger, actionsRef };
    },
    release(actionsRef: HoverActionsRef) {
      if (hovered?.actionsRef === actionsRef) hovered = null;
    },
    dismissUnfocused() {
      const tooltip = hovered;
      if (!tooltip) return;
      const focused = tooltip.trigger.ownerDocument.activeElement;
      if (focused && tooltip.trigger.contains(focused) && focused.matches(":focus-visible")) {
        return;
      }
      hovered = null;
      // Base UI also cancels delayed hover opens through this action.
      tooltip.actionsRef.current?.close();
    },
  };
}
