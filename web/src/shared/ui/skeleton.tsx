import { cva, type VariantProps } from "class-variance-authority";

import { cn } from '~/shared/lib/cn';
import { t } from '~/shared/i18n';

const skeletonVariants = cva("bg-muted-foreground/16 motion-safe:animate-skeleton", {
  variants: {
    // The radius of what the skeleton stands for (docs/DESIGN.md):
    // a line of text or an icon, a control or row, a card or group, a dot,
    // avatar or progress bar.
    shape: {
      block: "rounded-sm",
      control: "rounded-md",
      card: "rounded-lg",
      round: "rounded-full",
    },
  },
  defaultVariants: { shape: "block" },
});

function Skeleton({
  className,
  shape,
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof skeletonVariants>) {
  return (
    <div className={cn(skeletonVariants({ shape }), className)} data-slot="skeleton" {...props} />
  );
}

/** Shared live-region attributes for skeleton roots; inner skeletons inside a
 *  composite pass `decorative` so screen readers never see nested status regions. */
export function skeletonStatusProps(label: string, decorative = false) {
  return decorative
    ? { "aria-hidden": true as const }
    : { role: "status" as const, "aria-busy": true as const, "aria-label": label };
}

/** Label widths that repeat, so rows do not look like one block. */
const LABEL_WIDTHS = ["w-3/5", "w-2/5", "w-1/2", "w-1/3"] as const;
const TITLE_WIDTHS = ["w-36", "w-44", "w-32", "w-48"] as const;
const DESC_WIDTHS = ["w-3/4", "w-2/3", "w-4/5", "w-1/2"] as const;

/** Anclav: placeholder rows in the anatomy of a list row — an icon and a
 *  label, 28 px (`dense`, `nav`), 32 px (`picker`), or 40 px (`tab`) high. */
function RowsSkeleton({
  rows,
  size = "nav",
  label = t("Loading"),
  decorative = false,
  narrowIconOnly = false,
  className,
}: {
  rows: number;
  size?: "dense" | "nav" | "picker" | "tab";
  label?: string;
  decorative?: boolean;
  narrowIconOnly?: boolean;
  className?: string;
}) {
  const height = size === "tab" ? "h-10" : size === "picker" ? "h-8" : "h-7";
  return (
    <div {...skeletonStatusProps(label, decorative)} className={cn("flex flex-col", className)} data-slot="rows-skeleton">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className={cn("flex items-center gap-2.5 px-2", narrowIconOnly && "narrow:justify-center narrow:px-0", height)}>
          <Skeleton className="size-4 shrink-0" />
          <Skeleton className={cn("h-2.5", LABEL_WIDTHS[i % LABEL_WIDTHS.length], narrowIconOnly && "narrow:hidden")} />
          {size === "tab" ? <Skeleton className="ms-auto h-2.5 w-20 shrink-0" /> : null}
        </div>
      ))}
    </div>
  );
}

export type SettingsRowControlSkeleton = "switch" | "select" | "button" | "actions" | "none";

function RowControlStub({ control }: { control: SettingsRowControlSkeleton }) {
  if (control === "none") return null;
  if (control === "switch") return <Skeleton shape="round" className="h-4 w-7 shrink-0" />;
  if (control === "select") return <Skeleton shape="control" className="h-7 w-40 shrink-0" />;
  if (control === "button") return <Skeleton shape="control" className="h-6 w-20 shrink-0" />;
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <Skeleton shape="control" className="h-6 w-16" />
      <Skeleton shape="control" className="size-6" />
    </div>
  );
}

/** Placeholder matching the anatomy of `SettingsRow` (optional icon or dot,
 *  title line, optional description line, and right-aligned control stub). */
function SettingsRowSkeleton({
  icon = true,
  dot = false,
  description = true,
  control = "none",
  titleWidth = "w-40",
  descriptionWidth = "w-2/3",
  className,
}: {
  icon?: boolean;
  dot?: boolean;
  description?: boolean;
  control?: SettingsRowControlSkeleton;
  titleWidth?: string;
  descriptionWidth?: string;
  className?: string;
}) {
  const indent = icon || dot;
  return (
    <div data-slot="settings-row-skeleton" className={cn("flex items-center justify-between gap-4 px-4 py-3", className)}>
      <div className="min-w-0 flex-1 space-y-1.5">
        <div className="flex min-h-5 items-center gap-2">
          {dot ? <Skeleton shape="round" className="size-2 shrink-0" /> : icon ? <Skeleton className="size-4 shrink-0" /> : null}
          <Skeleton className={cn("h-3.5", titleWidth)} />
        </div>
        {description ? (
          <div className={cn(indent && "ps-6")}>
            <Skeleton className={cn("h-2.5 max-w-md", descriptionWidth)} />
          </div>
        ) : null}
      </div>
      <RowControlStub control={control} />
    </div>
  );
}

/** Multiple divided `SettingsRowSkeleton` rows inside an existing `SettingsSection`
 *  or dialog panel, carrying `role="status"` and `aria-busy` unless `decorative`. */
function SettingsRowsSkeleton({
  rows,
  label = t("Loading"),
  decorative = false,
  icon = true,
  dot = false,
  description = true,
  control = "none",
  divided = true,
  rowClassName,
  className,
}: {
  rows: number;
  label?: string;
  decorative?: boolean;
  icon?: boolean;
  dot?: boolean;
  description?: boolean;
  control?: SettingsRowControlSkeleton;
  divided?: boolean;
  rowClassName?: string;
  className?: string;
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="rows-skeleton"
      className={cn("flex flex-col", divided && "divide-y divide-border/60", className)}
    >
      {Array.from({ length: rows }, (_, i) => (
        <SettingsRowSkeleton
          key={i}
          icon={icon}
          dot={dot}
          description={description}
          control={control}
          titleWidth={TITLE_WIDTHS[i % TITLE_WIDTHS.length]}
          descriptionWidth={DESC_WIDTHS[i % DESC_WIDTHS.length]}
          className={rowClassName}
        />
      ))}
    </div>
  );
}

/** Placeholder matching `SettingsSection` + `SettingsGroup` (`rounded-2xl
 *  stage-panel stage-panel-divided` card with optional section header). */
function SettingsGroupSkeleton({
  rows = 3,
  title = true,
  headerAction = false,
  icon = true,
  description = true,
  control = "select",
  label = t("Loading"),
  decorative = false,
  className,
}: {
  rows?: number;
  title?: boolean;
  headerAction?: boolean;
  icon?: boolean;
  description?: boolean;
  control?: SettingsRowControlSkeleton;
  label?: string;
  decorative?: boolean;
  className?: string;
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="settings-group-skeleton"
      className={cn("space-y-2.5", className)}
    >
      {title || headerAction ? (
        <div className="flex min-h-6 items-center justify-between gap-4 px-0.5">
          {title ? <Skeleton className="h-3 w-28" /> : <span />}
          {headerAction ? <Skeleton shape="control" className="h-6 w-24" /> : null}
        </div>
      ) : null}
      <div className="rounded-2xl stage-panel stage-panel-divided">
        {Array.from({ length: rows }, (_, i) => (
          <SettingsRowSkeleton
            key={i}
            icon={icon}
            description={description}
            control={control}
            titleWidth={TITLE_WIDTHS[i % TITLE_WIDTHS.length]}
            descriptionWidth={DESC_WIDTHS[i % DESC_WIDTHS.length]}
          />
        ))}
      </div>
    </div>
  );
}

/** Placeholder matching `StatStrip` + `Stat` KPI cards (3-col on Profile Hub,
 *  4-col on Overview), with exact `rounded-2xl stage-panel px-4 py-3` geometry. */
function StatStripSkeleton({
  cols = 3,
  visual = true,
  label = t("Loading"),
  decorative = false,
  className,
}: {
  cols?: 3 | 4;
  visual?: boolean;
  label?: string;
  decorative?: boolean;
  className?: string;
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="stat-strip-skeleton"
      className={cn(
        "grid min-w-0 grid-cols-1 gap-3",
        cols === 4 ? "sm:grid-cols-2 lg:grid-cols-4" : "sm:grid-cols-3",
        className,
      )}
    >
      {Array.from({ length: cols }, (_, i) => (
        <div key={i} className="flex min-w-0 flex-col gap-1.5 rounded-2xl stage-panel px-4 py-3">
          <div className="flex items-center justify-between gap-2">
            <Skeleton className="h-3 w-14" />
            <Skeleton className="size-3.5" />
          </div>
          <Skeleton className="my-1 h-6 w-20" />
          <Skeleton className="h-3 w-28" />
          {visual ? (
            <div className="mt-auto flex h-7 items-end">
              <Skeleton className="h-3.5 w-full" />
            </div>
          ) : null}
        </div>
      ))}
    </div>
  );
}

/** Placeholder matching tabular rows (`ProcessMonitor`, `ConnectionLog`,
 *  `JournalSection`, `EventsSection`) with primary text + right-aligned cells. */
function TableRowsSkeleton({
  rows,
  columns = 4,
  header = false,
  label = t("Loading"),
  decorative = false,
  className,
}: {
  rows: number;
  columns?: number;
  header?: boolean;
  label?: string;
  decorative?: boolean;
  className?: string;
}) {
  const trailingCount = Math.max(0, columns - 1);
  return (
    <div {...skeletonStatusProps(label, decorative)} data-slot="rows-skeleton" className={cn("flex flex-col", className)}>
      {header ? (
        <div className="flex h-8 items-center gap-4 border-b border-border/60 px-4">
          <Skeleton className="h-2.5 w-24" />
          <div className="ms-auto flex items-center gap-4">
            {Array.from({ length: trailingCount }, (_, c) => (
              <Skeleton key={c} className="h-2.5 w-12" />
            ))}
          </div>
        </div>
      ) : null}
      <div className="divide-y divide-border/60">
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} className="flex h-8 items-center gap-3 px-4">
            <Skeleton shape="round" className="size-2 shrink-0" />
            <Skeleton className={cn("h-2.5", LABEL_WIDTHS[i % LABEL_WIDTHS.length])} />
            <div className="ms-auto flex shrink-0 items-center gap-4">
              {Array.from({ length: trailingCount }, (_, c) => (
                <Skeleton key={c} className={cn("h-2.5", c === trailingCount - 1 ? "w-14" : "w-12")} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

export {
  RowsSkeleton,
  SettingsGroupSkeleton,
  SettingsRowSkeleton,
  SettingsRowsSkeleton,
  Skeleton,
  StatStripSkeleton,
  TableRowsSkeleton,
};
