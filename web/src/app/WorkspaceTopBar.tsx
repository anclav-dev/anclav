/* Compact drag/rescue top bar shown on Overview only when the sidebar is
   collapsed (so macOS traffic lights and the collapsed toggle stay clear). */

export function WorkspaceTopBar({ rescue }: { rescue: boolean }) {
  return (
    <div
      data-workspace-bar
      data-tauri-drag-region
      data-rescue-inset={rescue ? '' : undefined}
      className="flex h-(--workspace-topbar-height) shrink-0 items-center justify-end gap-2 border-b border-border/60 px-3 narrow:hidden"
    />
  )
}
