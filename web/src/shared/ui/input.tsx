import { Input as InputPrimitive } from "@base-ui/react/input";
import type * as React from "react";

import { cn } from '~/shared/lib/cn';

type InputProps = Omit<InputPrimitive.Props & React.RefAttributes<HTMLInputElement>, "size"> & {
  size?: "sm" | "compact" | "default" | "lg" | number;
  font?: "default" | "mono";
  unstyled?: boolean;
  /** `bare` — no border or fill, for a field that sits in a toolbar or a box
   *  of its own (a filter, a search line, a name being edited); it keeps the
   *  shared focus ring. */
  variant?: "default" | "bare";
  nativeInput?: boolean;
};

function Input({
  className,
  size = "default",
  font = "default",
  unstyled = false,
  nativeInput = false,
  variant = "default",
  ...props
}: InputProps) {
  const bare = variant === "bare";
  const inputClassName = cn(
    "h-full w-full min-w-0 rounded-[inherit] px-[calc(--spacing(2)-1px)] outline-none placeholder:text-placeholder [transition:background-color_5000000s_ease-in-out_0s]",
    size === "compact" && "text-xs",
    props.type === "search" &&
      "[&::-webkit-search-cancel-button]:appearance-none [&::-webkit-search-decoration]:appearance-none [&::-webkit-search-results-button]:appearance-none [&::-webkit-search-results-decoration]:appearance-none",
    props.type === "number" &&
      "[appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none",
    props.type === "file" &&
      "text-muted-foreground file:me-3 file:bg-transparent file:font-medium file:text-foreground file:text-sm",
  );
  let inputElement: React.ReactElement;

  if (nativeInput) {
    const { style, onValueChange: _onValueChange, ...nativeInputProps } = props;
    const nativeStyle = typeof style === "function" ? undefined : style;

    inputElement = (
      <input
        className={inputClassName}
        data-slot="input"
        size={typeof size === "number" ? size : undefined}
        style={nativeStyle}
        {...(nativeInputProps as React.ComponentProps<"input">)}
      />
    );
  } else {
    inputElement = (
      <InputPrimitive
        className={inputClassName}
        data-slot="input"
        size={typeof size === "number" ? size : undefined}
        {...props}
      />
    );
  }

  return (
    <span
      className={
        cn(
          bare &&
            "relative inline-flex w-full rounded-md text-foreground has-disabled:opacity-64 has-focus-visible:ring-2 has-focus-visible:ring-inset has-focus-visible:ring-ring",
          !unstyled && !bare &&
            "relative inline-flex w-full rounded-md border border-input bg-field text-base text-foreground transition-[border-color] duration-hover ease-out not-focus-within:not-has-aria-invalid:not-has-disabled:any-hover:border-foreground/32 has-aria-invalid:border-destructive/32 focus-within:border-foreground/50 focus-within:has-aria-invalid:border-destructive/64 has-disabled:opacity-64 has-focus-visible:ring-1 has-focus-visible:ring-inset has-focus-visible:ring-ring sm:text-sm has-autofill:bg-foreground/8",
          !unstyled && !bare && size === "sm" && "rounded-sm",
          // The whole box sits on the height scale (docs/DESIGN.md):
          // 28 default and compact, 24 small, 32 large; one step taller on touch.
          size === "sm" ? "h-7 sm:h-6" : size === "lg" ? "h-9 sm:h-8" : size === "compact" ? "h-7" : "h-8 sm:h-7",
          font === "mono" && "font-mono tabular-nums",
          className,
        ) || undefined
      }
      data-size={size}
      data-slot="input-control"
    >
      {inputElement}
    </span>
  );
}

export { Input, type InputProps };
