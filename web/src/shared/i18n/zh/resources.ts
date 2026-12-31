/* Simplified Chinese for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const zhResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': '删除旧镜像',
  'Delete old images automatically': '自动删除旧镜像',
  'After an import, images no machine and no profile needs are deleted.':
    '导入新镜像后，自动删除不再被任何虚拟机或配置使用的旧镜像。',
  'Old images': '旧镜像',
  'Freed {size}': '已释放 {size}',
  'Resources': '资源',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Machines': '虚拟机',
  'Stop unused machines': '自动停止闲置虚拟机',
  'Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.':
    '无活动一段时间后自动停止虚拟机。实时检测网络流量、CPU、终端与 SSH 输入输出、文件同步和安装任务——仅打开的闲置终端或后台 IDE 连接不会阻止休眠。',
  'Auto-stop': '自动停止',
  'Idle status': '闲置状态',
  'Keep awake': '保持唤醒',
  'Keep awake enabled': '已开启保持唤醒',
  'Idle timer starts when running': '运行后开始计算闲置时间',
  'Prevent this machine from stopping automatically while idle.':
    '防止此虚拟机在闲置时自动停止。',
  'Automatic stop does not apply to Direct VPS machines.':
    'Direct VPS 主机不适用自动停止。',
  'Auto-stop ready': '自动停止已就绪',
  'Auto-stop off': '自动停止已关闭',
  'Idle': '闲置中',
  'Stops in {time}': '{time} 后停止',
  'Snoozed · stops in {time}': '已推迟 · {time} 后停止',
  'Stopping in {time}': '{time} 后将停止',
  'Stopping soon': '即将停止',
  'Active\u0004idle': '活跃',
  'Active · {reason}': '活跃 · {reason}',
  'network traffic': '网络流量',
  'CPU {n}%': 'CPU {n}%',
  'CPU load': 'CPU 负载',
  'SSH activity': 'SSH 活动',
  'terminal input': '终端输入',
  'browser activity': '浏览器活动',
  'file sync': '文件同步',
  'installing': '正在安装',
  'port traffic': '端口流量',
  'snoozed': '已推迟',
  '{n}s': '{n}秒',
  '{n}m': '{n}分钟',
  '{n}h': '{n}小时',
  '{h}h {m}m': '{h}小时{m}分',
  '<1m': '<1分钟',
  '+30 min': '+30 分钟',
  'Auto-stop warning': '自动停止提醒',
  'No activity detected. Extend the timer or keep this machine awake.':
    '未检测到活动。可延长时间或保持此虚拟机唤醒。',
  'Stop after': '闲置停止时间',
  '{n} minute|{n} minutes': '{n} 分钟',
  'Give memory back': '自动回收空闲内存',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    '闲置数分钟后，虚拟机将未使用的内存归还此电脑；下次启动浏览器会稍慢片刻。',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · CPU {cpu}%',
  'Uses now': '当前占用',
  'What the machine takes of this computer’s memory and processor right now.':
    '虚拟机当前占用的此电脑内存与处理器资源。',
  'The app {app} · machines {machines}': '应用 {app} · 虚拟机 {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': '虚拟机可能会占满全部处理器核心。',
  'More than this computer can give without slowing down.':
    '超过此电脑在不卡顿前提下可分配的资源上限。',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    '超过此电脑当前可用磁盘空间：若虚拟机写满该容量，磁盘空间将会耗尽。',
  'Custom value…': '自定义数值…',
  'Enter a number.': '请输入数字。',
  'Enter a whole number.': '请输入整数。',
  'Enter a number above zero.': '请输入大于 0 的数字。',
  'Write the unit as MB or GB.': '单位请填写 MB 或 GB。',
  'From {min} to {max}': '范围：{min} 至 {max}',
  'At least {min}': '至少 {min}',
  'At most {max}': '最多 {max}',
  'Unit: {unit}': '单位：{unit}',
  'cores': '核',
  'GB': 'GB',
  'MB': 'MB',
  'A real limit: cores of this computer the machine may use.':
    '实际配额：此虚拟机最多可使用的此电脑 CPU 核心数。',
  'A real limit: the most of this computer’s memory the machine may take.':
    '实际配额：此虚拟机最多可占用的此电脑内存上限。',
  'This computer: {host} free · Recommended: {recommended}': '此电脑：{host} 可用 · 推荐：{recommended}',
  'Use recommended': '使用推荐配置',
  'Recommended: {specs}': '推荐：{specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    '在此电脑上使用 AES-256 加密保护此配置的磁盘。',
  'Encrypt environment…': '加密环境…',
  'Enable when creating a server profile.': '需在创建服务器配置时启用。',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    '“{name}”中的所有文件、应用和浏览器数据都将完整保留在此电脑上的 AES-256 加密容器中。',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    '加密密钥会自动保存在 anclav 的保险库中，无需记忆额外密码。',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    '此转换为单向操作；若中途中断，现有磁盘将保持原样不受影响。',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    '加密完成后，此配置文件中现有的未加密快照将被删除。',
  'Currently using {size} on disk.': '当前占用磁盘空间 {size}。',
  'Encrypting…': '正在加密…',
  'Environment encrypted': '环境已加密',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    '环境已加密，但部分未加密残留文件无法删除。请检查配置文件文件夹。',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': '磁盘快照',
  'New snapshot': '新建快照',
  'Instant copy-on-write backup of this profile’s disk.': '此配置磁盘的即时写时复制备份。',
  'Snapshot label': '快照标签',
  'Taking…': '正在创建…',
  'Take snapshot': '创建快照',
  'Loading snapshots': '正在加载快照',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    '暂无快照。在执行高风险更改前创建快照，即可一键回滚。',
  'Restoring…': '正在恢复…',
  'Restore': '恢复',
  'Delete snapshot': '删除快照',
  'Restore snapshot?': '恢复快照？',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    '要恢复快照“{name}”吗？自那时以来对当前磁盘所做的更改将被替换。',
  'Delete snapshot?': '删除快照？',
  'Delete snapshot «{name}»? This cannot be undone.': '确定删除快照“{name}”吗？此操作无法撤销。',
  'Snapshot created': '快照已创建',
  'Back up the current disk first?': '先备份当前磁盘？',
  'Back up and restore': '备份并恢复',
  'The older snapshot {name} has no recorded disk size and may be incomplete. anclav will back up the current disk before restoring this snapshot.': '旧快照「{name}」未记录磁盘大小，可能不完整。恢复前，anclav 会备份当前磁盘。',
  'The disk image is empty or its size differs from the snapshot record.': '磁盘映像为空或大小与快照记录不符。',
  'Restore did not finish. You can find backup {id} in the snapshot list.': '恢复未完成。可在快照列表中找到备份 {id}。',
  'Snapshot restored. The previous disk is in the snapshot list.': '快照已恢复。可在快照列表中找到原来的磁盘。',
  'Snapshot restored': '快照已恢复',
  'Snapshot deleted': '快照已删除',
  'This snapshot is not there any more.': '此快照已不存在。',
  'This snapshot identifier is not valid.': '此快照标识符无效。',
  'Give the snapshot a label or leave it blank.': '请为快照输入标签或留空。',
  'A snapshot label is at most {max} characters.': '快照标签最多 {max} 个字符。',
  'A snapshot label cannot hold control characters.': '快照标签不能包含控制字符。',
  'A profile can keep at most {max} snapshots.': '每个配置最多保留 {max} 个快照。',
  'Start the machine once to initialize its disk before creating a snapshot.':
    '请先启动虚拟机一次以初始化磁盘，然后再创建快照。',
  'This snapshot does not match the profile’s current encryption setting.':
    '此快照与该配置当前的加密设置不匹配。',
  'The encrypted container is still mounted. Stop the machine and try again.':
    '加密容器仍处于挂载状态。请停止虚拟机后重试。',
  'Snapshots are only available for local profiles.': '快照仅适用于本地配置。',
  'Encryption setting changed since this snapshot.': '自此快照创建以来加密设置已更改。',
  'Stop & encrypt': '停止并加密',
  'Wait for the machine to finish changing state.': '请等待机器完成状态切换。',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': '安全停止此机器并将其磁盘转换为 AES-256 加密容器。',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': '短暂停止机器，创建即时写时复制快照，然后重新启动。',
  'Stop & take snapshot': '停止并创建快照',
  'Stop & restore': '停止并恢复',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': '停止机器并恢复快照 {name}？此后对磁盘的更改将被替换。',
  'Timed out waiting for the machine to stop.': '等待机器停止超时。',
  // Browser sleep, inactive tab discard & laptop power (ADR 0033 Stage 2).
  'Sleep idle browser': '休眠空闲浏览器',
  'Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.':
    '关闭浏览器窗口达到设定时间后自动退出配置文件浏览器。下次打开时自动恢复标签页；同样适用于 Direct VPS。',
  'Sleep browser after': '浏览器休眠等待',
  'Unload inactive tabs': '卸载非活跃标签页',
  'Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.':
    '卸载后台标签页以节省内存。跳过固定、正在播放音频和通话中的标签页；休眠标签页会显示淡虚线环。',
  'Unload tabs after': '标签页卸载等待',
  'Power': '电源',
  'Shorter idle timeout on battery': '使用电池时缩短空闲超时',
  'Uses a shorter idle timeout for local machines when this computer runs on battery.':
    '当本机使用电池供电时，为本地机器采用更短的空闲自动停止时间。',
  'Turn on Stop unused machines above to use a shorter battery timeout.':
    '请先在上方开启“停止未使用的机器”，再启用电池短超时设置。',
  'Stop on battery after': '电池供电时停止等待',
  'Stop local machines on low battery': '低电量时停止本地机器',
  'Stops local machines without Keep awake when unplugged; remote servers are never affected.':
    '未接电源且电量过低时，停止未开启“保持唤醒”的本地机器；不会影响远程服务器。',
  'Below {n}%': '低于 {n}%',
  // Host resource pressure sidebar notice (ADR 0033 Stage 3).
  'High memory usage': '内存占用过高',
  'High CPU load': 'CPU 负载过高',
  'High system load': '系统负载过高',
  'Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.':
    '本机磁盘仅剩 {free} 可用空间。请清理空间或停止未使用的机器，以避免写入错误。',
  'This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.':
    '本机磁盘即将写满。请清理空间或停止未使用的机器，以避免写入错误。',
  'anclav machines are loading the processor': 'anclav 机器正在占用处理器',
  'Processor busy with other programs': '处理器被其他程序占用',
  'anclav machines are using a lot of memory': 'anclav 机器占用了大量内存',
  'Memory taken by other programs': '内存被其他程序占用',
  'This computer’s processor is under sustained heavy load.': '本机处理器持续处于高负载状态。',
  'anclav machines are using {part} of this computer’s processor. Stop one you don’t need to restore responsiveness.':
    'anclav 机器占用了本机处理器的 {part}。请停止不需要的机器以恢复流畅度。',
  'The processor is loaded both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    '处理器同时被 anclav 机器（占 {part}）和其他程序占用。停止不需要的机器只能部分缓解。',
  'This computer is loaded by other programs: anclav machines use {part} of the processor. Close programs you don’t need.':
    '本机被其他程序占用：anclav 机器只占处理器的 {part}。请关闭不需要的程序。',
  'This computer is running low on memory.': '本机可用内存不足。',
  'anclav machines are holding {part} of this computer’s memory. Stop one you don’t need to free memory.':
    'anclav 机器占用了本机内存的 {part}。请停止不需要的机器以释放内存。',
  'Memory is taken both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    '内存同时被 anclav 机器（占 {part}）和其他程序占用。停止不需要的机器只能部分缓解。',
  'Memory is taken by other programs: anclav machines hold {part} of it. Close programs you don’t need.':
    '内存被其他程序占用：anclav 机器只占其中的 {part}。请关闭不需要的程序。',
  'less than 1%': '不到 1%',
  '{n}%': '{n}%',
  '{memory} of memory': '内存 {memory}',
  '{memory} of memory · processor {cpu}': '内存 {memory} · 处理器 {cpu}',
  'Dismiss notice': '忽略提示',
  'Until it clears': '恢复前不再提示',
  'For 1 hour': '1 小时内',
  'Until tomorrow': '直到明天',
  'bridge to this computer': '连接本机的桥',
  // Automatic stop reasons, persistent stop notice, and profile resource cards.
  'Stopped due to inactivity': '因闲置已停止',
  'Stopped due to low battery': '因电量过低已停止',
  'Stopped due to low battery ({percent}%)': '因电量过低已停止（{percent}%）',
  'Stopped with an error': '出错停止',
  'Stopped due to inactivity; its disk and files are kept': '因闲置已停止；磁盘和文件均已保留',
  'Stopped due to low battery; its disk and files are kept': '因电量过低已停止；磁盘和文件均已保留',
  'Stopped due to low battery ({percent}%); its disk and files are kept': '因电量过低已停止（{percent}%）；磁盘和文件均已保留',
  'Hide this notice': '隐藏此提示',
  'It was stopped due to low battery; start it again': '因电量过低已停止；重新启动它',
  'Processor use of this machine over the last 5 minutes': '此虚拟机过去 5 分钟的处理器占用',
  'Memory this machine takes from this computer over the last 5 minutes': '此虚拟机过去 5 分钟占用的本机内存',
  'Space this profile takes on disk out of its limit': '此配置在磁盘上已占用的空间及其上限',
  'This profile runs directly on your server': '此配置直接在你的服务器上运行',
  'Snapshot pages': '快照分页',
  'Back up the current disk before restoring this older snapshot.':
    '恢复此旧快照前，请先备份当前磁盘。',
}
