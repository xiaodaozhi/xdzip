# 압축 파일 검사 및 작업 관리

[English](../../user-guide/checks-and-tasks.md) | [简体中文](../../zh-CN/user-guide/checks-and-tasks.md) | [繁體中文](../../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | 한국어 | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../../de-DE/user-guide/checks-and-tasks.md) | [Español](../../es-ES/user-guide/checks-and-tasks.md) | [Português (Brasil)](../../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

<a name="xdzip-test-an-archive"></a>

## 압축 파일 검사

1. 압축 파일을 열고 도구 모음에서 **검사**를 선택하세요.
2. 암호 입력 창이 표시되면 암호를 입력하고 결과를 기다리세요. 압축을 푼 파일을 쓰지 않고 지원되는 내용을 검사합니다.
3. 실패하면 사유를 확인하세요. 대상 항목이 표시된 경우 해당 항목도 확인하세요. 일부 형식은 체크섬이나 인증을 제공하고 다른 형식은 구조와 읽기 가능 여부를 확인합니다. 성공한 검사는 해당 형식에서 지원하는 검사 범위에만 해당합니다. [무결성 검사 동작](../engineering/archive-checking.md)

디스크 인덱스를 쓰는 ZIP 전체를 검사하고 작업 한도 안에서 선택한 일반 파일을 풀 수 있습니다. 수정은 여전히 지원하지 않습니다. [큰 압축 파일의 제한](../engineering/large-index.md)과 [지원 형식](../../../README.ko-KR.md#xdzip-format-support)을 참조하세요.

파일 선택기 또는 명령줄에서 설치 프로그램을 엽니다. 지원되는 NSIS 3 Unicode 설치 프로그램에 포함된 일반 파일을 탐색, 검사 및 추출합니다. XDZip은 설치 프로그램을 실행하지 않고 CRC가 있으면 확인합니다. [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx)만 표시되면 헤더만 인식한 상태이므로 파일을 추출할 수 없습니다.

<a name="xdzip-progress-cancellation-and-results"></a>

## 진행 상황, 취소 및 결과

작업 메뉴에서 진행 중인 작업으로 돌아가거나 결과를 확인할 수 있습니다. 압축 파일 탭을 닫아도 백그라운드 작업은 계속됩니다. 작업을 계속하려면 암호를 입력하거나 파일명 충돌을 처리해야 할 수 있습니다.

작업 창에서 **취소**를 선택하면 중지를 요청합니다. 작업에 최종 상태가 표시될 때까지 기다리세요. 이미 저장이 확정된 파일은 남을 수 있습니다. 결과 상세 내용을 펼쳐서 완료, 건너뜀, 미완료 항목을 구분하세요. 표시된 개수와 사유를 보고 다시 시도할 대상을 정하세요. 완료된 작업의 기록을 지우면 작업 항목이 삭제되지만 디스크의 파일은 유지됩니다. [작업 창 동작](../ux/task-windows.md)

작업 메뉴에서 대기 중인 작업을 열면 순서와 대기 이유를 볼 수 있습니다. 위아래로 이동하거나 시작 전에 취소할 수 있습니다. 일시 중지를 선택하면 다음 안전한 지점에서 멈춥니다. 재개하거나 취소할 때까지 뒤의 작업은 대기합니다. 전체 크기를 알고 진행 상황을 충분히 측정한 경우에만 남은 시간을 표시합니다.

## 압축 해제 다시 시도

실패하거나 취소한 뒤 압축 파일을 열어 둡니다. 결과 창에서 **다시 시도**를 누르거나 먼저 **위치 변경**을 선택합니다. 미완료 항목만 처리합니다. 저장한 파일은 이동하지 않으며 건너뛴 항목도 다시 처리하지 않습니다. 일괄 작업에서는 실패한 압축 파일만 다시 시도합니다.
