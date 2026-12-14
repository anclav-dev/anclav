import { cva, type VariantProps } from "class-variance-authority";
import { SearchIcon } from "lucide-react";
import type * as React from "react";

import { cn } from '~/shared/lib/cn';
import { Button } from '~/shared/ui/button';
import { Input, type InputProps } from '~/shared/ui/input';

const inputGroupVariants = cva(
  "relative inline-flex h-8 w-full min-w-0 items-center rounded-md border text-base text-foreground transition-[border-color] duration-hover ease-out sm:h-7 has-data-[size=sm]:h-7 sm:has-data-[size=sm]:h-6 has-data-[size=lg]:h-9 sm:has-data-[size=lg]:h-8 has-[textarea]:h-auto has-data-[align=block-end]:h-auto has-data-[align=block-start]:h-auto has-data-[align=block-end]:flex-col has-data-[align=block-start]:flex-col has-[input[aria-invalid],textarea[aria-invalid]]:border-destructive/32 focus-within:border-foreground/50 focus-within:has-[input[aria-invalid],textarea[aria-invalid]]:border-destructive/64 has-[input:disabled,textarea:disabled]:opacity-64 has-[input:focus-visible,textarea:focus-visible]:ring-1 has-[input:focus-visible,textarea:focus-visible]:ring-inset has-[input:focus-visible,textarea:focus-visible]:ring-ring sm:text-sm has-autofill:bg-foreground/8 has-data-[align=inline-start]:**:[[data-size=sm]_input]:ps-1.5 has-data-[align=inline-end]:**:[[data-size=sm]_input]:pe-1.5 *:[[data-slot=input-control],[data-slot=textarea-control]]:contents has-[[data-align=block-start],[data-align=block-end]]:**:[input]:h-auto has-data-[align=inline-start]:**:[input]:ps-2 has-data-[align=inline-end]:**:[input]:pe-2 has-data-[align=block-end]:**:[input]:pt-1.5 has-data-[align=block-start]:**:[input]:pb-1.5 **:[textarea]:min-h-20.5 **:[textarea]:resize-none **:[textarea]:py-[calc(--spacing(3)-1px)] **:[textarea]:max-sm:min-h-23.5",
  {
    defaultVariants: {
      variant: "default",
      size: "default",
    },
    variants: {
      size: {
        default: null,
        lg: "h-9 sm:h-8",
      },
      variant: {
        default:
          "border-input bg-field not-focus-within:not-has-[input[aria-invalid],textarea[aria-invalid]]:not-has-[input:disabled,textarea:disabled]:any-hover:border-foreground/32",
        ghost:
          "border-transparent bg-transparent shadow-none hover:bg-muted/40 has-[input:focus-visible,textarea:focus-visible]:bg-field",
        spotlight:
          "h-11 shrink-0 rounded-none border-0 border-b border-border/60 bg-transparent shadow-none sm:h-11 focus-within:border-border/60 has-[input:focus-visible,textarea:focus-visible]:ring-0",
      },
    },
  },
);

function InputGroup({
  className,
  variant,
  size,
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof inputGroupVariants>) {
  return (
    <div
      className={cn(inputGroupVariants({ variant, size }), className)}
      data-slot="input-group"
      role="group"
      {...props}
    />
  );
}

const inputGroupAddonVariants = cva(
  "[&_svg]:-mx-0.5 flex h-auto cursor-text select-none items-center justify-center gap-2 leading-none in-[[data-slot=input-group]:has([data-slot=input-control],[data-slot=textarea-control])]:[&_svg:not([class*='size-'])]:size-4.5 sm:in-[[data-slot=input-group]:has([data-slot=input-control],[data-slot=textarea-control])]:[&_svg:not([class*='size-'])]:size-4 not-has-[button]:**:[svg:not([class*='opacity-'])]:opacity-80",
  {
    defaultVariants: {
      align: "inline-start",
    },
    variants: {
      align: {
        "block-end":
          "order-last w-full justify-start px-[calc(--spacing(3)-1px)] pb-[calc(--spacing(3)-1px)] [.border-t]:pt-[calc(--spacing(3)-1px)] [[data-size=sm]+&]:px-[calc(--spacing(2.5)-1px)]",
        "block-start":
          "order-first w-full justify-start px-[calc(--spacing(3)-1px)] pt-[calc(--spacing(3)-1px)] [.border-b]:pb-[calc(--spacing(3)-1px)] [[data-size=sm]+&]:px-[calc(--spacing(2.5)-1px)]",
        "inline-end":
          "has-[>:last-child[data-slot=badge]]:-me-1.5 has-[>button]:-me-2 order-last pe-[calc(--spacing(3)-1px)] has-[>kbd:last-child]:me-[-0.35rem] [[data-size=sm]+&]:pe-[calc(--spacing(2.5)-1px)]",
        "inline-start":
          "has-[>:last-child[data-slot=badge]]:-ms-1.5 has-[>button]:-ms-2 order-first ps-[calc(--spacing(3)-1px)] has-[>kbd:last-child]:ms-[-0.35rem] [[data-size=sm]+&]:ps-[calc(--spacing(2.5)-1px)]",
      },
    },
  },
);

function InputGroupAddon({
  className,
  align = "inline-start",
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof inputGroupAddonVariants>) {
  return (
    <div
      className={cn(inputGroupAddonVariants({ align }), className)}
      data-align={align}
      data-slot="input-group-addon"
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        const target = e.target as HTMLElement;
        const isInteractive = target.closest(
          "button, a, input, select, textarea, [role='button'], [role='combobox'], [role='listbox'], [data-slot='select-trigger']",
        );
        if (isInteractive) return;
        e.preventDefault();
        const parent = e.currentTarget.parentElement;
        const input = parent?.querySelector<HTMLInputElement | HTMLTextAreaElement>(
          "input, textarea",
        );
        if (input && !parent?.querySelector("input:focus, textarea:focus")) {
          input.focus();
        }
      }}
      {...props}
    />
  );
}

function InputGroupInput({ className, ...props }: InputProps) {
  return <Input className={className} unstyled {...props} />;
}

/** A button inside the field's box, after or before the text. A press keeps
 *  the field's focus: a field that reads its text when it loses focus must not
 *  lose it to its own button. It reads in the field's own size. */
function InputGroupButton({ className, ...props }: Omit<React.ComponentProps<typeof Button>, "variant" | "size">) {
  return (
    <Button
      variant="ghost-muted"
      size="xs"
      className={cn("sm:text-sm", className)}
      onMouseDown={(e) => e.preventDefault()}
      {...props}
    />
  );
}

/** A search field: the magnifier is an addon of the field's own box, before
 *  the text. An icon laid over an `Input` from outside is hidden in the light
 *  theme, where the field paints an opaque background over it. `className`
 *  places the field (width, margins); `size` is the input's. */
function SearchInput({
  className,
  size = "default",
  variant,
  ...props
}: Omit<InputProps, "className" | "variant"> & {
  className?: string;
  variant?: VariantProps<typeof inputGroupVariants>["variant"];
}) {
  const small = size === "sm" || size === "compact";
  return (
    <InputGroup className={className} variant={variant} data-slot="search-input">
      <InputGroupAddon>
        <SearchIcon aria-hidden className={cn("text-muted-foreground", small ? "size-3.5" : "size-4")} />
      </InputGroupAddon>
      <InputGroupInput size={size} {...props} />
    </InputGroup>
  );
}

export { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput, SearchInput };
