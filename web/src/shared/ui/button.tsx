import { mergeProps } from "@base-ui/react/merge-props";
import { useRender } from "@base-ui/react/use-render";
import { cva, type VariantProps } from "class-variance-authority";
import type * as React from "react";
import { useId } from "react";

import { cn } from '~/shared/lib/cn';
import { visibleText } from '~/shared/lib/hidden-chars';
import { isMacPlatform, shortcutLabel } from '~/shared/lib/keybindings';
import { ActionKeys, HintDescription } from "./hint";
import { Tooltip, TooltipPopup, TooltipTrigger } from "./tooltip";
import { VisibleText } from "./visible-text";

const buttonVariants = cva(
  // Shape (docs/DESIGN.md): radius 6 (4 at 24 px and below), one
  // hairline border, no shadow; height 28 by default, 24 small, 32 large.
  "[--control-icon-color:currentColor] [&_svg]:-mx-0.5 relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap rounded-md border font-medium text-base outline-none transition-[background-color,border-color,color,transform] duration-press ease-out [&:active:not([aria-haspopup])]:scale-[0.98] motion-reduce:transition-none motion-reduce:active:scale-100 pointer-coarse:after:absolute pointer-coarse:after:size-full pointer-coarse:after:min-h-11 pointer-coarse:after:min-w-11 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-64 aria-disabled:cursor-not-allowed aria-disabled:opacity-64 sm:text-sm [&_svg:not([class*='text-'])]:text-[var(--control-icon-color)] [&_svg:not([class*='size-'])]:size-4.5 sm:[&_svg:not([class*='size-'])]:size-4 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    defaultVariants: {
      size: "default",
      variant: "default",
    },
    variants: {
      size: {
        compact:
          "h-7 px-[calc(--spacing(2)-1px)] text-xs sm:text-xs [&_svg:not([class*='size-'])]:size-3.5 sm:[&_svg:not([class*='size-'])]:size-3.5",
        default: "h-8 px-[calc(--spacing(3)-1px)] sm:h-7",
        // A 32 px square: the composer's send and stop, a phone header's back.
        icon: "size-9 sm:size-8",
        "icon-micro":
          "size-5 rounded-sm p-0 [&_svg:not([class*='size-'])]:size-3 sm:[&_svg:not([class*='size-'])]:size-3",
        "icon-sm": "size-8 sm:size-7",
        "icon-xs":
          "size-7 sm:size-6 not-in-data-[slot=input-group]:[&_svg:not([class*='size-'])]:size-4 sm:not-in-data-[slot=input-group]:[&_svg:not([class*='size-'])]:size-3.5",
        // The one large action of a page or a dialog: 32 px.
        lg: "h-9 px-[calc(--spacing(4)-1px)] sm:h-8",
        micro:
          "h-5 gap-1 rounded-sm px-[calc(--spacing(1.5)-1px)] text-2xs sm:text-2xs [&_svg:not([class*='size-'])]:size-3 sm:[&_svg:not([class*='size-'])]:size-3",
        sm: "h-8 px-[calc(--spacing(2.5)-1px)] sm:h-7",
        xs: "h-7 rounded-sm px-[calc(--spacing(2)-1px)] text-sm sm:h-6 sm:text-xs [&_svg:not([class*='size-'])]:size-4 sm:[&_svg:not([class*='size-'])]:size-3.5",
      },
      variant: {
        // The one primary action of a section: fill only. A disabled primary
        // is grey, not a dimmed orange.
        default:
          "border-transparent bg-primary text-primary-foreground [:hover,[data-pressed]]:bg-primary/90 disabled:border-border/60 disabled:bg-muted disabled:text-muted-foreground disabled:opacity-100 aria-disabled:border-border/60 aria-disabled:bg-muted aria-disabled:text-muted-foreground aria-disabled:opacity-100",
        // Filled red: only the confirm button of a dialog that deletes.
        destructive:
          "border-transparent bg-destructive text-foreground [:hover,[data-pressed]]:bg-destructive/90",
        "destructive-outline":
          "border-input text-destructive-foreground [:hover,[data-pressed]]:border-destructive/64 [:hover,[data-pressed]]:bg-destructive/8",
        // A button that floats over content (the timeline's «To the end»): a
        // popup surface above canvas/dialogs with a crisp border, no shadow.
        floating:
          "[--control-icon-color:var(--muted-foreground)] border-input bg-popup text-muted-foreground [:hover,[data-pressed]]:border-foreground/32 [:hover,[data-pressed]]:text-foreground",
        ghost:
          "[--control-icon-color:var(--muted-foreground)] border-transparent text-foreground data-pressed:bg-accent [:hover,[data-pressed]]:bg-accent",
        "ghost-muted":
          "[--control-icon-color:currentColor] border-transparent text-muted-foreground data-pressed:bg-accent [:hover,[data-pressed]]:bg-accent [:hover,[data-pressed]]:text-foreground",
        "ghost-destructive":
          "[--control-icon-color:currentColor] border-transparent text-muted-foreground data-pressed:bg-accent [:hover,[data-pressed]]:bg-accent [:hover,[data-pressed]]:text-destructive",
        link: "border-transparent underline-offset-4 [:hover,[data-pressed]]:underline",
        outline:
          "[--control-icon-color:var(--muted-foreground)] border-input text-foreground [:hover,[data-pressed]]:border-foreground/32 [:hover,[data-pressed]]:bg-accent",
        secondary:
          "border-transparent bg-secondary text-secondary-foreground [:active,[data-pressed]]:bg-accent [:hover,[data-pressed]]:bg-accent",
        // Compact elevated surface button/chip (e.g. Overview «Continue» strip):
        // calm field fill lifted above canvas, crisp input border and hover.
        surface:
          "[--control-icon-color:var(--muted-foreground)] border-input bg-field text-foreground [:hover,[data-pressed]]:border-foreground/32 [:hover,[data-pressed]]:bg-accent",
        "warning-outline":
          "border-warning/32 bg-warning-surface text-warning-foreground [:hover,[data-pressed]]:bg-warning/24",
      },
    },
  },
);

type ButtonVariant = NonNullable<VariantProps<typeof buttonVariants>["variant"]>;
type ButtonSize = NonNullable<VariantProps<typeof buttonVariants>["size"]>;

interface ButtonProps extends useRender.ComponentProps<"button"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

function Button({ className, variant, size, render, ...props }: ButtonProps) {
  const typeValue: React.ButtonHTMLAttributes<HTMLButtonElement>["type"] = render
    ? undefined
    : "button";

  const defaultProps = {
    className: cn(buttonVariants({ className, size, variant })),
    "data-slot": "button",
    type: typeValue,
  };

  return useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(defaultProps, props),
    render,
  });
}

export { Button, buttonVariants, type ButtonSize, type ButtonVariant };

/** A button that is only an icon (docs/DESIGN.md §7): its words are the
 *  accessible name and the hint's title, the same words in both; `hint` adds
 *  a grey line with what it does, `action`/`shortcut` the keys that do the
 *  same. Quiet and 24 px by default, like the icons of an action row. A label
 *  may hold a machine's text: it shows with its hidden characters marked. The
 *  grey line (or the disabled reason) is also its accessible description, and
 *  a disabled one's box takes keyboard focus, which opens the reason. */
export function IconButton({
  label,
  hint,
  action,
  shortcut,
  disabledHint,
  hintSide = "top",
  size = "icon-xs",
  variant = "ghost-muted",
  children,
  ...props
}: Omit<ButtonProps, "aria-label" | "title" | "render"> & {
  label: string;
  hint?: React.ReactNode;
  /** An action id from `KEY_ACTIONS`: the person's own keys, live. */
  action?: string;
  /** Fixed keys, written as in `keybindings` («mod+w»). */
  shortcut?: string;
  /** Why it is disabled, shown while it is: the hint then sits on a box
   *  around the button, since a disabled button takes no pointer. */
  disabledHint?: string;
  /** Where the hint opens: above, or below for a control in a top bar
   *  (docs/DESIGN.md §15), right under it. */
  hintSide?: "top" | "bottom";
}) {
  const id = useId();
  const why = props.disabled ? disabledHint : undefined;
  const described = (why ?? hint) ? id : undefined;
  const button = (
    <Button {...props} size={size} variant={variant} aria-label={visibleText(label)} aria-describedby={described}>
      {children}
    </Button>
  );
  const keys = action ? <ActionKeys action={action} /> : shortcut ? shortcutLabel(shortcut, isMacPlatform()) : undefined;
  const trigger = disabledHint === undefined ? button : (
    <span data-slot="hint-box" className="inline-flex rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring" tabIndex={why ? 0 : undefined}
      aria-describedby={why ? described : undefined}>
      {button}
    </span>
  );
  return (
    <>
      <Tooltip>
        <TooltipTrigger render={trigger}>{trigger.props.children}</TooltipTrigger>
        <TooltipPopup side={hintSide} align={hintSide === "bottom" ? "end" : "center"} hint={why ?? hint} shortcut={why ? undefined : keys}><VisibleText text={label} /></TooltipPopup>
      </Tooltip>
      {described ? <HintDescription id={described}>{why ?? hint}</HintDescription> : null}
    </>
  );
}

const inlineButtonVariants = cva(
  "inline-flex shrink-0 cursor-pointer items-center gap-0.5 font-medium underline-offset-2 transition-colors duration-press ease-out [text-align:var(--inline-button-text-align,center)] [white-space:var(--inline-button-white-space,nowrap)] hover:underline focus-visible:outline-2 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-64",
  {
    defaultVariants: { tone: "default" },
    variants: {
      touchTarget: {
        padded: "pointer-coarse:min-h-11 pointer-coarse:px-1.5",
      },
      tone: {
        default: "text-foreground",
        muted: "text-muted-foreground hover:text-foreground",
        destructive: "text-destructive/80 hover:text-destructive",
        // A fold or «show all» toggle under a block — quiet text that steps up
        // to the foreground, no underline, regular weight.
        quiet: "gap-1 font-normal text-muted-foreground hover:text-foreground hover:no-underline",
        // A link-coloured action inside a table or a line of text.
        link: "font-normal text-info-foreground",
        // A link in content that the app opens itself.
        accent: "font-normal text-primary",
        // A caption that opens its part — quiet text over a dotted line (a
        // border, so a cut single-line caption keeps it).
        dotted:
          "border-b border-dotted border-muted-foreground/70 pb-px font-normal text-muted-foreground leading-tight hover:border-foreground/70 hover:text-foreground hover:no-underline",
        picker:
          "gap-1 text-foreground decoration-from-font underline-offset-4 data-popup-open:underline",
      },
    },
  },
);

export function InlineButton({
  className,
  tone,
  touchTarget,
  render,
  ...props
}: useRender.ComponentProps<"button"> & VariantProps<typeof inlineButtonVariants>) {
  const defaultProps = {
    className: cn(inlineButtonVariants({ tone, touchTarget }), className),
    "data-slot": "inline-button",
    type: render ? undefined : ("button" as const),
  };
  return useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(defaultProps, props),
    render,
  });
}
