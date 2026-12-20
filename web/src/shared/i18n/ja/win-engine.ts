export const jaWinEngine: Record<string, string> = {
  'WSL2 is not installed': 'WSL2 がインストールされていません',
  'WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.':
    'Windows では WSL2 が必要です。PowerShell（管理者）でこのコマンドを実行し、Windows を再起動してから再確認してください。',
  'Restart and enable virtualization in BIOS': '再起動して BIOS で仮想化を有効にしてください',
  'The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.':
    'BIOS/UEFI で CPU 仮想化 (VT-x / AMD-V) が無効になっているため、Windows ハイパーバイザーが動作していません。ファームウェア設定で有効にし、Windows を起動してから再確認してください。',
  'Restart Windows to finish WSL2 setup': 'Windows を再起動して WSL2 設定を完了してください',
  'Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.':
    '仮想マシン プラットフォームは有効ですが、Windows ハイパーバイザーがまだ起動していません。Windows を再起動するか、PowerShell（管理者）でこのコマンドを実行して再起動してから再確認してください。',
  'WSL2 update required': 'WSL2 の更新が必要です',
  'Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.':
    'インストール済みの WSL ({version}) はローカル microVM には古すぎます。PowerShell で更新コマンドを実行してから再確認してください。',
  'Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.':
    '旧式の WSL1 が検出されました。PowerShell で最新の WSL2 に更新してから再確認してください。',
  'Local WSL2 engine not initialized': 'ローカル WSL2 エンジンが未初期化です',
  'The local WSL2 engine is not initialized yet. Click Retry setup to import it.':
    'ローカルの WSL2 エンジンが未初期化です。「セットアップを再試行」をクリックしてインポートしてください。',
  'WSL2 engine failed ({stage})': 'WSL2 エンジンエラー ({stage})',
  'WSL2 engine error': 'WSL2 エンジンエラー',
  'Could not start the local WSL2 engine. Click Retry setup to try again.':
    'ローカルの WSL2 エンジンを起動できませんでした。「セットアップを再試行」をクリックしてもう一度お試しください。',
  'WSL2 Windows interop must be blocked': 'WSL2 の Windows 相互運用を無効にする必要があります',
  'WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.':
    'anclav-engine で Windows 相互運用が有効になっており、Linux プロセスから Windows バイナリを起動できる状態です。/etc/wsl.conf の [interop] に enabled=false を設定し、"wsl --shutdown" を実行してから再確認してください。警告: プロファイルバンドルとリカバリキーをエクスポートしていない限り "wsl --unregister anclav-engine" は絶対に実行しないでください。すべてのローカルプロファイル、VM ディスク、vault.enc が完全に削除されます。',
  'anclav is locked': 'anclav はロックされています',
  'All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.':
    'すべてのマシンが停止され、ボールトキーは WSL2 メモリから消去されました。「ロック解除」をクリックして再接続してください。',
  'WSL2 engine disconnected': 'WSL2 エンジンが切断されました',
  'Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.':
    'WSL2 エンジンとの接続が中断されました。anclav が自動で再接続するか、「再試行」をクリックして今すぐ再接続できます。',
  'Starting WSL2 engine…': 'WSL2 エンジンを起動中…',
  'First-time setup or WSL2 startup can take up to 30 seconds.':
    '初回セットアップまたは WSL2 の起動には最大 30 秒かかることがあります。',
  'FUSE device unavailable in WSL2': 'WSL2 で FUSE デバイスが利用できません',
  'Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.':
    'ローカル microVM は利用可能ですが、WSL2 に /dev/fuse がないため FUSE マウントが制限される場合があります。WSL2 を更新すると通常は /dev/fuse が復元されます。',
  'Remote servers only on Windows 10': 'Windows 10 ではリモートサーバーのみ利用可能',
  'Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.':
    'ローカル microVM には入れ子 KVM 対応の Windows 11 (x64、ビルド 22000+) が必要です（検出ビルド: {build}）。リモートサーバーは Windows 10 でも利用できます。',
  'Remote servers only on {arch}': '{arch} ではリモートサーバーのみ利用可能',
  'Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.':
    '入れ子 KVM を使うローカル microVM には x64 版 Windows 11 が必要です。リモートサーバーはこの端末でも利用できます。',
  'Hardware virtualization disabled in BIOS': 'BIOS でハードウェア仮想化が無効です',
  'VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.':
    'BIOS/UEFI ファームウェアで VT-x / AMD-V がオフになっています。ローカル microVM には BIOS で仮想化を有効にしてください。リモートサーバーは今すぐ利用できます。',
  'Nested virtualization disabled in .wslconfig': '.wslconfig で入れ子仮想化が無効です',
  'Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.':
    'Win+R を押して下のコマンドを実行し .wslconfig を編集してください。[wsl2] セクションの nestedVirtualization=false を削除（または true に設定）し、"wsl --shutdown" を実行してから再確認してください。リモートサーバーは今すぐ利用できます。',
  'AMD nested KVM blocked by Core Isolation': 'コア分離により AMD 入れ子 KVM がブロックされています',
  'Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.':
    'Windows コア分離（メモリ整合性 / VBS）が WSL2 の入れ子 AMD-V をブロックしています。ローカル microVM には Windows セキュリティでメモリ整合性をオフにして再起動してください。リモートサーバーは今すぐ利用できます。',
  'Permission denied on /dev/kvm': '/dev/kvm へのアクセス権がありません',
  '/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.':
    'WSL2 に /dev/kvm は存在しますが anclav から書き込めません。WSL2 をシャットダウンして権限を再初期化してから再確認してください。リモートサーバーは今すぐ利用できます。',
  'Nested KVM unavailable': '入れ子 KVM を利用できません',
  'Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.':
    '入れ子 KVM (/dev/kvm) が利用できません。ローカル microVM には BIOS の仮想化 (VT-x/SVM) またはホストの入れ子仮想化を有効にしてください。リモートサーバーは今すぐ利用できます。',
  'Retry setup': 'セットアップを再試行',
  'System check details': 'システムチェック詳細',
  'Hide system check details': 'システムチェック詳細を隠す',
  'Windows OS': 'Windows OS',
  'Build {build}': 'ビルド {build}',
  'Windows hypervisor': 'Windows ハイパーバイザー',
  'Not running': '未起動',
  'BIOS virtualization': 'BIOS 仮想化',
  'Disabled (VT-x / AMD-V)': '無効 (VT-x / AMD-V)',
  'Core Isolation (VBS)': 'コア分離 (VBS)',
  'WSL2 kernel': 'WSL2 カーネル',
  'Nested CPU virt': '入れ子 CPU 仮想化',
  'Read/write': '読み書き可能',
  'Permission denied': '権限なし',
  'Missing': 'なし',
  'Windows interop': 'Windows 相互運用',
  'Exposed': '有効（露出）',
  'Update required': '更新が必要',
  'Restart required': '再起動が必要',
  'Not imported': '未インポート',
  'Error ({stage})': 'エラー ({stage})',
  'Error': 'エラー',
  'Disconnected': '切断',
  'Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.':
    'ローカル microVM には入れ子 KVM 対応の Windows 11 x64 が必要です。リモートサーバーは通常どおり利用できます。',
  'The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.':
    'ローカルまたはリモートプロファイルを作成するには、WSL2 エンジンの準備とロック解除が完了している必要があります。上のステータスバナーの案内に従ってから再試行してください。',
  '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.|{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.':
    '{n} 台のローカルマシンが稼働中です。Windows で anclav を終了するとローカルの WSL2 マシンも停止します。稼働を続けるにはウィンドウをシステムトレイに閉じてください。開いているターミナルとブラウザビューは閉じられます。',
  'Stop machines & quit': 'マシンを停止して終了',
  'Quit anyway': 'このまま終了',
  'Windows DPAPI': 'Windows DPAPI',
  'anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.':
    'anclav はお使いの Windows アカウント向けに単一のマスターキーを Windows DPAPI で保護します。プロキシパスワード、サーバー鍵、API キーはすべてこれでローカル暗号化されます。',
  'Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.':
    'シークレットストアは Windows DPAPI で保護された単一のマスターキーでローカル暗号化されます。設定からいつでも 1Password や Bitwarden に切り替えられます。',
  'Switched master key storage to Windows DPAPI': 'マスターキーの保存先を Windows DPAPI に切り替えました',
  'How to fix': '修正方法',
  'Managed automatically by Windows DPAPI (no keyfile on disk).':
    'Windows DPAPI によって自動的に管理されます（ディスク上にキーファイルは保存されません）。',
}
