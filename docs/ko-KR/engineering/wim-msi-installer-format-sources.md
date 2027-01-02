<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# WIM, MSI 및 설치 프로그램 형식의 자료와 라이선스

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | 한국어 | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

이 문서는 WIM, MSI 및 설치 프로그램 형식을 지원하는 데 필요한 기술 자료, 라이선스 제한과 요구 사항을 설명합니다. 참조 자료는 `build/toolchain/references`에 보관하거나 공개 사양으로 연결하며, 어느 것도 제품 의존성이 아닙니다.

<a name="xdzip-wim"></a>

## WIM

- 참조 구현: `ebiggers/wimlib`, 커밋 `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- 저장소는 프로젝트에 GPLv3+를 제공하며 라이브러리 부분에는 조건부 LGPL-2.1+ 선택지도 제공합니다. LGPL 선택은 `libntfs-3g` 같은 타사 의존성이 GPL 조건을 강제하지 않는다는 전제에 달려 있습니다.

WIM 및 SWM의 무압축, 32 KiB 단위 XPRESS/LZX, LZMS와 하나 이상의 LZMS 솔리드 그룹을 쓰는 ESD를 지원합니다. 이미지 이름, 아키텍처 및 버전을 표시할 수 있습니다. 데스크톱에서는 먼저 이미지 목록을 표시하고 선택한 이미지의 디렉터리를 불러옵니다. 루트 검색과 전체 검사는 최대 8,388,608 항목의 페이지 색인을 사용합니다. 큰 색인에는 전용 임시 공간이 필요합니다.

**VHD, VHDX, GHO**

고정, 동적, 차등 VHD/VHDX의 FAT, exFAT, NTFS(LZNT1 포함)와 정상적으로 마운트 해제된 ext2, ext3, ext4를 지원합니다. GHO/GHS 섹터 스트림은 실험적입니다. Ghost 11.5.1 단일 및 다중 파티션 FAT 및 NTFS 파일 레코드의 무압축, 고속 압축, 고압축 및 GHS 분할을 지원합니다. 테스트한 Norton Ghost 2003 구조의 암호화되지 않은 NTFS 파일 레코드도 읽을 수 있습니다.

`disk001.ghs` 또는 `disk0001.ghs`와 같은 폴더에서 `disk.gho`를 엽니다. FAT 짧은 이름에는 GBK를 먼저 적용하고 실패하면 CP437을 사용합니다. 속성 열에 이미지 정보가 표시됩니다. 부모 디스크는 `disk.parent.vhdx`를 사용하거나 `XDZIP_VHD_PARENT`에 같은 폴더의 파일 이름을 지정합니다. 지정하지 않으면 같은 폴더에서 최대 1024개를 확인하여 ID가 일치하는 유일한 디스크를 사용합니다. VHD도 동일하며 최대 1024단계입니다. VHDX 로그 재생은 메모리의 보기만 확장할 수 있습니다. 진단에서 외부 부모 디스크를 절대 경로로 지정할 수 있습니다. 자동 검색은 같은 폴더로 한정되며 각 ID를 확인합니다. 여러 단계는 시스템 경로 구분자로 나누어 `XDZIP_VHD_PARENTS`에 순서대로 지정합니다. VHD와 VHDX는 필요할 때 폴더를 읽습니다. 일부 파일 시스템이 손상되어도 다른 파티션을 읽을 수 있습니다. 전체 이미지를 검사하세요.

첫 볼륨과 같은 폴더의 번호가 있는 GHS 또는 SWM 파일도 열 수 있습니다. 이름이나 폴더를 변경했다면 모든 절대 경로를 순서대로 시스템 경로 목록 구분자로 구분해 `XDZIP_IMAGE_PARTS`에 설정하고 첫 경로를 엽니다. 헤더와 순서를 다시 확인합니다. 속성에는 사용 가능한 볼륨 이름과 부모 디스크 수가 표시됩니다. 일부 FAT 또는 NTFS 항목이 손상되어도 독립된 정상 파일을 읽을 수 있습니다. 지원되는 Ghost NTFS 파일은 할당된 모든 스트림을 검사하고 이름 없는 기본 스트림만 추출합니다.

올바른 암호로 지원되는 Ghost 11.5.1 FAT 및 NTFS 파일 레코드와 GHS 분할 파일을 직접 읽습니다. Ghost, WSL2 또는 중간 VHD가 필요하지 않습니다.

다른 형식은 Linux 또는 WSL2가 설치된 Windows의 진단 화면이나 아래 스크립트에서 정식 DOS Ghost와 FreeDOS 1.3으로 가져올 수 있습니다. 생성된 VHD는 암호화되지 않습니다. 합계 4 GiB 이상이면 NTFS-3G가 필요합니다. 여유 공간을 포함한 임시 디스크는 2 TiB 미만이어야 합니다.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

`--size-mib`에 디스크 또는 파티션 용량을 MiB 단위로 지정합니다. 두 번째 파티션이 NTFS이면 `--partition 2 --partition-type ntfs`로 선택합니다. `--span`으로 분할 파일을 순서대로 지정합니다. 전용 임시 공간과 하드 링크를 지원하는 신뢰할 수 있는 출력 폴더가 필요합니다.

VHD, VHDX, GHO는 최대 8,388,608개 항목을 색인합니다. 임시 색인은 총 4 GiB, 메타데이터 읽기는 스캔당 8 GiB로 제한됩니다. NTFS는 마스터 파일 테이블을 페이지 단위로 읽고 사용 중인 레코드의 메모리를 제한합니다. 복잡한 이미지는 한도에 먼저 도달할 수 있습니다. 선택 제한은 유지됩니다. WIM 리소스는 SHA-1로 확인합니다. 마운트하거나 원본을 수정하지 않습니다.

<a name="xdzip-compound-file-and-msi"></a>

## Compound File과 MSI

- Microsoft [MS-CFB]가 주요 공개 사양입니다: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . 이 페이지는 PDF/DOCX 개정판과 설명된 기술의 구현을 허용하는 지식 재산권 고지를 제공합니다. 특허 라이선스는 해당 Microsoft 프로그램의 적용을 받습니다.
- CFB 판독기는 MSI 고유 내용을 해석하기 전에 섹터와 FAT/DIFAT 할당, 디렉터리 적흑 트리 순회, 미니 스트림 할당, 스트림 크기 제한과 순환 감지를 처리해야 합니다.

독립적인 CFB 메타데이터 판독기는 기술적으로 가능하며 현재 `xdzip-codec-cfb`의 읽기 전용 부분으로 구현되어 있습니다. 저장소와 스트림 행을 공개하기 전에 512바이트와 4096바이트 섹터 기준을 포함한 CFB 3.0/4.0 헤더, FAT/DIFAT 체인, 디렉터리 트리, 미니 스트림 할당, 스트림 크기 제한과 순환을 검증합니다. 원시 스트림 복사는 불변 메타데이터 스냅숏이 일치한 후에만 가능합니다. MSI 테이블, 내장 cabinet, 사용자 지정 동작과 변환은 계약 범위 밖입니다. 설치 프로그램을 실행하거나 사용자 지정 동작을 해석하거나 패키지를 설치하거나 내용을 다시 쓰지 않으며, `.msi` 확장자는 실행 권한을 부여하지 않습니다. 테스트 자료와 런타임 증거는 코덱 및 런타임 테스트에서 자동화되어 있습니다.

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS와 기타 SFX

- NSIS 참조 소스: `kichik/nsis`, 커밋 `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- `COPYRIGHT`는 대부분의 소스와 zlib 압축기에 zlib/libpng, bzip2 모듈에 bzip2, LZMA 모듈에 Common Public License 1.0을 명시합니다.
- NSIS 파일은 스크립트와 내장 데이터를 포함한 실행 가능 설치 프로그램입니다. 파서는 실행 경계 밖에 머물고 헤더와 데이터 구간을 제한하며 압축 방법과 설치 프로그램 동작을 분리해야 합니다.
- 공개 소스는 고정된 `firstheader` 레코드를 정의합니다. 여기에는 `flags`, `0xDEADBEEF`, `NullsoftInstallSystem` 서명 워드, `length_of_header`, `length_of_all_following_data`가 포함됩니다. XDZip은 PE 시작 코드를 실행하지 않고 이 레코드를 검증한 다음 지원되는 헤더와 파일 레코드를 분석합니다.

XDZip은 표준 NSIS 3 Unicode 설치 프로그램의 일반 파일을 읽습니다. Store, Deflate, NSIS BZip2 및 LZMA를 지원하며, 뒤의 세 방식은 솔리드 형식도 지원합니다. 실제 바이트 범위를 확인하며 설치 프로그램에 CRC가 있으면 검사합니다. NSIS Deflate는 `NLEN`이 있거나 없는 비압축 블록을 모두 지원합니다. `$INSTDIR`은 압축 파일의 루트에 해당합니다. `$EXEDIR`, `$TEMP`, `$PLUGINSDIR`은 압축 파일 안의 폴더 이름으로만 사용하며 시스템 경로로 변환하지 않습니다. 확인할 수 없는 경로에는 `NSIS/entries` 아래에 번호를 붙인 이름을 지정합니다. 반복되는 파일 명령은 별도 항목으로 유지합니다. 다른 레이아웃에서는 제한된 `NSIS/firstheader` 메타데이터를 표시할 수 있습니다. 정적 추출의 한도는 입력 64 MiB, 디코딩 데이터 128 MiB입니다. 설치 프로그램 코드와 포함 파일은 데이터로 처리합니다. 파일 선택기 또는 명령줄로 열 수 있습니다.

<a name="xdzip-admission-gates"></a>

## 허용 조건

1. 참조 도구를 사용하기 전에 소스 리비전과 라이선스 문서 해시를 고정합니다.
2. 허용되는 각 컨테이너와 압축 방법에 대해 완전하고 재배포 가능한 테스트 자료를 만듭니다. 헤더만 있는 샘플은 충분하지 않습니다.
3. CFB/WIM/NSIS 파싱은 Qt와 설치, 마운트, 레지스트리 또는 스크립트 실행 API로부터 독립시킵니다.
4. 정확한 물리 ID, 중복 항목, 순환 제한, 누적 입력, 작업, 출력 제한, 취소, 원본 변경과 최종 실패 테스트에 통과한 후에만 런타임, CLI와 데스크톱 항목을 추가합니다.
5. 별도의 의존성 및 라이선스 결정으로 제품 정책을 명시적으로 변경하지 않는 한 GPL/LGPL/CPL 참조 구성 요소는 build/toolchain에 보관합니다.
