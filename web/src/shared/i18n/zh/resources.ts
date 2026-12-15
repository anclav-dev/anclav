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
  'Stopped while unused': '因闲置已停止',
  'Machines': '虚拟机',
  'Stop unused machines': '自动停止闲置虚拟机',
  'With no terminal, ssh session, browser, install or sync, a machine stops by itself.':
    '当没有终端、SSH 会话、浏览器、安装任务或项目同步活动时，虚拟机将自动停止。',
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
  'Host: {host} free · Recommended: {recommended}': '此电脑：{host} 可用 · 推荐：{recommended}',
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
}
