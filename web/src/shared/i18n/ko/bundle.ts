/* Encrypted `.anclav` profile export & import strings — Korean (`ko.ts`). */
export const koBundle: Record<string, string> = {
  // Bundle errors (`bundle-words.ts`).
  'Passphrase must be at least {min} characters.': '암호는 최소 {min}자 이상이어야 합니다.',
  'Passphrase is too long.': '암호가 너무 깁니다.',
  'This file is not a valid anclav profile package.': '유효한 anclav 프로필 패키지가 아닙니다.',
  'This profile package was created by a newer version of anclav.': '이 프로필 패키지는 더 새로운 버전의 anclav에서 생성되었습니다.',
  'Wrong passphrase or damaged profile package.': '암호가 틀렸거나 손상된 프로필 패키지입니다.',
  'This profile package exceeds the allowed size limit.': '이 프로필 패키지가 허용된 크기 제한을 초과합니다.',
  'Symbolic links cannot be used for profile packages.': '프로필 패키지에는 심볼릭 링크를 사용할 수 없습니다.',
  'Machine disk export is only available for profiles on this computer.': '머신 디스크 내보내기는 이 컴퓨터의 프로필에서만 사용할 수 있습니다.',
  'Machine disk export is not supported for encrypted profiles.': '암호화된 프로필에서는 머신 디스크 내보내기가 지원되지 않습니다.',
  'Choose the profile package file again.': '프로필 패키지 파일을 다시 선택하세요.',

  // Machine events (`event-words.ts`).
  'Profile exported with disk': '디스크와 함께 프로필 내보냄',
  'Profile exported': '프로필 내보냄',
  'Profile imported with disk': '디스크와 함께 프로필 가져옴',
  'Profile imported': '프로필 가져옴',

  // Export dialog.
  'Export…': '내보내기…',
  'Export profile': '프로필 내보내기',
  'Exported «{name}» ({size})': '«{name}» 내보냄 ({size})',
  'Exporting…': '내보내는 중…',
  'Choose location & export': '위치 선택 및 내보내기',
  'Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.':
    '이 프로필의 설정, 네트워크 출구, 모듈 및 기기 정보가 담긴 암호화된 .anclav 패키지를 내보냅니다. 이 컴퓨터의 프로젝트 경로는 제외됩니다.',
  'Only available for profiles on this computer.': '이 컴퓨터의 프로필에서만 사용할 수 있습니다.',
  'Stop the machine first to include its disk safely.': '디스크를 안전하게 포함하려면 먼저 머신을 중지하세요.',
  'No disk image has been created for this profile yet.': '이 프로필에 대한 디스크 이미지가 아직 생성되지 않았습니다.',
  'Disk capacity exceeds {limit} GiB. You can export the profile without the disk.': '디스크 용량이 {limit} GiB를 초과합니다. 디스크를 제외하고 프로필을 내보낼 수 있습니다.',
  '{size} on disk (compressed inside the package).': '디스크 사용량 {size} (패키지 내부에서 압축됨).',
  'Include saved credentials and proxy auth': '저장된 자격 증명 및 프록시 인증 포함',
  'Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.':
    '프록시 비밀번호, WireGuard 키, 공급자 API 키, 비밀 변수 및 프로필 금고의 로그인과 2FA 코드.',
  'Include machine disk and browser data': '머신 디스크 및 브라우저 데이터 포함',
  'At least {min} characters. Needed to unlock this package on import.':
    '최소 {min}자 이상. 가져올 때 이 패키지를 잠금 해제하는 데 필요합니다.',
  'Passphrases do not match.': '암호가 일치하지 않습니다.',
  'Passphrase': '암호',
  'Show the passphrase': '암호 표시',
  'Hide the passphrase': '암호 숨기기',
  'Confirm passphrase': '암호 확인',

  // Import dialog.
  'Imported «{name}»': '«{name}» 가져옴',
  'Import profile': '프로필 가져오기',
  'Review the unlocked package before creating a new profile.': '새 프로필을 만들기 전에 잠금 해제된 패키지 내용을 확인하세요.',
  'Choose an encrypted .anclav package and enter its passphrase.': '암호화된 .anclav 패키지를 선택하고 암호를 입력하세요.',
  'Back': '뒤로',
  'Importing…': '가져오는 중…',
  'Unlocking…': '잠금 해제 중…',
  'Unlock package': '패키지 열기',
  'Package file': '패키지 파일',
  'No file selected': '선택된 파일 없음',
  'Change…': '변경…',
  'Choose file…': '파일 선택…',
  'Included ({n} item)|Included ({n} items)': '포함됨 ({n}개)',
  'Not included': '포함되지 않음',
  'Included ({size})': '포함됨 ({size})',
  'Original name': '원래 이름',
  'Exported': '내보낸 날짜',
  '{cores} cores · {memory} · {disk} disk': '{cores}코어 · {memory} · 디스크 {disk}',
  'Saved credentials': '저장된 자격 증명',
  'Machine disk': '머신 디스크',
  'Always creates a new profile without overwriting existing ones.': '기존 프로필을 덮어쓰지 않고 항상 새 프로필을 만듭니다.',
}
