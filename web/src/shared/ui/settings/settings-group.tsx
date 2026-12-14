import type { ComponentProps } from "react";

import { cn } from '~/shared/lib/cn';

export function SettingsGroup({
  variant = "grouped",
  divided = true,
  className,
  ...props
}: ComponentProps<"div"> & {
  /** `fold`: the rows in a list row's fold (`FoldRow`): a hairline above,
   *  between the rows, inset under the row's name. */
  variant?: "grouped" | "plain" | "fold";
  divided?: boolean;
}) {
  return (
    <div
      data-slot="settings-group"
      data-variant={variant}
      {...props}
      className={cn(
        "relative flex flex-col overflow-visible text-foreground",
        // Calm T3-style grouped outline: transparent canvas, quiet 1 px hairline
        // border, inner dividers, and clean px-4 horizontal padding on rows.
        variant === "grouped"
          ? "rounded-xl border border-border/60 [&>[data-slot=settings-row]]:rounded-none [&>[data-slot=settings-row]]:px-4 [&>[data-slot=spotlight]>[data-slot=settings-row]]:rounded-none [&>[data-slot=spotlight]>[data-slot=settings-row]]:px-4 [&>[data-slot=settings-note]]:px-4 [&>[data-slot=settings-footer]]:px-4"
          : variant === "fold"
            ? "border-t border-border/60 ps-6 *:not-first:border-t *:not-first:border-border/60"
            : "space-y-1",
        variant === "grouped" && divided && "divide-y divide-border/60",
        className,
      )}
    />
  );
}
