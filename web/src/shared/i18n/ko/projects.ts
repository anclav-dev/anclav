/* Korean for a profile's projects (part of `../ko.ts`). */
export const koProjects: Record<string, string> = {
  'Projects': '프로젝트',
  '{n} project|{n} projects': '프로젝트 {n}개',
  'Add project': '프로젝트 추가',
  'Loading projects': '프로젝트 불러오는 중',
  'No projects yet.': '아직 프로젝트가 없습니다.',
  'Not syncing': '동기화 안 됨',
  'Syncing {n}': '동기화 중 {n}',
  'Synced': '동기화됨',
  '{count} conflict|{count} conflicts': '충돌 {count}건',
  '{count} file|{count} files': '파일 {count}개',
  '{n} held back|{n} held back': '보류됨 {n}개',
  '{n} not synced|{n} not synced': '동기화 제외 {n}개',
  'More for {name}': '{name} 추가 옵션',
  'Copy path {path}': '경로 복사 {path}',
  'Copied {path}': '{path} 복사됨',
  'Show in Finder': 'Finder에서 보기',
  'Remove…': '제거…',
  'In the machine': '머신 내부',
  'Ignored': '무시됨',
  'Build outputs and system files only': '빌드 산출물 및 시스템 파일만',
  'Syncs while the machine runs.': '머신이 실행되는 동안 동기화됩니다.',
  'Both sides were edited: the newer version stays, the other is kept beside it.':
    '양쪽이 모두 수정되었습니다. 최신 버전이 유지되며 다른 버전은 옆에 보관됩니다.',
  '{n} file held back|{n} files held back': '파일 {n}개 보류됨',
  '{n} to review|{n} to review': '검토 {n}개',
  '{n} file to review|{n} files to review': '검토할 파일 {n}개',
  'Review': '검토',
  'The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.':
    '머신이 이 파일을 변경했으며, 이 컴퓨터의 도구들이 이를 자동으로 실행합니다. 이 버전을 수락해야만 이 컴퓨터에 반영됩니다.',
  'Loading the machine’s version': '머신의 버전 불러오는 중',
  'Accept': '수락',
  'Not text, or too long to show here: review it with anclav project diff.':
    '텍스트 파일이 아니거나 여기에 표시하기에 너무 깁니다. anclav project diff로 검토하세요.',
  'The same as the file on this computer.': '이 컴퓨터의 파일과 동일합니다.',
  '{n} path is not synced: unreadable, or a link out of the project.|{n} paths are not synced: unreadable, or links out of the project.':
    '경로 {n}개가 동기화되지 않음: 읽을 수 없거나 프로젝트 밖을 가리키는 링크입니다.',
  'The machine changed {n} file that comes from this computer only (editor settings): it was put back.|The machine changed {n} files that come from this computer only (editor settings): they were put back.':
    '머신이 이 컴퓨터 전용 파일(에디터 설정) {n}개를 변경하여 원래대로 되돌렸습니다.',
  'Stop syncing «{name}»?': '“{name}” 동기화를 중지할까요?',
  'Remove project': '프로젝트 제거',
  'Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.':
    '아무것도 삭제되지 않습니다. 이 컴퓨터의 폴더와 머신 안의 ~/work/{name}은 그대로 유지됩니다.',
  'Kept in sync with ~/work/{name} in the machine while it runs.':
    '머신이 실행되는 동안 머신 내부 ~/work/{name}과 동기화를 유지합니다.',
  'Name in the machine': '머신 내부 이름',
  'This name is visible inside the machine.': '이 이름이 머신 내부에서 보입니다.',
  'Show all {n}': '전체 {n}개 보기',
  'Also skip': '추가로 건너뛰기',
  'Also skip…': '추가로 건너뛰기…',
  'Parent folder': '상위 폴더',
  'Show hidden folders': '숨김 폴더 표시',
  'Hide hidden folders': '숨김 폴더 숨기기',
  'Choose in Finder…': 'Finder에서 선택…',
  'Folder path or filter': '폴더 경로 또는 필터',
  'Quick folders': '빠른 폴더',
  'Path breadcrumbs': '경로 탐색',
  'Loading folders': '폴더 불러오는 중',
  'No folders match «{query}».': '“{query}”와 일치하는 폴더가 없습니다.',
  'No subfolders here.': '하위 폴더가 없습니다.',
  'Showing the first 500 folders. Type a path above to open another.':
    '처음 500개 폴더만 표시됩니다. 다른 폴더를 열려면 위에 경로를 입력하세요.',
  'Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.':
    '이름, *.ext 또는 prefix* 형식을 공백으로 구분해 입력하세요. 빌드 산출물과 시스템 파일은 기본적으로 제외됩니다.',
  'The machine': '머신',
  'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.|The machine changed files that tools on this computer run by themselves. Each waits until you accept it.':
    '머신이 이 컴퓨터의 도구가 자동 실행하는 파일을 변경했습니다. 수락하기 전까지 대기합니다.',
  "It names this computer's home folder, so it stays on this computer.|They name this computer's home folder, so they stay on this computer.":
    '이 컴퓨터의 홈 폴더 경로가 포함되어 있어 이 컴퓨터에만 유지됩니다.',
  '{n} file kept in the machine|{n} files kept in the machine': '머신에 유지된 파일 {n}개',
  'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.|The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.':
    '머신에 이 컴퓨터 전용 파일(git 설정, 훅)의 자체 버전이 있어 가져오지 않습니다.',
  'Host build bridge': '호스트 빌드 브리지',
  'Refresh build scripts': '빌드 스크립트 새로 고침',
  'Run builds on this computer': '이 컴퓨터에서 빌드 실행',
  'Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.':
    '이 컴퓨터의 오프라인 샌드박스 또는 동기화된 프로젝트에서 직접 Xcode와 빌드 도구를 실행합니다.',
  'Copy command': '명령 복사',
  'Copied command': '명령을 복사했습니다',
  'Changing this setting takes effect the next time the machine starts.':
    '이 설정 변경은 다음에 머신을 시작할 때 적용됩니다.',
  'Loading build script status': '빌드 스크립트 상태 불러오는 중',
  'Attach a project above to run sandboxed host builds.':
    '샌드박스 호스트 빌드를 실행하려면 위에서 프로젝트를 연결하세요.',
  'No build scripts': '빌드 스크립트 없음',
  'Approved': '승인됨',
  'Approval required': '승인 필요',
  'Folder unreadable': '폴더를 읽을 수 없음',
  'Approve': '승인',
  'Revoke': '취소',
  '+{n} more': '+{n}개 더',
  'Restricted': '제한',
  'Full': '전체',
  'Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.':
    '전체 모드는 오프라인 샌드박스나 스크립트 승인 없이 이 컴퓨터의 동기화된 프로젝트 폴더에서 cargo, swift, xcodebuild, xcrun, codesign, open, npm, pnpm을 직접 실행합니다. 명령은 이 컴퓨터의 네트워크, 파일 시스템 및 키체인에 제한 없이 접근할 수 있습니다. 신뢰할 수 있는 프로필에서만 활성화하세요.',
  'Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.':
    '머신 내부에서 투명하게 사용할 수 있는 명령: xcodebuild, xcrun, swift, codesign, open (및 host-build를 통한 cargo, npm, pnpm). 명령은 오프라인 샌드박스 없이 이 컴퓨터에서 직접 실행되며 이 컴퓨터의 네트워크, 파일 시스템 및 키체인에 제한 없이 접근할 수 있습니다.',
  'Host build bridge changed to {mode}': '호스트 빌드 브리지가 {mode}(으)로 변경되었습니다',
  'Host build bridge changed to {mode}: applies after a restart':
    '호스트 빌드 브리지가 {mode}(으)로 변경되었습니다: 재시작 후 적용됩니다',
  'Host access: Full': '호스트 접근: 전체',
  'Host access mode': '호스트 접근 모드',
  'Enable full host access?': '전체 호스트 접근을 활성화할까요?',
  'Enable full access': '전체 접근 활성화',
}
