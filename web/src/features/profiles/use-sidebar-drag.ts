/* HTML5 drag-and-drop hook for sidebar profile rows & folder drop targets.
   Works around macOS WKWebView quirks:
   - defers visual `draggingId` state past `dragstart` via `requestAnimationFrame`
     so mounting the ungrouped drop zone never cancels the native drag session;
   - calls `preventDefault()` on BOTH `dragenter` and `dragover`;
   - stops propagation on folder targets (including the dragged profile's own
     folder) so drops onto a folder never bubble to the outer ungrouped zone. */
import { useCallback, useEffect, useRef, useState, type DragEvent } from 'react'

import type { ProfileFolder, ProfileSummary } from '~/shared/api'

import type { RowDragProps } from './SidebarProfileRow'

export const PROFILE_DRAG_MIME = 'application/x-anclav-profile'
export const UNGROUPED_DROP = '__ungrouped__'

export type DragHandlers = {
  draggingId: string | null
  dropTarget: string | null
  rowProps: (profile: ProfileSummary) => RowDragProps | undefined
  onDragEnter: (targetKey: string, stop?: boolean) => (e: DragEvent) => void
  onDragOver: (targetKey: string, stop?: boolean) => (e: DragEvent) => void
  onDragLeave: (targetKey: string) => (e: DragEvent) => void
  onDrop: (folderId: string | null, stop?: boolean) => (e: DragEvent) => void
}

export function useSidebarDrag(
  canDrag: boolean,
  profiles: readonly ProfileSummary[],
  folders: readonly ProfileFolder[],
  onDropToFolder: (profileId: string, folderId: string | null) => void,
): DragHandlers {
  const [draggingId, setDraggingId] = useState<string | null>(null)
  const draggingIdRef = useRef<string | null>(null)
  const rafIdRef = useRef<number | null>(null)
  const [dropTarget, setDropTarget] = useState<string | null>(null)
  const [prevCanDrag, setPrevCanDrag] = useState(canDrag)

  if (prevCanDrag !== canDrag) {
    setPrevCanDrag(canDrag)
    if (!canDrag) {
      setDraggingId(null)
      setDropTarget(null)
    }
  }

  const cancelPendingRaf = useCallback(() => {
    if (rafIdRef.current !== null) {
      cancelAnimationFrame(rafIdRef.current)
      rafIdRef.current = null
    }
  }, [])

  const clearDrag = useCallback(() => {
    cancelPendingRaf()
    draggingIdRef.current = null
    setDraggingId(null)
    setDropTarget(null)
  }, [cancelPendingRaf])

  useEffect(() => cancelPendingRaf, [cancelPendingRaf])
  useEffect(() => {
    if (!canDrag) {
      cancelPendingRaf()
      draggingIdRef.current = null
    }
  }, [canDrag, cancelPendingRaf])

  const currentDragId = () => draggingIdRef.current ?? draggingId
  const isProfileDrag = (e: DragEvent) =>
    Boolean(currentDragId()) || Array.from(e.dataTransfer?.types ?? []).includes(PROFILE_DRAG_MIME)
  const isNoOpTarget = (targetKey: string) => {
    const id = currentDragId()
    const active = id ? profiles.find(p => p.id === id) : undefined
    if (!active) return false
    const activeFolder = active.folder && folders.some(f => f.id === active.folder)
      ? active.folder
      : null
    return targetKey === UNGROUPED_DROP ? activeFolder === null : activeFolder === targetKey
  }

  const handleHover = (targetKey: string, stop = false) => (e: DragEvent) => {
    if (!canDrag || !isProfileDrag(e)) return
    if (stop) e.stopPropagation()
    if (isNoOpTarget(targetKey)) {
      if (stop && dropTarget !== null) setDropTarget(null)
      return
    }
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    if (dropTarget !== targetKey) setDropTarget(targetKey)
  }
  const onDragLeave = (targetKey: string) => (e: DragEvent) => {
    if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
    if (dropTarget === targetKey) setDropTarget(null)
  }
  const onDrop = (folderId: string | null, stop = false) => (e: DragEvent) => {
    if (!canDrag || !isProfileDrag(e)) return
    if (stop) e.stopPropagation()
    const targetKey = folderId ?? UNGROUPED_DROP
    if (isNoOpTarget(targetKey)) {
      clearDrag()
      return
    }
    e.preventDefault()
    const profileId = e.dataTransfer?.getData(PROFILE_DRAG_MIME) || currentDragId()
    clearDrag()
    if (profileId) onDropToFolder(profileId, folderId)
  }
  const rowProps = (profile: ProfileSummary): RowDragProps | undefined => (canDrag ? {
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.dataTransfer.setData(PROFILE_DRAG_MIME, profile.id)
      e.dataTransfer.setData('text/plain', profile.id)
      e.dataTransfer.effectAllowed = 'move'
      cancelPendingRaf()
      draggingIdRef.current = profile.id
      rafIdRef.current = requestAnimationFrame(() => {
        rafIdRef.current = null
        if (draggingIdRef.current === profile.id) setDraggingId(profile.id)
      })
    },
    onDragEnd: clearDrag,
  } : undefined)

  return {
    draggingId,
    dropTarget,
    rowProps,
    onDragEnter: handleHover,
    onDragOver: handleHover,
    onDragLeave,
    onDrop,
  }
}
