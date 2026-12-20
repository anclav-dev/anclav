export const koWinEngine: Record<string, string> = {
  'WSL2 is not installed': 'WSL2가 설치되어 있지 않습니다',
  'WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.':
    'Windows에서는 WSL2가 필요합니다. PowerShell(관리자)에서 이 명령을 실행하고 Windows를 재시작한 뒤 다시 확인하세요.',
  'Restart and enable virtualization in BIOS': '재시작 후 BIOS에서 가상화를 켜세요',
  'The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.':
    'BIOS/UEFI에서 CPU 가상화(VT-x / AMD-V)가 꺼져 있어 Windows 하이퍼바이저가 실행되지 않습니다. 펌웨어 설정에서 가상화를 켜고 Windows를 부팅한 뒤 다시 확인하세요.',
  'Restart Windows to finish WSL2 setup': 'WSL2 설정을 마치려면 Windows를 재시작하세요',
  'Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.':
    '가상 머신 플랫폼은 켜져 있지만 Windows 하이퍼바이저가 아직 활성화되지 않았습니다. Windows를 한 번 재시작하거나 PowerShell(관리자)에서 이 명령을 실행하고 재시작한 뒤 다시 확인하세요.',
  'WSL2 update required': 'WSL2 업데이트가 필요합니다',
  'Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.':
    '설치된 WSL({version})이 로컬 microVM을 실행하기에 너무 오래되었습니다. PowerShell에서 업데이트 명령을 실행한 뒤 다시 확인하세요.',
  'Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.':
    '구형 WSL1이 감지되었습니다. PowerShell에서 최신 WSL2로 업데이트한 뒤 다시 확인하세요.',
  'Local WSL2 engine not initialized': '로컬 WSL2 엔진이 초기화되지 않았습니다',
  'The local WSL2 engine is not initialized yet. Click Retry setup to import it.':
    '로컬 WSL2 엔진이 아직 초기화되지 않았습니다. 설정 다시 시도를 클릭해 가져오세요.',
  'WSL2 engine failed ({stage})': 'WSL2 엔진 오류 ({stage})',
  'WSL2 engine error': 'WSL2 엔진 오류',
  'Could not start the local WSL2 engine. Click Retry setup to try again.':
    '로컬 WSL2 엔진을 시작할 수 없습니다. 설정 다시 시도를 클릭해 다시 시도하세요.',
  'WSL2 Windows interop must be blocked': 'WSL2 Windows 상호 운용을 차단해야 합니다',
  'WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.':
    'anclav-engine에서 Windows 상호 운용이 켜져 있어 Linux 프로세스가 Windows 실행 파일을 실행할 수 있습니다. /etc/wsl.conf의 [interop] 아래에 enabled=false를 설정하고 "wsl --shutdown"을 실행한 뒤 다시 확인하세요. 경고: 프로필 번들과 복구 키를 내보내지 않았다면 "wsl --unregister anclav-engine"을 절대 실행하지 마세요. 모든 로컬 프로필, VM 디스크, vault.enc가 영구 삭제됩니다.',
  'anclav is locked': 'anclav가 잠겼습니다',
  'All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.':
    '모든 머신이 중지되었고 보관함 키가 WSL2 메모리에서 지워졌습니다. 다시 연결하려면 잠금 해제를 클릭하세요.',
  'WSL2 engine disconnected': 'WSL2 엔진 연결이 끊겼습니다',
  'Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.':
    'WSL2 엔진과의 연결이 중단되었습니다. anclav가 자동으로 다시 연결하거나 다시 시도를 클릭해 지금 연결할 수 있습니다.',
  'Starting WSL2 engine…': 'WSL2 엔진 시작 중…',
  'First-time setup or WSL2 startup can take up to 30 seconds.':
    '초기 설정이나 WSL2 시작은 최대 30초까지 걸릴 수 있습니다.',
  'FUSE device unavailable in WSL2': 'WSL2에서 FUSE 장치를 사용할 수 없습니다',
  'Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.':
    '로컬 microVM은 준비되었지만 WSL2에 /dev/fuse가 없어 FUSE 마운트가 제한될 수 있습니다. WSL2를 업데이트하면 보통 /dev/fuse가 복구됩니다.',
  'Remote servers only on Windows 10': 'Windows 10에서는 원격 서버만 지원됩니다',
  'Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.':
    '로컬 microVM은 중첩 KVM을 위해 Windows 11(x64, 빌드 22000+)이 필요합니다(감지된 빌드: {build}). 원격 서버는 Windows 10에서도 완전히 동작합니다.',
  'Remote servers only on {arch}': '{arch}에서는 원격 서버만 지원됩니다',
  'Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.':
    '중첩 KVM 로컬 microVM은 x64 Windows 11이 필요합니다. 원격 서버는 이 기기에서도 완전히 동작합니다.',
  'Hardware virtualization disabled in BIOS': 'BIOS에서 하드웨어 가상화가 꺼져 있습니다',
  'VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.':
    'BIOS/UEFI 펌웨어에서 VT-x / AMD-V가 꺼져 있습니다. 로컬 microVM을 위해 BIOS에서 가상화를 켜세요. 원격 서버는 지금 바로 사용할 수 있습니다.',
  'Nested virtualization disabled in .wslconfig': '.wslconfig에서 중첩 가상화가 비활성화되어 있습니다',
  'Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.':
    'Win+R을 눌러 아래 명령으로 .wslconfig를 열고 [wsl2] 아래의 nestedVirtualization=false를 제거(또는 true로 설정)한 뒤 "wsl --shutdown"을 실행하고 다시 확인하세요. 원격 서버는 지금 바로 사용할 수 있습니다.',
  'AMD nested KVM blocked by Core Isolation': '코어 격리가 AMD 중첩 KVM을 차단하고 있습니다',
  'Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.':
    'Windows 코어 격리(메모리 무결성 / VBS)가 WSL2의 중첩 AMD-V를 차단하고 있습니다. 로컬 microVM을 위해 Windows 보안에서 메모리 무결성을 끄고 재시작하세요. 원격 서버는 지금 바로 사용할 수 있습니다.',
  'Permission denied on /dev/kvm': '/dev/kvm 권한이 거부되었습니다',
  '/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.':
    'WSL2에 /dev/kvm이 있지만 anclav에 쓰기 권한이 없습니다. WSL2를 종료하고 권한을 다시 초기화한 뒤 확인하세요. 원격 서버는 지금 바로 사용할 수 있습니다.',
  'Nested KVM unavailable': '중첩 KVM을 사용할 수 없습니다',
  'Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.':
    '중첩 KVM(/dev/kvm)을 사용할 수 없습니다. 로컬 microVM을 위해 BIOS에서 가상화(VT-x/SVM) 또는 호스트 중첩 가상화를 켜세요. 원격 서버는 지금 바로 사용할 수 있습니다.',
  'Retry setup': '설정 다시 시도',
  'System check details': '시스템 점검 상세 정보',
  'Hide system check details': '시스템 점검 상세 정보 숨기기',
  'Windows OS': 'Windows OS',
  'Build {build}': '빌드 {build}',
  'Windows hypervisor': 'Windows 하이퍼바이저',
  'Not running': '실행 중 아님',
  'BIOS virtualization': 'BIOS 가상화',
  'Disabled (VT-x / AMD-V)': '비활성화됨 (VT-x / AMD-V)',
  'Core Isolation (VBS)': '코어 격리 (VBS)',
  'WSL2 kernel': 'WSL2 커널',
  'Nested CPU virt': '중첩 CPU 가상화',
  'Read/write': '읽기/쓰기',
  'Permission denied': '권한 거부됨',
  'Missing': '없음',
  'Windows interop': 'Windows 상호 운용',
  'Exposed': '노출됨',
  'Update required': '업데이트 필요',
  'Restart required': '재시작 필요',
  'Not imported': '가져오지 않음',
  'Error ({stage})': '오류 ({stage})',
  'Error': '오류',
  'Disconnected': '연결 끊김',
  'Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.':
    '로컬 microVM은 중첩 KVM이 지원되는 Windows 11 x64가 필요합니다. 원격 서버는 정상적으로 동작합니다.',
  'The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.':
    '로컬 또는 원격 프로필을 만들기 전에 WSL2 엔진이 준비되고 잠금 해제되어 있어야 합니다. 상단 상태 배너의 안내를 따른 뒤 다시 시도하세요.',
  '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.|{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.':
    '로컬 머신 {n}대가 실행 중입니다. Windows에서 anclav를 종료하면 로컬 WSL2 머신도 중지됩니다. 계속 실행하려면 창을 시스템 트레이로 닫으세요. 열려 있는 터미널과 브라우저 창은 닫힙니다.',
  'Stop machines & quit': '머신 중지 후 종료',
  'Quit anyway': '그래도 종료',
  'Windows DPAPI': 'Windows DPAPI',
  'anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.':
    'anclav는 Windows 계정의 Windows DPAPI로 단일 마스터 키를 보호합니다. 모든 프록시 비밀번호, 서버 키 및 API 키가 이 키로 로컬 암호화됩니다.',
  'Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.':
    '시크릿 저장소는 Windows DPAPI로 보호되는 단일 마스터 키로 로컬 암호화되며, 설정에서 언제든지 1Password 또는 Bitwarden으로 전환할 수 있습니다.',
  'Switched master key storage to Windows DPAPI': '마스터 키 저장 위치를 Windows DPAPI로 전환했습니다',
  'How to fix': '해결 방법',
  'Managed automatically by Windows DPAPI (no keyfile on disk).':
    'Windows DPAPI가 자동으로 관리합니다(디스크에 키 파일 없음).',
}
