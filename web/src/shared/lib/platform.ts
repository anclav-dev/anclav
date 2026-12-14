/* Pure host desktop platform detection (`mac` vs `linux`) with zero side-effect imports. */

export type DesktopPlatform = 'mac' | 'linux'

export function desktopPlatform(
  userAgent: string = typeof navigator === 'object' ? (navigator.userAgent ?? '') : '',
): DesktopPlatform {
  return /\bLinux\b|\bX11\b/.test(userAgent) && !/Android|Macintosh|Mac OS/.test(userAgent) ? 'linux' : 'mac'
}
