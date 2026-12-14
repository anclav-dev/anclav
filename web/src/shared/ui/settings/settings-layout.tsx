/* A T3 «Settings» section and row: the section title above a group card,
   rows inside separated by a line; in a row the name, explanation and
   state on the left, the control on the right (in a narrow row — under
   the text, by the width of the row container `@container/settings-row`,
   not the window).

   The look is borrowed. Without searching the settings (highlighting the
   target, scrolling to it), scopes (project/environment, inheritance,
   «reset to default»), administrator locks and connection rights — the
   console has one machine and one person. A section, as in T3, has only
   a title: a grey explanation under it read as yet another row. A row's
   explanation is one sentence, the rest is under «More» (`details`, T3
   ExpandableText). */
import type { ComponentPropsWithoutRef, ReactNode } from "react";
import { Undo2Icon } from "lucide-react";

import { Button } from '~/shared/ui/button';
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip';
import { cn } from '~/shared/lib/cn';
import { ExpandableText } from './expandable-text';
import { SettingsGroup } from './settings-group';
import { t } from '~/shared/i18n'

export function SettingsSection({
  title,
  icon: _icon,
  titleAction,
  headerAction,
  variant = "grouped",
  fill = false,
  children,
  className,
  ...sectionProps
}: Omit<ComponentPropsWithoutRef<"section">, "title"> & {
  /** Anclav: none on a page whose own title names the section already
   *  (Settings: the breadcrumb), so it is not said twice. */
  title?: ReactNode;
  icon?: ReactNode;
  titleAction?: ReactNode;
  headerAction?: ReactNode;
  variant?: "grouped" | "plain";
  /** Anclav: the section fills the height it is given (a terminal). */
  fill?: boolean;
  children: ReactNode;
}) {
  return (
    <section {...sectionProps} className={cn("space-y-2.5", fill && "flex min-h-0 flex-1 flex-col", className)}>
      {title || headerAction ? (
        <div className="flex min-h-6 flex-wrap items-center justify-between gap-x-4 gap-y-1 px-0.5">
          {title ? (
            <div className="min-w-0">
              <div className="flex min-w-0 items-center gap-1.5">
                <h2 className="flex min-h-5 items-center text-2xs font-medium uppercase tracking-[0.08em] text-muted-foreground">
                  <span className="min-w-0">{title}</span>
                </h2>
                {titleAction}
              </div>
            </div>
          ) : null}
          {headerAction ? (
            <div className="ms-auto flex min-h-6 min-w-7 items-center justify-end">{headerAction}</div>
          ) : null}
        </div>
      ) : null}
      <SettingsGroup variant={fill ? "plain" : variant} className={fill ? "flex min-h-0 flex-1 flex-col" : undefined}>{children}</SettingsGroup>
    </section>
  );
}

export function SettingsRow({
  title,
  icon,
  description,
  details,
  status,
  control,
  inheritance,
  resetAction,
  children,
  className,
  ...rowProps
}: Omit<ComponentPropsWithoutRef<"div">, "title"> & {
  title: ReactNode;
  description?: ReactNode;
  /** The continuation of the explanation — shown under «More». */
  details?: ReactNode;
  /** Anclav: a 16 px icon before the title (plain colour, docs/DESIGN.md
   *  §7); the explanation and status line up under the title, not the icon. */
  icon?: ReactNode;
  status?: ReactNode;
  control?: ReactNode;
  /** Where the value comes from (`SettingInheritance`) — next to the name,
   *  as in T3. */
  inheritance?: ReactNode;
  /** «Reset» (`SettingResetButton`) — next to the name. */
  resetAction?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div
      {...rowProps}
      data-slot="settings-row"
      tabIndex={rowProps.tabIndex ?? -1}
      className={cn(
        "group/settings-row @container/settings-row rounded-md px-3 sm:px-4 aria-disabled:opacity-64 aria-disabled:[&_*]:text-muted-foreground",
        children ? "pt-3 pb-1" : "py-3",
        className,
      )}
    >
      {/* Text and control share a line only while the control fits beside a
          text column of at least 16rem; otherwise the control wraps below the
          text and wraps inside itself so wide controls never squeeze the text
          into a narrow column. */}
      <div className="flex flex-col gap-3 @min-[32rem]/settings-row:flex-row @min-[32rem]/settings-row:flex-wrap @min-[32rem]/settings-row:items-center @min-[32rem]/settings-row:gap-x-8">
        <div className="min-w-0 flex-1 space-y-1 @min-[32rem]/settings-row:min-w-64 @min-[32rem]/settings-row:shrink @min-[32rem]/settings-row:grow-999 @min-[32rem]/settings-row:basis-64">
          <div className="flex min-h-5 items-center gap-1.5">
            {icon ? (
              <span aria-hidden className="flex w-4 shrink-0 justify-center text-muted-foreground [&_svg]:size-4">
                {icon}
              </span>
            ) : null}
            <h3 className={cn("flex min-w-0 items-center gap-1.5 text-sm font-medium text-foreground", icon && "ms-0.5")}><span className="min-w-0 wrap-anywhere">{title}</span></h3>
            {inheritance}
            {resetAction ? (
              <span className="inline-flex h-5 w-5 shrink-0 items-center justify-center">{resetAction}</span>
            ) : null}
          </div>
          {description ? (
            <ExpandableText text={description} more={details} subject={typeof title === 'string' ? title : undefined}
              className={cn("max-w-2xl wrap-anywhere text-pretty text-xs text-muted-foreground", icon && "ps-6")} />
          ) : null}
          {status ? <div className={cn("min-w-0 wrap-anywhere pt-0.5 text-xs text-muted-foreground", icon && "ps-6")}>{status}</div> : null}
        </div>
        {control ? (
          <div className="flex w-full min-w-0 shrink-0 items-center gap-2 @min-[32rem]/settings-row:w-auto @min-[32rem]/settings-row:shrink @min-[32rem]/settings-row:grow @min-[32rem]/settings-row:flex-wrap @min-[32rem]/settings-row:justify-end @min-[32rem]/settings-row:[&_[data-slot=select-trigger]]:min-w-40">
            {control}
          </div>
        ) : null}
      </div>
      {children}
    </div>
  );
}

/** A notice inside the group — at row width, with its padding. */
export function SettingsNote({ children }: { children: ReactNode }) {
  return <div data-slot="settings-note" className="px-3 py-3 text-xs text-muted-foreground sm:px-4">{children}</div>;
}

/** The bottom row of a group — explanation on the left, action on the right. */
export function SettingsFooter({ children }: { children: ReactNode }) {
  return (
    <div data-slot="settings-footer" className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-3 py-3 sm:px-4">
      {children}
    </div>
  );
}

/** A form field inside a row — caption, field, and explanation. */
export function SettingsField({ label, hint, children, className }: {
  label: ReactNode;
  hint?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <label className={cn("flex min-w-0 flex-col gap-1.5", className)}>
      <span className="text-xs font-medium text-foreground">{label}</span>
      {children}
      {hint ? <span className="text-xs text-muted-foreground">{hint}</span> : null}
    </label>
  );
}

/** «Reset to default» on a row — an icon, a tooltip on hover (T3
 *  `SettingResetButton`). Focus stays on the row: the button goes away after the
 *  reset. */
export function SettingResetButton({ ariaLabel, tooltip, disabled = false, onClick }: {
  ariaLabel: string;
  tooltip?: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button size="icon-micro" variant="ghost-muted" aria-label={ariaLabel} disabled={disabled}
            onClick={(event) => {
              event.stopPropagation();
              event.currentTarget.closest<HTMLElement>("[data-slot=settings-row]")?.focus({ preventScroll: true });
              onClick();
            }} />
        }
      >
        <Undo2Icon className="size-3" />
      </TooltipTrigger>
      <TooltipPopup side="top">{tooltip ?? t('Reset to default')}</TooltipPopup>
    </Tooltip>
  );
}
