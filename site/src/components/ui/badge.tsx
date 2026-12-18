import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { Slot } from "radix-ui"

const badgeVariants = cva(
  "group/badge inline-flex h-5 w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-sm border border-transparent px-2 py-0.5 text-xs font-medium whitespace-nowrap transition-colors duration-[120ms] ease-vb focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 [&>svg]:pointer-events-none [&>svg]:size-3!",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground [a]:hover:bg-primary-hover",
        secondary: "bg-secondary text-secondary-foreground [a]:hover:bg-surface-hover",
        destructive: "bg-destructive/15 text-danger [a]:hover:bg-destructive/25",
        outline: "border-border-strong bg-surface-raised text-muted-foreground [a]:hover:bg-surface-hover [a]:hover:text-foreground",
        ghost: "hover:bg-surface-hover hover:text-muted-foreground",
        link: "text-primary underline-offset-4 hover:underline",
        protected: "border-[#1F5C3E] bg-[#0E2A1D] text-[#5BE49B]",
        blocked: "border-[#5C2430] bg-[#2C1416] text-[#FF6B6B]",
        withheld: "border-[#5C431C] bg-[#2A1F0E] text-[#F5B94A]",
        neutral: "border-border-strong bg-surface-raised text-muted-foreground",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function Badge({
  className,
  variant = "default",
  asChild = false,
  ...props
}: React.ComponentProps<"span"> &
  VariantProps<typeof badgeVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : "span"

  return (
    <Comp
      data-slot="badge"
      data-variant={variant}
      className={cn(badgeVariants({ variant }), className)}
      {...props}
    />
  )
}

export { Badge, badgeVariants }
