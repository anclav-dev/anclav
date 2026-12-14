/* Simplified Chinese for a profile's projects (part of `../zh.ts`). */
export const zhProjects: Record<string, string> = {
  'Projects': '项目',
  '{n} project|{n} projects': '{n} 个项目',
  'Add project': '添加项目',
  'Loading projects': '正在加载项目',
  'No projects yet.': '暂无项目。',
  'Not syncing': '未同步',
  'Syncing {n}': '正在同步 {n}',
  'Synced': '已同步',
  '{count} conflict|{count} conflicts': '{count} 处冲突',
  '{count} file|{count} files': '{count} 个文件',
  '{n} held back|{n} held back': '{n} 项暂留',
  '{n} not synced|{n} not synced': '{n} 项未同步',
  'More for {name}': '更多 {name} 操作',
  'Copy path {path}': '复制路径 {path}',
  'Copied {path}': '已复制 {path}',
  'Show in Finder': '在访达中显示',
  'Remove…': '移除…',
  'In the machine': '虚拟机内路径',
  'Ignored': '忽略项',
  'Build outputs and system files only': '仅忽略构建产物与系统文件',
  'Syncs while the machine runs.': '虚拟机运行时自动双向同步。',
  'Both sides were edited: the newer version stays, the other is kept beside it.':
    '两端均有修改：保留较新版本，另一版本保存在同目录旁。',
  '{n} file held back|{n} files held back': '{n} 个文件被暂留',
  '{n} to review|{n} to review': '{n} 项待审查',
  '{n} file to review|{n} files to review': '{n} 个文件待审查',
  'Review': '审查',
  'The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.':
    '虚拟机修改了此文件，而此电脑上的工具可能会自动执行它。仅在你批准此版本后才会同步到此电脑。',
  'Loading the machine’s version': '正在加载虚拟机中的版本',
  'Accept': '批准',
  'Not text, or too long to show here: review it with anclav project diff.':
    '非文本文件或内容过长，无法在此显示：请使用 anclav project diff 审查。',
  'The same as the file on this computer.': '与此电脑上的文件一致。',
  '{n} path is not synced: unreadable, or a link out of the project.|{n} paths are not synced: unreadable, or links out of the project.':
    '{n} 个路径未同步：不可读取或链接指向项目外部。',
  'The machine changed {n} file that comes from this computer only (editor settings): it was put back.|The machine changed {n} files that come from this computer only (editor settings): they were put back.':
    '虚拟机修改了 {n} 个仅来自此电脑的文件（编辑器设置）：已还原。',
  'Stop syncing «{name}»?': '停止同步“{name}”？',
  'Remove project': '移除项目',
  'Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.':
    '不会删除任何文件：此电脑上的文件夹与虚拟机中的 ~/work/{name} 均保持不变。',
  'Kept in sync with ~/work/{name} in the machine while it runs.':
    '虚拟机运行时与其中的 ~/work/{name} 保持同步。',
  'Name in the machine': '虚拟机内名称',
  'This name is visible inside the machine.': '此名称对虚拟机内部可见。',
  'Show all {n}': '显示全部 {n} 项',
  'Also skip': '额外忽略',
  'Also skip…': '额外忽略…',
  'Parent folder': '上级文件夹',
  'Show hidden folders': '显示隐藏文件夹',
  'Hide hidden folders': '隐藏隐藏文件夹',
  'Choose in Finder…': '在访达中选择…',
  'Folder path or filter': '文件夹路径或筛选',
  'Quick folders': '常用位置',
  'Path breadcrumbs': '路径导航',
  'Loading folders': '正在加载文件夹',
  'No folders match «{query}».': '没有匹配“{query}”的文件夹。',
  'No subfolders here.': '此处没有子文件夹。',
  'Showing the first 500 folders. Type a path above to open another.':
    '仅显示前 500 个文件夹。请在上方输入路径打开其他目录。',
  'Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.':
    '输入文件名、*.ext 或 prefix*，以空格分隔。构建产物与系统文件默认已忽略。',
  'The machine': '虚拟机',
  'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.|The machine changed files that tools on this computer run by themselves. Each waits until you accept it.':
    '虚拟机修改了此电脑上的工具可能会自动执行的文件，需经你批准后才会同步。',
  "It names this computer's home folder, so it stays on this computer.|They name this computer's home folder, so they stay on this computer.":
    '其中包含此电脑主文件夹路径，因此仅保留在此电脑上。',
  '{n} file kept in the machine|{n} files kept in the machine': '{n} 个文件仅保留在虚拟机内',
  'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.|The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.':
    '虚拟机对仅由此电脑单向同步的文件（git 配置、钩子等）有自己的版本：不会同步回来。',
  'Host build bridge': '本机构建桥接',
  'Refresh build scripts': '刷新构建脚本',
  'Run builds on this computer': '在此电脑上运行构建',
  'Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.':
    '在此电脑上的离线沙箱中或直接在同步的项目里运行 Xcode 与构建工具。',
  'Copy command': '复制命令',
  'Copied command': '已复制命令',
  'Changing this setting takes effect the next time the machine starts.':
    '更改此设置将在虚拟机下次启动时生效。',
  'Loading build script status': '正在加载构建脚本状态',
  'Attach a project above to run sandboxed host builds.':
    '请在上方挂载项目以运行沙箱化的本机构建。',
  'No build scripts': '无构建脚本',
  'Approved': '已批准',
  'Approval required': '需要批准',
  'Folder unreadable': '文件夹不可读',
  'Approve': '批准',
  'Revoke': '撤销',
  '+{n} more': '另外 {n} 项',
  'Restricted': '受限',
  'Full': '完整',
  'Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.':
    '完整模式会在此电脑的同步项目文件夹中直接运行 cargo、swift、xcodebuild、xcrun、codesign、open、npm 和 pnpm，不使用离线沙箱或脚本审批。命令对此电脑的网络、文件系统和钥匙串拥有不受限制的访问权限。请仅在受信任的配置中启用。',
  'Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.':
    '虚拟机内可直接调用以下命令：xcodebuild、xcrun、swift、codesign 和 open（以及通过 host-build 调用的 cargo、npm 和 pnpm）。这些命令会在此电脑上不使用离线沙箱直接运行，并对此电脑的网络、文件系统和钥匙串拥有不受限制的访问权限。',
  'Host build bridge changed to {mode}': '本机构建桥接已切换为「{mode}」',
  'Host build bridge changed to {mode}: applies after a restart':
    '本机构建桥接已切换为「{mode}」：重启后生效',
  'Host access: Full': '宿主机访问：完全',
  'Host access mode': '宿主机访问模式',
  'Enable full host access?': '启用完全宿主机访问？',
  'Enable full access': '启用完全访问',
}
