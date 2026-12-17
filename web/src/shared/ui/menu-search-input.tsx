import { SearchIcon } from "lucide-react";

import { Input, type InputProps } from "./input";
import { Spinner } from "./spinner";

/** A menu's filter field, drawn like `ComboboxSearchInput` so every searchable popup matches. */
export function MenuSearchInput({
  busy = false,
  onKeyDown,
  ...props
}: Omit<InputProps, "className" | "size" | "unstyled" | "nativeInput"> & { busy?: boolean }) {
  return (
    <div className="min-w-0 shrink-0 px-2 pt-1.5 pb-1">
      <div className="relative -translate-y-px border-b border-border/60 pb-1.5 transition-colors focus-within:border-foreground/50">
        {busy ? (
          <Spinner
            aria-hidden="true"
            size="md"
            tone="muted"
            className="pointer-events-none absolute top-1.5 left-0"
          />
        ) : (
          <SearchIcon
            aria-hidden="true"
            className="pointer-events-none absolute top-1.5 left-0 size-4 shrink-0 text-muted-foreground/60"
          />
        )}
        <Input
          {...props}
          className="rounded-none bg-transparent text-sm [&_input]:ps-5 [&_input]:font-sans"
          size="sm"
          unstyled
          onKeyDown={(event) => {
            // Menu typeahead would otherwise take the letters; arrows still reach the items.
            if (event.key !== "ArrowDown" && event.key !== "Escape") event.stopPropagation();
            onKeyDown?.(event);
          }}
        />
      </div>
    </div>
  );
}

