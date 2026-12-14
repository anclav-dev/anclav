/* Restarting a machine: the power mark whose ring ends in an arrow, so it does
   not read as reloading a page. Drawn like the lucide icons around it (24 grid,
   stroke 2, round ends) and sized by the same classes. */
import type { SVGProps } from 'react'

export function RestartIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none"
      stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M12 2v9" />
      <path d="M18.36 6.64a9 9 0 1 1-12.72 0" />
      <path d="M1.64 6.64h4v4" />
    </svg>
  )
}
