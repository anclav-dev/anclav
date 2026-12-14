/* Sidebar navigation row button (`SidebarMenuButton`) and list headers.
   Row colours come from the `[data-app-sidebar]` tokens in t3.css. */
import { mergeProps } from "@base-ui/react/merge-props";
import { useRender } from "@base-ui/react/use-render";
import { cva, type VariantProps } from "class-variance-authority";

import type { ComponentProps, ReactNode } from "react";

import { cn } from '~/shared/lib/cn';
import { Tooltip, TooltipPopup, TooltipTrigger } from "./tooltip";

const sidebarMenuButtonVariants = cva(
  "peer/menu-button flex w-full cursor-pointer items-center gap-[var(--sidebar-control-gap)] overflow-hidden text-left outline-hidden ring-ring transition-[width,height,padding,background-color,color] duration-hover hover:bg-sidebar-row-hover hover:text-sidebar-foreground focus-visible:ring-2 focus-visible:ring-inset active:bg-sidebar-row-active active:text-sidebar-foreground disabled:pointer-events-none disabled:opacity-64 aria-disabled:pointer-events-none aria-disabled:opacity-64 data-[active=true]:bg-sidebar-row-selected data-[active=true]:font-medium data-[active=true]:text-sidebar-foreground [&>span:last-child]:truncate [&>svg:not([class*='size-'])]:size-4 [&>svg]:shrink-0 [&>svg]:text-[var(--sidebar-icon-color)] hover:[&>svg]:text-sidebar-foreground active:[&>svg]:text-sidebar-foreground data-[active=true]:[&>svg]:text-sidebar-foreground",
  {
    defaultVariants: {
      size: "default",
      variant: "default",
    },
    variants: {
      size: {
        // Nav row: 28 px, radius 6, 13 px (docs/DESIGN.md).
        default:
          "h-7 rounded-md px-[var(--sidebar-row-content-inset)] py-1 text-sm",
        icon: "size-7 justify-center rounded-md p-0",
        // A 28 px row with 12 px text (a group heading, «Show more») and a
        // 44 px one with an avatar (the account menu).
        sm: "h-7 rounded-md px-[var(--sidebar-row-content-inset)] text-xs",
        lg: "h-11 gap-2.5 rounded-md px-2 text-sm",
      },
      variant: {
        // Nav rows at regular weight, muted until chosen.
        default: "text-sidebar-muted-foreground",
        // Regular weight; `plain` leaves the colours to its content.
        quiet: "text-sidebar-muted-foreground",
        plain: "text-sidebar-foreground",
      },
    },
  },
);

function SidebarMenuButton({
  isActive = false,
  variant = "default",
  size = "default",
  className,
  render,
  ...props
}: useRender.ComponentProps<"button"> & {
  isActive?: boolean;
} & VariantProps<typeof sidebarMenuButtonVariants>) {
  const defaultProps = {
    className: cn(sidebarMenuButtonVariants({ size, variant }), className),
    "data-active": isActive,
    "data-sidebar": "menu-button",
    "data-size": size,
    "data-slot": "sidebar-menu-button",
  };

  return useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(defaultProps, props),
    render,
  });
}

/** An icon button at a list header: a panel row button of size `icon` and a
 *  tooltip on top. An invisible 3rem area around it — so a finger hits the
 *  icon (only on a touch screen). */
function SidebarHeaderIconButton({
  label,
  tooltip = label,
  className,
  children,
  ...rest
}: {
  label: string;
  tooltip?: ReactNode;
  className?: string | undefined;
  children?: ReactNode;
} & Omit<ComponentProps<typeof SidebarMenuButton>, "children" | "className" | "aria-label">) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <SidebarMenuButton
            size="icon"
            type="button"
            aria-label={label}
            {...rest}
            className={cn("relative size-7 shrink-0", className)}
          />
        }
      >
        {children}
        <span
          aria-hidden
          className="pointer-events-none absolute left-1/2 top-1/2 size-[max(100%,3rem)] -translate-1/2 pointer-fine:hidden"
        />
      </TooltipTrigger>
      <TooltipPopup side="top">{tooltip}</TooltipPopup>
    </Tooltip>
  );
}

/** The heading of a list in the panel: the list's name, how many things are
 *  in it, and its icon buttons on the right. */
function SidebarListHeader({ title, count, actions }: { title: ReactNode; count?: number; actions?: ReactNode }) {
  return (
    <div data-slot="sidebar-list-header" className="flex h-8 items-center gap-1 ps-(--sidebar-row-content-inset)">
      <span className="flex min-w-0 flex-1 items-center gap-2.5">
        <span className="min-w-0 truncate text-sm font-medium text-sidebar-foreground/90">{title}</span>
        {count ? <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground">{count}</span> : null}
      </span>
      {actions ? <span className="flex shrink-0 items-center">{actions}</span> : null}
    </div>
  );
}

export { SidebarMenuButton, sidebarMenuButtonVariants, SidebarHeaderIconButton, SidebarListHeader };
