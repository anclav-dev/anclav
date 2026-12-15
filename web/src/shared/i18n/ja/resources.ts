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
  'Stopped while unused': '未使用のため停止',
  'Machines': 'マシン',
  'Stop unused machines': '未使用のマシンを自動停止',
  'With no terminal, ssh session, browser, install or sync, a machine stops by itself.':
    'ターミナル、SSH セッション、ブラウザ、インストール、同期がいずれも行われていない場合、マシンは自動的に停止します。',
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
  'Host: {host} free · Recommended: {recommended}': 'ホスト: {host} 空き · 推奨: {recommended}',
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
}
