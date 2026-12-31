/* Japanese for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const jaResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': '古いイメージを削除',
  'Delete old images automatically': '古いイメージを自動削除',
  'After an import, images no machine and no profile needs are deleted.':
    'インポート後、どのマシン・プロファイルも使用していないイメージを削除します。',
  'Old images': '古いイメージ',
  'Freed {size}': '{size} を解放しました',
  'Resources': 'リソース',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Machines': 'マシン',
  'Stop unused machines': '未使用のマシンを自動停止',
  'Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.':
    '操作がない状態が続くとマシンを自動で停止します。実際の通信量、CPU、ターミナルや SSH の入出力、ファイル同期、インストールを監視しており、開いたままの待機中ターミナルや IDE のバックグラウンド接続だけで起き続けることはありません。',
  'Auto-stop': '自動停止',
  'Idle status': '待機状態',
  'Keep awake': 'スリープしない',
  'Keep awake enabled': 'スリープ抑止が有効です',
  'Idle timer starts when running': '起動すると待機タイマーが開始されます',
  'Prevent this machine from stopping automatically while idle.':
    'このマシンが未使用でも自動停止しないようにします。',
  'Automatic stop does not apply to Direct VPS machines.':
    '自動停止は Direct VPS マシンには適用されません。',
  'Auto-stop ready': '自動停止待機中',
  'Auto-stop off': '自動停止オフ',
  'Idle': '待機中',
  'Stops in {time}': '{time} 後に停止',
  'Snoozed · stops in {time}': '延長中 · {time} 後に停止',
  'Stopping in {time}': '{time} 後に停止します',
  'Stopping soon': 'まもなく停止します',
  'Active\u0004idle': '稼働中',
  'Active · {reason}': '稼働中 · {reason}',
  'network traffic': 'ネットワーク通信',
  'CPU {n}%': 'CPU {n}%',
  'CPU load': 'CPU 負荷',
  'SSH activity': 'SSH アクティビティ',
  'terminal input': 'ターミナル入力',
  'browser activity': 'ブラウザ操作',
  'file sync': 'ファイル同期',
  'installing': 'インストール中',
  'port traffic': 'ポート通信',
  'snoozed': '延長中',
  '{n}s': '{n}秒',
  '{n}m': '{n}分',
  '{n}h': '{n}時間',
  '{h}h {m}m': '{h}時間{m}分',
  '<1m': '1分未満',
  '+30 min': '+30 分',
  'Auto-stop warning': '自動停止の警告',
  'No activity detected. Extend the timer or keep this machine awake.':
    'アクティビティが検出されません。タイマーを延長するか、スリープ抑止を有効にしてください。',
  'Stop after': '停止までの時間',
  '{n} minute|{n} minutes': '{n} 分',
  'Give memory back': 'メモリを返還',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    '数分間未使用になると確保したメモリを返還します。次回のブラウザ起動がわずかに長くなります。',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · CPU {cpu} %',
  'Uses now': '現在の使用量',
  'What the machine takes of this computer’s memory and processor right now.':
    'マシンが現在使用しているこのコンピュータのメモリとプロセッサ。',
  'The app {app} · machines {machines}': 'アプリ {app} · マシン {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': 'マシンがプロセッサ全体を使用する可能性があります。',
  'More than this computer can give without slowing down.':
    'このコンピュータが動作低下せずに割り当てられる量を超えています。',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    'このコンピュータのディスク空き容量を超えています。マシンが使い切ると容量不足になります。',
  'Custom value…': 'カスタム値…',
  'Enter a number.': '数値を入力してください。',
  'Enter a whole number.': '整数を入力してください。',
  'Enter a number above zero.': '0 より大きい数値を入力してください。',
  'Write the unit as MB or GB.': '単位は MB または GB で入力してください。',
  'From {min} to {max}': '{min}〜{max}',
  'At least {min}': '{min} 以上',
  'At most {max}': '{max} 以下',
  'Unit: {unit}': '単位：{unit}',
  'cores': 'コア',
  'GB': 'GB',
  'MB': 'MB',
  'A real limit: cores of this computer the machine may use.':
    '実際の上限：マシンが使用できるこのコンピュータのコア数。',
  'A real limit: the most of this computer’s memory the machine may take.':
    '実際の上限：マシンが使用できるこのコンピュータの最大メモリ量。',
  'This computer: {host} free · Recommended: {recommended}': 'このコンピューター: {host} 空き · 推奨: {recommended}',
  'Use recommended': '推奨値を使う',
  'Recommended: {specs}': '推奨: {specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    'このコンピュータ上でこのプロファイルのディスクを AES-256 暗号化で保護します。',
  'Encrypt environment…': '環境を暗号化…',
  'Enable when creating a server profile.': 'サーバープロファイルの作成時に有効にできます。',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    '「{name}」内のすべてのファイル、アプリ、ブラウザデータはこのコンピュータ上の AES-256 暗号化コンテナ内にそのまま保持されます。',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    '暗号化キーは anclav の保管庫に自動保存されるため、追加のパスワードを覚える必要はありません。',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    'この変換は一方向です。途中で中断されても、既存のディスクはそのまま残ります。',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    '暗号化が完了すると、このプロファイルの既存の未暗号化スナップショットは削除されます。',
  'Currently using {size} on disk.': '現在ディスク上で {size} を使用中です。',
  'Encrypting…': '暗号化中…',
  'Environment encrypted': '環境を暗号化しました',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    '環境を暗号化しましたが、一部の未暗号化ファイルを削除できませんでした。プロファイルフォルダを確認してください。',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': 'スナップショット',
  'New snapshot': '新しいスナップショット',
  'Instant copy-on-write backup of this profile’s disk.': 'このプロファイルのディスクを即座にコピーオンライトでバックアップします。',
  'Snapshot label': 'スナップショットのラベル',
  'Taking…': '作成中…',
  'Take snapshot': 'スナップショットを作成',
  'Loading snapshots': 'スナップショットを読み込み中',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    'スナップショットはまだありません。リスクのある変更の前に作成するとワンクリックでロールバックできます。',
  'Restoring…': '復元中…',
  'Restore': '復元',
  'Delete snapshot': 'スナップショットを削除',
  'Restore snapshot?': 'スナップショットを復元しますか？',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    'スナップショット「{name}」を復元しますか？それ以降のディスクへの変更は置き換えられます。',
  'Delete snapshot?': 'スナップショットを削除しますか？',
  'Delete snapshot «{name}»? This cannot be undone.': 'スナップショット「{name}」を削除しますか？元に戻せません。',
  'Snapshot created': 'スナップショットを作成しました',
  'Back up the current disk first?': '先に現在のディスクをバックアップしますか？',
  'Back up and restore': 'バックアップして復元',
  'The older snapshot {name} has no recorded disk size and may be incomplete. anclav will back up the current disk before restoring this snapshot.': '以前のスナップショット「{name}」にはディスクサイズの記録がなく、一部が欠けている可能性があります。復元前に anclav が現在のディスクをバックアップします。',
  'The disk image is empty or its size differs from the snapshot record.': 'ディスクイメージが空か、サイズがスナップショットの記録と一致しません。',
  'Restore did not finish. You can find backup {id} in the snapshot list.': '復元が完了しませんでした。バックアップ {id} はスナップショット一覧にあります。',
  'Snapshot restored. The previous disk is in the snapshot list.': '復元しました。以前のディスクはスナップショット一覧にあります。',
  'Snapshot restored': 'スナップショットを復元しました',
  'Snapshot deleted': 'スナップショットを削除しました',
  'This snapshot is not there any more.': 'このスナップショットはすでに存在しません。',
  'This snapshot identifier is not valid.': 'スナップショット ID が無効です。',
  'Give the snapshot a label or leave it blank.': 'スナップショットにラベルを入力するか空欄にしてください。',
  'A snapshot label is at most {max} characters.': 'スナップショットのラベルは最大 {max} 文字です。',
  'A snapshot label cannot hold control characters.': 'スナップショットのラベルに制御文字は含められません。',
  'A profile can keep at most {max} snapshots.': 'プロファイルごとに保持できるスナップショットは最大 {max} 件です。',
  'Start the machine once to initialize its disk before creating a snapshot.':
    'スナップショットを作成する前に、一度マシンを起動してディスクを初期化してください。',
  'This snapshot does not match the profile’s current encryption setting.':
    'このスナップショットはプロファイルの現在の暗号化設定と一致しません。',
  'The encrypted container is still mounted. Stop the machine and try again.':
    '暗号化コンテナがマウントされたままです。マシンを停止してから再試行してください。',
  'Snapshots are only available for local profiles.': 'スナップショットはローカルプロファイルでのみ利用できます。',
  'Encryption setting changed since this snapshot.': 'このスナップショットの作成後に暗号化設定が変更されました。',
  'Stop & encrypt': '停止して暗号化',
  'Wait for the machine to finish changing state.': 'マシンの状態変更が完了するまでお待ちください。',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': 'このマシンを安全に停止し、ディスクを AES-256 暗号化コンテナに変換します。',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': 'マシンを一時停止して即時コピーオンライトスナップショットを作成し、再起動します。',
  'Stop & take snapshot': '停止してスナップショット作成',
  'Stop & restore': '停止して復元',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': 'マシンを停止してスナップショット {name} を復元しますか？それ以降のディスク変更は置き換えられます。',
  'Timed out waiting for the machine to stop.': 'マシンの停止待機がタイムアウトしました。',
  // Browser sleep, inactive tab discard & laptop power (ADR 0033 Stage 2).
  'Sleep idle browser': 'アイドル状態のブラウザをスリープ',
  'Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.':
    'ウィンドウを閉じて指定時間が経過するとプロファイルのブラウザを終了します。タブは次回起動時に復元され、Direct VPS でも動作します。',
  'Sleep browser after': 'ブラウザをスリープするまでの時間',
  'Unload inactive tabs': '非アクティブなタブをアンロード',
  'Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.':
    'バックグラウンドタブをアンロードしてメモリを節約します。ピン留め、音声再生中、通話中のタブは除外され、スリープ中のタブには細い破線リングが表示されます。',
  'Unload tabs after': 'タブをアンロードするまでの時間',
  'Power': '電源',
  'Shorter idle timeout on battery': 'バッテリー駆動時はアイドル時間を短縮',
  'Uses a shorter idle timeout for local machines when this computer runs on battery.':
    'このコンピュータがバッテリー駆動のとき、ローカルマシンのアイドルタイムアウトを短くします。',
  'Turn on Stop unused machines above to use a shorter battery timeout.':
    'バッテリー駆動時の短縮タイムアウトを使うには、上の「未使用マシンを停止」をオンにしてください。',
  'Stop on battery after': 'バッテリー駆動時の停止時間',
  'Stop local machines on low battery': 'バッテリー残量低下時にローカルマシンを停止',
  'Stops local machines without Keep awake when unplugged; remote servers are never affected.':
    '電源未接続時にスリープ防止が無効なローカルマシンを停止します。リモートサーバーには影響しません。',
  'Below {n}%': '{n}% 未満',
  // Host resource pressure sidebar notice (ADR 0033 Stage 3).
  'High memory usage': 'メモリ使用量が高い',
  'High CPU load': 'CPU 負荷が高い',
  'High system load': 'システム負荷が高い',
  'Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.':
    'このコンピュータのディスク空き容量は残り {free} です。書き込みエラーを防ぐため、空き容量を確保するか未使用のマシンを停止してください。',
  'This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.':
    'このコンピュータのディスクがほぼ満杯です。書き込みエラーを防ぐため、空き容量を確保するか未使用のマシンを停止してください。',
  'anclav machines are loading the processor': 'anclav のマシンがプロセッサに負荷をかけています',
  'Processor busy with other programs': 'プロセッサがほかのプログラムで使われています',
  'anclav machines are using a lot of memory': 'anclav のマシンがメモリを多く使っています',
  'Memory taken by other programs': 'メモリがほかのプログラムで使われています',
  'This computer’s processor is under sustained heavy load.': 'このコンピュータのプロセッサに高い負荷が続いています。',
  'anclav machines are using {part} of this computer’s processor. Stop one you don’t need to restore responsiveness.':
    'anclav のマシンがこのコンピュータのプロセッサの {part} を使っています。応答性を取り戻すには、不要なマシンを停止してください。',
  'The processor is loaded both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    'プロセッサには anclav のマシン（{part}）とほかのプログラムの両方が負荷をかけています。不要なマシンを停止しても一部しか改善しません。',
  'This computer is loaded by other programs: anclav machines use {part} of the processor. Close programs you don’t need.':
    'このコンピュータはほかのプログラムで混み合っています。anclav のマシンが使っているのはプロセッサの {part} です。不要なプログラムを閉じてください。',
  'This computer is running low on memory.': 'このコンピュータの空きメモリが不足しています。',
  'anclav machines are holding {part} of this computer’s memory. Stop one you don’t need to free memory.':
    'anclav のマシンがこのコンピュータのメモリの {part} を使っています。メモリを空けるには、不要なマシンを停止してください。',
  'Memory is taken both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    'メモリは anclav のマシン（{part}）とほかのプログラムの両方が使っています。不要なマシンを停止しても一部しか改善しません。',
  'Memory is taken by other programs: anclav machines hold {part} of it. Close programs you don’t need.':
    'メモリはほかのプログラムで使われています。anclav のマシンが使っているのは {part} です。不要なプログラムを閉じてください。',
  'less than 1%': '1% 未満',
  '{n}%': '{n}%',
  '{memory} of memory': 'メモリ {memory}',
  '{memory} of memory · processor {cpu}': 'メモリ {memory} · プロセッサ {cpu}',
  'Dismiss notice': '通知を非表示',
  'Until it clears': '解消まで',
  'For 1 hour': '1 時間',
  'Until tomorrow': '明日まで',
  'bridge to this computer': 'このコンピューターへのブリッジ',
  // Automatic stop reasons, persistent stop notice, and profile resource cards.
  'Stopped due to inactivity': '無操作のため停止',
  'Stopped due to low battery': 'バッテリー残量低下のため停止',
  'Stopped due to low battery ({percent}%)': 'バッテリー残量低下のため停止（{percent}%）',
  'Stopped with an error': 'エラーで停止',
  'Stopped due to inactivity; its disk and files are kept': '無操作のため停止しました。ディスクとファイルは保持されています',
  'Stopped due to low battery; its disk and files are kept': 'バッテリー残量低下のため停止しました。ディスクとファイルは保持されています',
  'Stopped due to low battery ({percent}%); its disk and files are kept': 'バッテリー残量低下のため停止しました（{percent}%）。ディスクとファイルは保持されています',
  'Hide this notice': 'この通知を非表示',
  'It was stopped due to low battery; start it again': 'バッテリー残量低下のため停止しました。再度起動します',
  'Processor use of this machine over the last 5 minutes': 'このマシンの過去 5 分間のプロセッサ使用率',
  'Memory this machine takes from this computer over the last 5 minutes': 'このマシンが過去 5 分間にこのコンピューターから使用したメモリ',
  'Space this profile takes on disk out of its limit': '上限に対するこのプロファイルのディスク使用量',
  'This profile runs directly on your server': 'このプロファイルはサーバー上で直接実行されます',
  'Snapshot pages': 'スナップショットのページ',
  'Back up the current disk before restoring this older snapshot.':
    'この古いスナップショットを復元する前に、現在のディスクをバックアップしてください。',
}
