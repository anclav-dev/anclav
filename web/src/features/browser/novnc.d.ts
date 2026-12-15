/* The subset of noVNC's `RFB` interface used by the browser view; the
   package ships no types. */
declare module '@novnc/novnc' {
  export default class RFB extends EventTarget {
    constructor(target: HTMLElement, urlOrChannel: string | object, options?: { shared?: boolean })
    scaleViewport: boolean
    resizeSession: boolean
    clipViewport: boolean
    focusOnClick: boolean
    background: string
    compressionLevel: number
    qualityLevel: number
    disconnect(): void
    focus(): void
    clipboardPasteFrom(text: string): void
    /** `code`: the key's place, or '' to send the keysym alone. */
    sendKey(keysym: number, code: string, down?: boolean): void
  }
}
