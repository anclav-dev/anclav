/* Korean for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const koResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': '이전 이미지 삭제',
  'Delete old images automatically': '이전 이미지 자동 삭제',
  'After an import, images no machine and no profile needs are deleted.':
    '이미지를 가져온 후 어떤 머신이나 프로필도 사용하지 않는 이전 이미지를 삭제합니다.',
  'Old images': '이전 이미지',
  'Freed {size}': '{size} 확보됨',
  'Resources': '리소스',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Stopped while unused': '미사용으로 중지됨',
  'Machines': '머신',
  'Stop unused machines': '미사용 머신 자동 중지',
  'With no terminal, ssh session, browser, install or sync, a machine stops by itself.':
    '터미널, ssh 세션, 브라우저, 설치, 동기화가 없으면 머신이 자동으로 중지됩니다.',
  'Stop after': '중지 대기 시간',
  '{n} minute|{n} minutes': '{n}분',
  'Give memory back': '메모리 반환',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    '몇 분간 사용하지 않으면 머신이 유휴 메모리를 반환합니다. 다음 브라우저 시작 시 약간 더 걸릴 수 있습니다.',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · CPU {cpu}%',
  'Uses now': '현재 사용량',
  'What the machine takes of this computer’s memory and processor right now.':
    '머신이 현재 이 컴퓨터에서 사용 중인 메모리와 프로세서량입니다.',
  'The app {app} · machines {machines}': '앱 {app} · 머신 {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': '머신이 전체 프로세서를 사용할 수 있습니다.',
  'More than this computer can give without slowing down.':
    '이 컴퓨터가 느려지지 않고 할당할 수 있는 범위를 초과합니다.',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    '이 컴퓨터의 남은 디스크 공간보다 큽니다. 머신이 디스크를 채우면 공간이 부족해집니다.',
  'Custom value…': '직접 입력…',
  'Enter a number.': '숫자를 입력하세요.',
  'Enter a whole number.': '정수를 입력하세요.',
  'Enter a number above zero.': '0보다 큰 숫자를 입력하세요.',
  'Write the unit as MB or GB.': '단위는 MB 또는 GB로 입력하세요.',
  'From {min} to {max}': '{min}~{max}',
  'At least {min}': '최소 {min}',
  'At most {max}': '최대 {max}',
  'Unit: {unit}': '단위: {unit}',
  'cores': '코어',
  'GB': 'GB',
  'MB': 'MB',
  'A real limit: cores of this computer the machine may use.':
    '실제 제한: 머신이 사용할 수 있는 이 컴퓨터의 코어 수입니다.',
  'A real limit: the most of this computer’s memory the machine may take.':
    '실제 제한: 머신이 사용할 수 있는 이 컴퓨터의 최대 메모리입니다.',
  'Host: {host} free · Recommended: {recommended}': '호스트: {host} 여유 · 권장: {recommended}',
  'Use recommended': '권장값 사용',
  'Recommended: {specs}': '권장: {specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    '이 컴퓨터에서 이 프로필의 디스크를 AES-256 암호화로 보호합니다.',
  'Encrypt environment…': '환경 암호화…',
  'Enable when creating a server profile.': '서버 프로필을 만들 때 활성화할 수 있습니다.',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    '«{name}»의 모든 파일, 앱, 브라우저 데이터가 이 컴퓨터의 AES-256 암호화 컨테이너 안에 그대로 보존됩니다.',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    '암호화 키는 anclav 금고에 자동으로 저장되므로 별도의 비밀번호를 외울 필요가 없습니다.',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    '단방향 변환입니다. 중간에 중단되더라도 기존 디스크는 그대로 유지됩니다.',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    '암호화가 완료되면 이 프로필의 기존 비암호화 스냅샷이 삭제됩니다.',
  'Currently using {size} on disk.': '현재 디스크에서 {size} 사용 중입니다.',
  'Encrypting…': '암호화 중…',
  'Environment encrypted': '환경이 암호화되었습니다',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    '환경이 암호화되었지만 일부 비암호화 잔여 파일을 삭제하지 못했습니다. 프로필 폴더를 확인하세요.',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': '스냅샷',
  'New snapshot': '새 스냅샷',
  'Instant copy-on-write backup of this profile’s disk.': '이 프로필 디스크의 즉시 copy-on-write 백업입니다.',
  'Snapshot label': '스냅샷 레이블',
  'Taking…': '만드는 중…',
  'Take snapshot': '스냅샷 만들기',
  'Loading snapshots': '스냅샷 불러오는 중',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    '아직 스냅샷이 없습니다. 위험한 변경 전에 스냅샷을 만들어 두면 한 번의 클릭으로 되돌릴 수 있습니다.',
  'Restoring…': '복원 중…',
  'Restore': '복원',
  'Delete snapshot': '스냅샷 삭제',
  'Restore snapshot?': '스냅샷을 복원할까요?',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    '스냅샷 «{name}»을(를) 복원할까요? 그 이후 디스크에 적용된 변경 사항이 교체됩니다.',
  'Delete snapshot?': '스냅샷을 삭제할까요?',
  'Delete snapshot «{name}»? This cannot be undone.': '스냅샷 «{name}»을(를) 삭제할까요? 이 작업은 되돌릴 수 없습니다.',
  'Snapshot created': '스냅샷이 생성되었습니다',
  'Snapshot restored': '스냅샷이 복원되었습니다',
  'Snapshot deleted': '스냅샷이 삭제되었습니다',
  'This snapshot is not there any more.': '이 스냅샷은 더 이상 존재하지 않습니다.',
  'This snapshot identifier is not valid.': '올바르지 않은 스냅샷 식별자입니다.',
  'Give the snapshot a label or leave it blank.': '스냅샷 레이블을 입력하거나 비워 두세요.',
  'A snapshot label is at most {max} characters.': '스냅샷 레이블은 최대 {max}자입니다.',
  'A snapshot label cannot hold control characters.': '스냅샷 레이블에는 제어 문자를 포함할 수 없습니다.',
  'A profile can keep at most {max} snapshots.': '프로필당 최대 {max}개의 스냅샷을 보관할 수 있습니다.',
  'Start the machine once to initialize its disk before creating a snapshot.':
    '스냅샷을 만들기 전에 머신을 한 번 시작해 디스크를 초기화하세요.',
  'This snapshot does not match the profile’s current encryption setting.':
    '이 스냅샷은 프로필의 현재 암호화 설정과 일치하지 않습니다.',
  'The encrypted container is still mounted. Stop the machine and try again.':
    '암호화된 컨테이너가 아직 마운트되어 있습니다. 머신을 중지한 뒤 다시 시도하세요.',
  'Snapshots are only available for local profiles.': '스냅샷은 로컬 프로필에서만 사용할 수 있습니다.',
  'Encryption setting changed since this snapshot.': '이 스냅샷 이후 암호화 설정이 변경되었습니다.',
  'Stop & encrypt': '중지 후 암호화',
  'Wait for the machine to finish changing state.': '머신의 상태 전환이 끝날 때까지 기다리세요.',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': '이 머신을 안전하게 중지하고 디스크를 AES-256 암호화 컨테이너로 변환합니다.',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': '머신을 잠시 중지하고 즉시 복사-온-라이트 스냅샷을 만든 뒤 다시 시작합니다.',
  'Stop & take snapshot': '중지 후 스냅샷 만들기',
  'Stop & restore': '중지 후 복원',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': '머신을 중지하고 스냅샷 {name}을(를) 복원할까요? 그 이후의 디스크 변경 사항은 대체됩니다.',
  'Timed out waiting for the machine to stop.': '머신이 중지되기를 기다리는 시간이 초과되었습니다.',
}
