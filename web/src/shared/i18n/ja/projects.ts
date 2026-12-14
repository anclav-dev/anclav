/* Japanese for a profile's projects (part of `../ja.ts`). */
export const jaProjects: Record<string, string> = {
  'Projects': 'プロジェクト',
  '{n} project|{n} projects': '{n} 件のプロジェクト',
  'Add project': 'プロジェクトを追加',
  'Loading projects': 'プロジェクトを読み込み中',
  'No projects yet.': 'プロジェクトはまだありません。',
  'Not syncing': '同期停止中',
  'Syncing {n}': '同期中：{n}',
  'Synced': '同期済み',
  '{count} conflict|{count} conflicts': '{count} 件の競合',
  '{count} file|{count} files': '{count} 件のファイル',
  '{n} held back|{n} held back': '{n} 件を保留中',
  '{n} not synced|{n} not synced': '{n} 件が未同期',
  'More for {name}': '{name} のその他の操作',
  'Copy path {path}': 'パス {path} をコピー',
  'Copied {path}': '{path} をコピーしました',
  'Show in Finder': 'Finder で表示',
  'Remove…': '削除…',
  'In the machine': 'マシン内',
  'Ignored': '除外対象',
  'Build outputs and system files only': 'ビルド成果物とシステムファイルのみ',
  'Syncs while the machine runs.': 'マシンの稼働中に同期します。',
  'Both sides were edited: the newer version stays, the other is kept beside it.':
    '両側で編集されました：新しい方が残り、もう一方は横に保存されます。',
  '{n} file held back|{n} files held back': '{n} 件のファイルを保留中',
  '{n} to review|{n} to review': '確認待ち {n} 件',
  '{n} file to review|{n} files to review': '確認待ちのファイル {n} 件',
  'Review': '確認',
  'The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.':
    'マシンがこのファイルを変更しました。このコンピュータ上のツールが自動で実行するファイルのため、このバージョンを承認した場合にのみ反映されます。',
  'Loading the machine’s version': 'マシン側のバージョンを読み込み中',
  'Accept': '承認',
  'Not text, or too long to show here: review it with anclav project diff.':
    'テキストではないか長すぎるためここで表示できません。anclav project diff で確認してください。',
  'The same as the file on this computer.': 'このコンピュータ上のファイルと同一です。',
  '{n} path is not synced: unreadable, or a link out of the project.|{n} paths are not synced: unreadable, or links out of the project.':
    '{n} 件のパスは同期されません（読み取り不可、またはプロジェクト外へのリンク）。',
  'The machine changed {n} file that comes from this computer only (editor settings): it was put back.|The machine changed {n} files that come from this computer only (editor settings): they were put back.':
    'マシンがこのコンピュータ専用（エディタ設定など）のファイル {n} 件を変更したため、元に戻しました。',
  'Stop syncing «{name}»?': '「{name}」の同期を停止しますか？',
  'Remove project': 'プロジェクトを削除',
  'Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.':
    'ファイルは一切削除されません。このコンピュータのフォルダとマシン内の ~/work/{name} はそのまま残ります。',
  'Kept in sync with ~/work/{name} in the machine while it runs.':
    '稼働中はマシン内の ~/work/{name} と同期を維持します。',
  'Name in the machine': 'マシン内での名前',
  'This name is visible inside the machine.': 'この名前がマシン内から見えます。',
  'Show all {n}': 'すべて表示 ({n})',
  'Also skip': '追加で除外',
  'Also skip…': '追加で除外…',
  'Parent folder': '親フォルダへ',
  'Show hidden folders': '隠しフォルダを表示',
  'Hide hidden folders': '隠しフォルダを隠す',
  'Choose in Finder…': 'Finder で選択…',
  'Folder path or filter': 'フォルダパスまたはフィルタ',
  'Quick folders': 'クイックフォルダ',
  'Path breadcrumbs': 'パスの階層',
  'Loading folders': 'フォルダを読み込み中',
  'No folders match «{query}».': '「{query}」に一致するフォルダはありません。',
  'No subfolders here.': 'サブフォルダはありません。',
  'Showing the first 500 folders. Type a path above to open another.':
    '先頭 500 件のフォルダを表示しています。別の場所を開くには上にパスを入力してください。',
  'Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.':
    '名前、*.ext、prefix* をスペース区切りで指定します。ビルド成果物とシステムファイルは常に除外されます。',
  'The machine': 'マシン',
  'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.|The machine changed files that tools on this computer run by themselves. Each waits until you accept it.':
    'マシンがこのコンピュータ上のツールで自動実行されるファイルを変更しました。承認されるまで保留されます。',
  "It names this computer's home folder, so it stays on this computer.|They name this computer's home folder, so they stay on this computer.":
    'このコンピュータのホームフォルダへのパスを含むため、このコンピュータにのみ保持されます。',
  '{n} file kept in the machine|{n} files kept in the machine': '{n} 件のファイルをマシン内に保持',
  'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.|The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.':
    'このコンピュータからのみ提供するファイル（git 設定、フック等）についてマシン側に独自のバージョンがあるため、取り込みません。',
  'Host build bridge': 'ホストビルドブリッジ',
  'Refresh build scripts': 'ビルドスクリプトを再読み込み',
  'Run builds on this computer': 'このコンピュータでビルドを実行',
  'Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.':
    'このコンピュータ上のオフラインサンドボックス内、または同期されたプロジェクト内で直接 Xcode やビルドツールを実行します。',
  'Copy command': 'コマンドをコピー',
  'Copied command': 'コマンドをコピーしました',
  'Changing this setting takes effect the next time the machine starts.':
    'この設定の変更は次回のマシン起動時に反映されます。',
  'Loading build script status': 'ビルドスクリプトの状態を読み込み中',
  'Attach a project above to run sandboxed host builds.':
    'サンドボックス化されたホストビルドを実行するには、上でプロジェクトを接続してください。',
  'No build scripts': 'ビルドスクリプトなし',
  'Approved': '承認済み',
  'Approval required': '承認が必要',
  'Folder unreadable': 'フォルダを読み取れません',
  'Approve': '承認',
  'Revoke': '取り消す',
  '+{n} more': '他 {n} 件',
  'Restricted': '制限',
  'Full': 'フル',
  'Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.':
    'フルモードでは、オフラインサンドボックスやスクリプト承認なしで、このコンピュータの同期されたプロジェクトフォルダ内で cargo、swift、xcodebuild、xcrun、codesign、open、npm、pnpm を直接実行します。コマンドはこのコンピュータのネットワーク、ファイルシステム、キーチェーンに制限なくアクセスできます。信頼できるプロファイルでのみ有効にしてください。',
  'Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.':
    'マシン内でそのまま使えるコマンド: xcodebuild、xcrun、swift、codesign、open（および host-build 経由の cargo、npm、pnpm）。コマンドはオフラインサンドボックスなしでこのコンピュータ上で直接実行され、このコンピュータのネットワーク、ファイルシステム、キーチェーンに制限なくアクセスできます。',
  'Host build bridge changed to {mode}': 'ホストビルドブリッジを「{mode}」に変更しました',
  'Host build bridge changed to {mode}: applies after a restart':
    'ホストビルドブリッジを「{mode}」に変更しました: 再起動後に反映されます',
  'Host access: Full': 'ホストアクセス: フル',
  'Host access mode': 'ホストアクセスモード',
  'Enable full host access?': 'フルホストアクセスを有効にしますか？',
  'Enable full access': 'フルアクセスを有効にする',
}
