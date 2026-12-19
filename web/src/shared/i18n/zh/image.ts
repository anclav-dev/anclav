/* Simplified Chinese for the guest image's download (`features/image/`, the
   `imageRelease` errors; part of `../zh.ts`). */
export const zhImage: Record<string, string> = {
  'The download was cancelled.': '下载已取消。',
  'Download again': '重新下载',
  'Build locally': '本地构建',
  'Finish setup': '完成设置',
  'The download was stopped; what arrived is kept for the next try.':
    '下载已暂停；已下载部分已保留，下次将继续下载。',
  'Downloaded straight from this computer, not through a profile’s exit.':
    '直接经由本机网络下载，不经过配置的网络出口。',
  'Updates': '更新',
  'Download {size}': '下载 {size}',
  'Check for updates': '检查更新',
  // First-run setup checklist (`app/NoImageScreen.tsx`, `app/SetupChecklistRows.tsx`).
  'Set up anclav': '初始化 anclav',
  'Set up once on this computer before starting your first private machine.':
    '在启动第一台私密虚拟机之前，仅需在此电脑上完成一次设置。',
  'Checked automatically before installation. {direct}': '安装前会自动校验。{direct}',
  'Retry checking for a release, or import a built image folder.':
    '重试检查发行版，或导入本地构建的镜像文件夹。',
  'Unavailable': '不可用',
  'Manual import': '手动导入',
  'Downloading…': '正在下载…',
  'Verifying…': '正在校验…',
  'Installing…': '正在安装…',
  'SSH hosts': 'SSH 主机',
  'Lets external editors and terminal tools connect directly by profile name. Optional — change anytime in Settings.':
    '允许外部编辑器和终端工具直接按配置名称连接。可选——可随时在设置中更改。',
  'Import folder…': '导入文件夹…',
  'Import another folder…': '导入其他文件夹…',
  "No administrator password required · This computer's network settings are never modified.":
    '无需管理员密码 · 绝不修改此电脑的网络设置。',
  // Camoufox browser release checker.
  'Checks GitHub Releases directly from this computer.': '直接从此电脑检查 GitHub Releases。',
  'Up to date · {version}': '已是最新 · {version}',
  'Update available': '有可用更新',
  'View changelog': '查看更新日志',
  'Current {current}': '当前 {current}',
  'Latest': '最新',
  'Pre-release': '预发布版',
  'Published {date}': '发布于 {date}',
  'No release notes provided.': '未提供更新说明。',
  'A Linux arm64 asset is not attached to this release yet.': '此版本尚未附带 Linux arm64 安装包。',
  'Check image update': '检查镜像更新',
  'GitHub Releases rate limit reached. Try again in a few minutes.':
    '已触发 GitHub Releases 请求频率限制，请几分钟后再试。',
  'A proxy or filter on this network blocked the request to GitHub Releases.':
    '此网络上的代理或过滤器拦截了对 GitHub Releases 的请求。',
  'A proxy or security software on this network intercepts secure connections, so GitHub Releases could not be verified.':
    '此网络上的代理或安全软件拦截了安全连接，因此无法验证 GitHub Releases。',
  'This computer finds its proxy through an automatic configuration, which anclav does not use. In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.':
    '此电脑通过自动配置获取代理，而 anclav 不使用该配置。请在终端中运行：launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port>（填入你的代理地址），然后退出并重新打开 anclav。',
  'Checking GitHub Releases timed out. Try again later.': '检查 GitHub Releases 超时，请稍后重试。',
  'Could not reach GitHub Releases from this computer. Check your internet connection.':
    '无法从此电脑访问 GitHub Releases，请检查网络连接。',
  'GitHub Releases returned an unreadable response.': 'GitHub Releases 返回了无法解析的响应。',
  'Download & install': '下载并安装',
  'Downloads directly from GitHub Releases on this computer, not through a profile’s exit.':
    '直接在此电脑上从 GitHub Releases 下载，不经过配置文件的出口。',
  'Download VM runtime': '下载 VM 运行时',
  'Install local runtime': '安装本地运行时',
  'VM runtime': 'VM 运行时',
  'Local VM runtime ready': '本地 VM 运行时已就绪',
  'VM runtime installed and verified. You are ready to start.': 'VM 运行时已安装并验证。您可以开始使用了。',
  'VM runtime download': 'VM 运行时下载',
  'A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.': '此电脑上已有就绪的 VM 运行时（{path}）。无需下载，一键即可安装。',
  'Looking for the VM runtime…': '正在查找 VM 运行时…',
  'The published VM runtime is for another version of anclav. Update the app, import a folder, or build it locally.': '已发布的 VM 运行时适用于其他版本的 anclav。请更新应用、导入文件夹或在本地构建。',
  'No VM runtime is published yet. Import an existing runtime folder or build it locally.': '尚未发布 VM 运行时。请导入现有运行时文件夹或在本地构建。',
  'VM runtime imported': '已导入 VM 运行时',
  'A newer VM runtime is published. {direct}': '已发布新版 VM 运行时。{direct}',
  'The VM runtime is up to date.': 'VM 运行时已是最新。',
  'No VM runtime is published yet: build it yourself and import it.': '尚未发布 VM 运行时：请自行构建并导入。',
  'The published VM runtime is for another version of anclav: update the app.': '已发布的 VM 运行时适用于其他版本的 anclav：请更新应用。',
  'Newer VM runtimes are downloaded from this computer and checked before use.': '新版 VM 运行时会从此电脑下载，并在使用前进行校验。',
  'Downloading the VM runtime… {done} of {total}': '正在下载 VM 运行时… {done} / {total}',
  'Checking the VM runtime…': '正在校验 VM 运行时…',
  'Installing the VM runtime…': '正在安装 VM 运行时…',
  'VM runtime installed': 'VM 运行时已安装',
  'Your VM runtime is outdated. Update it before starting a machine.': '您的 VM 运行时已过时。请先更新后再启动机器。',
  'No VM runtime installed yet. Finish setup before starting a machine.': '尚未安装 VM 运行时。请先完成设置再启动机器。',
  'Runtime': '运行时',
  'Every machine boots this VM runtime; its disk keeps what you install.': '每台机器都从此 VM 运行时启动；其磁盘会保留您安装的内容。',
  'No VM runtime yet': '尚未安装 VM 运行时',
  'Machines need one to start: import the folder of a built VM runtime.': '机器启动需要运行时：请导入已构建的 VM 运行时文件夹。',
  'Browser {version} is installed and will be used the next time a machine starts.': '浏览器 {version} 已安装，将在下次启动机器时使用。',
  'Browser {version} is downloaded and will be used once a VM runtime with the Browser component is installed.': '浏览器 {version} 已下载，在安装包含浏览器组件的 VM 运行时后即可使用。',
  'Browser download': '浏览器下载',
  'No newer signed VM runtime is published yet. Build or import an updated runtime when ready.': '尚未发布更新的已签名 VM 运行时。准备好后可自行构建或导入。',
  'Browser updates are delivered inside signed VM runtimes. Checks GitHub Releases directly from this computer.': '浏览器更新随已签名的 VM 运行时发布。直接从此电脑检查 GitHub Releases。',
  'The browser download was cancelled.': '已取消浏览器下载。',
  'No Browser component in the current VM runtime.': '当前 VM 运行时不包含浏览器组件。',
  'Installing Browser {version}…': '正在安装浏览器 {version}…',
  'Downloading Browser {version}… {done} of {total}': '正在下载浏览器 {version}… {done} / {total}',
  'Downloading Browser {version}…': '正在下载浏览器 {version}…',
  'Create first profile': '创建第一个配置文件',
  'Automatic updates': '自动更新',
  'Check for app and system image updates on startup; download signed app updates in the background.':
    '启动时检查应用和系统镜像更新；在后台下载已签名的应用更新。',
  'System image': '系统镜像',
  'System image is up to date': '系统镜像已是最新版本',
  'New system image ready ({size}). Restart profiles after downloading to apply.':
    '新系统镜像已就绪（{size}）。下载完成后重启配置文件即可应用。',
  'New system image ready. Restart profiles after downloading to apply.':
    '新系统镜像已就绪。下载完成后重启配置文件即可应用。',
  'Not installed locally': '未在本地安装',
  'System image update': '系统镜像更新',
  'Restart a profile after updating to apply the new image. Your files, cookies, and settings stay intact.':
    '更新后重启配置文件即可应用新镜像。你的文件、Cookie 和设置都会完整保留。',
  'Download image': '下载镜像',
  'Downloading image': '正在下载镜像',
  'Verifying image…': '正在校验镜像…',
  'Installing image…': '正在安装镜像…',
  'Image update failed': '镜像更新失败',
  'System image updated. Restart a profile to apply it.':
    '系统镜像已更新，重启配置文件即可应用。',

  // Profile system image update banner.
  'Update image': '更新镜像',
  'A newer system image is available': '有新版系统镜像可用',
  'Downloading system image ({pct}%)': '正在下载系统镜像 ({pct}%)',
  'The update installs in the background. Restart running machines afterward to apply it.': '更新将在后台安装。完成后请重启正在运行的虚拟机以应用更新。',
  'Download the latest VM runtime image, then restart this machine to apply it.': '下载最新的 VM 运行时镜像，然后重启此虚拟机以应用更新。',
}
