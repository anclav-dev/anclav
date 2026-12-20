/* Pure host desktop platform detection (`mac` vs `linux` vs `windows`) with zero side-effect imports. */

export type DesktopPlatform = 'mac' | 'linux' | 'windows'

export function desktopPlatform(
  userAgent: string = typeof navigator === 'object' ? (navigator.userAgent ?? '') : '',
): DesktopPlatform {
  if (/\bWindows\b/i.test(userAgent)) return 'windows'
  if (/\bLinux\b|\bX11\b/.test(userAgent) && !/Android|Macintosh|Mac OS/.test(userAgent)) return 'linux'
  return 'mac'
}
