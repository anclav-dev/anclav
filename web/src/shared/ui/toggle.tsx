import { Toggle as TogglePrimitive } from "@base-ui/react/toggle";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from '~/shared/lib/cn';

const toggleVariants = cva(
  // Shape (docs/DESIGN.md): radius 6 (4 at 24 px), no shadow.
  "[&_svg]:-mx-0.5 relative inline-flex shrink-0 cursor-pointer select-none items-center justify-center gap-1.5 whitespace-nowrap rounded-md border font-medium text-base text-foreground outline-none transition-colors duration-hover ease-out pointer-coarse:after:absolute pointer-coarse:after:size-full pointer-coarse:after:min-h-11 pointer-coarse:after:min-w-11 hover:bg-accent focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-64 aria-disabled:opacity-64 data-pressed:bg-input/64 data-pressed:text-accent-foreground sm:text-sm [&_svg:not([class*='opacity-'])]:opacity-80 [&_svg:not([class*='size-'])]:size-4.5 sm:[&_svg:not([class*='size-'])]:size-4 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    defaultVariants: {
      size: "default",
      variant: "default",
    },
    variants: {
      size: {
        compact:
          "h-7 min-w-7 px-[calc(--spacing(1)-1px)] text-xs [&_svg:not([class*='size-'])]:size-3.5",
        default: "h-8 min-w-8 px-[calc(--spacing(1.5)-1px)] sm:h-7 sm:min-w-7",
        lg: "h-9 min-w-9 px-[calc(--spacing(2)-1px)] sm:h-8 sm:min-w-8",
        // An item of a recessed segmented track: 24 px high inside the padded track.
        segmented: "h-6 min-w-0 rounded-sm px-2.5 font-normal",
        sm: "h-8 min-w-8 px-[calc(--spacing(1.5)-1px)] sm:h-7 sm:min-w-7",
        // As `Button`'s `xs`: a labelled toggle in a dense toolbar.
        xs: "h-7 min-w-7 rounded-sm px-[calc(--spacing(2)-1px)] text-sm sm:h-6 sm:min-w-6 sm:text-xs [&_svg:not([class*='size-'])]:size-4 sm:[&_svg:not([class*='size-'])]:size-3.5",
      },
      variant: {
        default: "border-transparent",
        chip:
          "border-input bg-field font-normal text-foreground hover:bg-field not-data-pressed:any-hover:border-foreground/32 data-pressed:border-foreground/32 data-pressed:bg-field data-pressed:hover:bg-field data-pressed:font-medium data-pressed:text-foreground",
        ghost:
          "border-transparent text-foreground data-pressed:bg-accent data-pressed:text-accent-foreground disabled:opacity-100 disabled:text-muted-foreground disabled:[&_svg]:opacity-100",
        outline: "border-input hover:bg-accent data-pressed:bg-input/64",
        // Raised active segment inside a recessed track.
        segmented:
          "border-transparent text-muted-foreground hover:bg-transparent hover:text-foreground data-pressed:bg-accent data-pressed:text-foreground data-pressed:shadow-control",
      },
    },
  },
);

function Toggle({
  className,
  variant,
  size,
  ...props
}: TogglePrimitive.Props & VariantProps<typeof toggleVariants>) {
  return (
    <TogglePrimitive
      className={cn(toggleVariants({ className, size, variant }))}
      data-slot="toggle"
      {...props}
    />
  );
}

export { Toggle, toggleVariants };
