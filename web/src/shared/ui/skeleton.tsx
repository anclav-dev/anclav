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

/** Label widths that repeat, so rows do not look like one block. */
const LABEL_WIDTHS = ["w-3/5", "w-2/5", "w-1/2", "w-1/3"] as const;

/** Anclav: placeholder rows in the anatomy of a list row — an icon and a
 *  label, 28 px (`dense`, `nav`) or 32 px (`picker`) high. */
function RowsSkeleton({
  rows,
  size = "nav",
  label = t("Loading"),
  className,
}: {
  rows: number;
  size?: "dense" | "nav" | "picker";
  label?: string;
  className?: string;
}) {
  return (
    <div role="status" aria-label={label} className={cn("flex flex-col", className)} data-slot="rows-skeleton">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className={cn("flex items-center gap-2 px-2", size === "picker" ? "h-8" : "h-7")}>
          <Skeleton className="size-4" />
          <Skeleton className={cn("h-2.5", LABEL_WIDTHS[i % LABEL_WIDTHS.length])} />
        </div>
      ))}
    </div>
  );
}

export { Skeleton, RowsSkeleton };
