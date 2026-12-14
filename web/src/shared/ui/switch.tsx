// Native macOS pill switch: crisp circular white knob (`--switch-thumb`),
// neutral grey track when off, brand orange when on, with an expanded
// accessible hit-area (>= 24 px).
import { Switch as SwitchPrimitive } from "@base-ui/react/switch";

import { cn } from '~/shared/lib/cn';

/** The pill track: 28×16 default, 24×14 small. Shared with the menu's switch item. */
export const switchTrackClassName = {
  default: "h-4 w-7 rounded-full",
  sm: "h-3.5 w-6 rounded-full",
} as const;

/** The circular white knob for each track. */
export const switchThumbClassName = {
  default: "size-3 rounded-full bg-switch-thumb shadow-control",
  sm: "size-2.5 rounded-full bg-switch-thumb shadow-control",
} as const;

const travel = {
  default: "data-checked:translate-x-3",
  sm: "data-checked:translate-x-2.5",
} as const;

const halfway = {
  default: "translate-x-1.5 data-checked:translate-x-1.5",
  sm: "translate-x-[5px] data-checked:translate-x-[5px]",
} as const;

function Switch({
  className,
  size = "default",
  mixed = false,
  ...props
}: SwitchPrimitive.Root.Props & { size?: "default" | "sm"; mixed?: boolean }) {
  return (
    <SwitchPrimitive.Root
      className={cn(
        "relative inline-flex shrink-0 cursor-pointer items-center p-0.5 outline-none transition-[background-color] duration-hover ease-out after:absolute after:-inset-1.5 after:content-[''] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background data-checked:bg-primary data-unchecked:bg-foreground/16 data-disabled:cursor-not-allowed data-disabled:opacity-64 data-[mixed]:bg-input",
        switchTrackClassName[size],
        className,
      )}
      data-size={size}
      data-slot="switch"
      data-mixed={mixed ? "" : undefined}
      // Base UI overwrites aria-checked even with undefined; pass it only for mixed state.
      {...(mixed ? { "aria-checked": "mixed" as const } : {})}
      {...props}
    >
      <SwitchPrimitive.Thumb
        className={cn(
          "pointer-events-none block shrink-0 transition-transform duration-popup ease-out",
          switchThumbClassName[size],
          mixed ? cn(halfway[size], "opacity-70") : travel[size],
        )}
        data-slot="switch-thumb"
      />
    </SwitchPrimitive.Root>
  );
}

export { Switch };
