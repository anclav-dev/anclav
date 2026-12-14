/* A file's icon by its name (veil's `FileGlyph`): the kind shows by the
   icon's shape, not a colour (docs/DESIGN.md §6). */
import {
  FileArchiveIcon, FileCode2Icon, FileCogIcon, FileIcon, FileImageIcon, FileJsonIcon, FileLockIcon,
  FileTerminalIcon, FileTextIcon, FileTypeIcon,
} from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import { fileKindOf, type FileKind } from '~/shared/lib/file-kind'

const KIND_ICON: Record<FileKind, typeof FileIcon> = {
  code: FileCode2Icon, data: FileJsonIcon, text: FileTextIcon, style: FileTypeIcon, image: FileImageIcon,
  shell: FileTerminalIcon, config: FileCogIcon, lock: FileLockIcon, archive: FileArchiveIcon, other: FileIcon,
}

export function FileGlyph({ name, className }: { name: string; className?: string }) {
  const Icon = KIND_ICON[fileKindOf(name)]
  return <Icon aria-hidden className={cn('size-3.5 shrink-0 text-muted-foreground', className)} />
}
