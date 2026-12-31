/* Encrypted `.anclav` profile export & import strings — Japanese (`ja.ts`). */
export const jaBundle: Record<string, string> = {
  // Bundle errors (`bundle-words.ts`).
  'Passphrase must be at least {min} characters.': 'パスフレーズは{min}文字以上で入力してください。',
  'Passphrase is too long.': 'パスフレーズが長すぎます。',
  'This file is not a valid anclav profile package.': 'このファイルは有効な anclav プロファイルパッケージではありません。',
  'This profile package was created by a newer version of anclav.': 'このプロファイルパッケージは新しいバージョンの anclav で作成されました。',
  'Wrong passphrase or damaged profile package.': 'パスフレーズが違うか、プロファイルパッケージが破損しています。',
  'This profile package exceeds the allowed size limit.': 'このプロファイルパッケージは許可されたサイズ上限を超えています。',
  'Symbolic links cannot be used for profile packages.': 'プロファイルパッケージにシンボリックリンクは使用できません。',
  'Machine disk export is only available for profiles on this computer.': 'マシンディスクのエクスポートはこのコンピューター上のプロファイルでのみ利用できます。',
  'Machine disk export is not supported for encrypted profiles.': '暗号化されたプロファイルではマシンディスクのエクスポートはサポートされていません。',
  'Choose the profile package file again.': 'プロファイルパッケージファイルをもう一度選択してください。',

  // Machine events (`event-words.ts`).
  'Profile exported with disk': 'ディスク付きでプロファイルをエクスポートしました',
  'Profile exported': 'プロファイルをエクスポートしました',
  'Profile imported with disk': 'ディスク付きでプロファイルをインポートしました',
  'Profile imported': 'プロファイルをインポートしました',

  // Export dialog.
  'Export…': 'エクスポート…',
  'Export profile': 'プロファイルをエクスポート',
  'Exported «{name}» ({size})': '「{name}」をエクスポートしました ({size})',
  'Exporting…': 'エクスポート中…',
  'Choose location & export': '保存先を選んでエクスポート',
  'Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.':
    'このプロファイルの設定、ネットワーク出口、モジュール、デバイス情報を含む暗号化 .anclav パッケージを書き出します。このコンピューターのプロジェクトパスは除外されます。',
  'Only available for profiles on this computer.': 'このコンピューター上のプロファイルでのみ利用できます。',
  'Stop the machine first to include its disk safely.': 'ディスクを安全に含めるには、まずマシンを停止してください。',
  'No disk image has been created for this profile yet.': 'このプロファイルのディスクイメージはまだ作成されていません。',
  'Use v1 for older versions of anclav': '旧バージョンの anclav 用に v1 を使う',
  'Older versions of anclav cannot open v2 packages.': '旧バージョンの anclav では v2 パッケージを開けません。',
  'Exporting in v1 can take longer and produce a larger file.': 'v1 でのエクスポートは時間がかかり、ファイルが大きくなる場合があります。',
  'Older versions may still reject disks over 64 GiB.': '旧バージョンでは v1 でも 64 GiB を超えるディスクを読み込めない場合があります。',
  'Disk capacity exceeds {limit} GiB. You can export the profile without the disk.': 'ディスク容量が {limit} GiB を超えています。ディスクを含めずにプロファイルをエクスポートできます。',
  '{size} on disk (compressed inside the package).': 'ディスク上で {size}（パッケージ内で圧縮されます）。',
  'Include saved credentials and proxy auth': '保存済みの認証情報とプロキシ認証を含める',
  'Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.':
    'プロキシパスワード、WireGuard キー、プロバイダー API キー、シークレット変数、およびプロファイル保管庫のログイン情報と 2FA コード。',
  'Include machine disk and browser data': 'マシンディスクとブラウザーデータを含める',
  'At least {min} characters. Needed to unlock this package on import.':
    '{min}文字以上。インポート時にこのパッケージを解除するために必要です。',
  'Passphrases do not match.': 'パスフレーズが一致しません。',
  'Passphrase': 'パスフレーズ',
  'Show the passphrase': 'パスフレーズを表示',
  'Hide the passphrase': 'パスフレーズを隠す',
  'Confirm passphrase': 'パスフレーズの確認',

  // Import dialog.
  'Imported «{name}»': '「{name}」をインポートしました',
  'Import profile': 'プロファイルをインポート',
  'Review the unlocked package before creating a new profile.': '新しいプロファイルを作成する前に、解除されたパッケージの内容を確認してください。',
  'Choose an encrypted .anclav package and enter its passphrase.': '暗号化された .anclav パッケージを選択し、パスフレーズを入力してください。',
  'Back': '戻る',
  'Importing…': 'インポート中…',
  'Unlocking…': '解除中…',
  'Unlock package': 'パッケージを解除',
  'Package file': 'パッケージファイル',
  'No file selected': 'ファイルが選択されていません',
  'Change…': '変更…',
  'Choose file…': 'ファイルを選択…',
  'Included ({n} item)|Included ({n} items)': '含む（{n}件）',
  'Not included': '含まない',
  '{capacity} capacity · {allocated} on the source disk': '容量 {capacity} · 元のディスクでの使用量 {allocated}',
  'I trust this package and want to unpack the large disk. This may take a long time.': 'このパッケージを信頼し、大容量ディスクを展開します。時間がかかることがあります。',
  'Not enough free space to import the machine disk. Free up space and try again.': 'マシンのディスクをインポートする空き容量が不足しています。空き容量を増やして再試行してください。',
  'The disk is larger than expected. Reopen the package and check its capacity.': 'ディスクが予想より大きいため、パッケージを開き直して容量を確認してください。',
  'Original name': '元の名前',
  'Exported': 'エクスポート日時',
  '{cores} cores · {memory} · {disk} disk': '{cores}コア · {memory} · ディスク {disk}',
  'Saved credentials': '保存済みの認証情報',
  'Machine disk': 'マシンディスク',
  'Always creates a new profile without overwriting existing ones.': '既存のプロファイルを上書きせず、常に新しいプロファイルを作成します。',
  'This full disk was exported on {source} and cannot boot on {target}. Re-export in User data only mode for cross-OS transfer.':
    'このフルディスクは {source} で作成されたため {target} では起動できません。異なるOSへ移行する場合は「ユーザーデータのみ」モードで再エクスポートしてください。',
  'Close the browser in this profile before exporting user data.': 'ユーザーデータをエクスポートする前に、このプロファイルのブラウザーを閉じてください。',
  'This disk was not shut down cleanly. Start the machine first to export user data.': 'このディスクは正常に終了されませんでした。ユーザーデータをエクスポートするには、先にマシンを起動してください。',
  'Start the machine first to export its user data.': 'ユーザーデータをエクスポートするには、先にマシンを起動してください。',
  'This profile has no user data to export yet.': 'このプロファイルにはエクスポートするユーザーデータがまだありません。',
  'For transferring to a computer with the same architecture. Includes OS, apps, browser and files · {size} on disk.':
    '同じアーキテクチャのコンピューターへの移行向け。OS、アプリ、ブラウザー、ファイルを含みます · ディスク使用量 {size}。',
  'For transferring between different operating systems (macOS ↔ Windows ↔ Linux). Moves browser profile, cookies, files and accounts without the OS disk.':
    '異なるOS・CPU間（macOS ↔ Windows ↔ Linux）の移行向け。OSディスクを除き、ブラウザー、Cookie、ファイル、アカウントを移行します。',
  'Close the browser in this profile first so cookies and history are saved cleanly.':
    'Cookie や履歴を安全に保存するため、先にこのプロファイルのブラウザーを閉じてください。',
  'No user data has been created for this profile yet.': 'このプロファイルのユーザーデータはまだ作成されていません。',
  'What to include': '含める内容',
  'Full profile (with machine disk)': '完全プロファイル（マシンディスク含む）',
  'User data only (for other OS)': 'ユーザーデータのみ（別OS向け）',
  'Cross-OS': '別OS対応',
  'Settings only': '設定のみ',
  'Profile configuration, network exit, modules and keys. Creates a fresh machine on import.':
    'プロファイル設定、ネットワーク出口、モジュール、キーのみ。インポート時に新しいマシンを作成します。',
  'Included ({size}) · restores on first start (works on any OS)':
    '含む（{size}）· 初回起動時に復元（すべてのOSに対応）',
  'User data': 'ユーザーデータ',
  'User data holds every account’s folder, also those a copy does not take: those go at its first start.':
    'ユーザーデータにはすべてのアカウントフォルダーが含まれます。引き継がないアカウントは初回起動時に削除されます。',
  'Profile exported with user data': 'ユーザーデータ付きでプロファイルをエクスポートしました',
  'Profile imported with user data': 'ユーザーデータ付きでプロファイルをインポートしました',
}
