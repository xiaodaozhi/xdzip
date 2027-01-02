<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# Fontes e licenças de WIM, MSI e formatos de instaladores

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | Português (Brasil) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

Esta página descreve referências técnicas, restrições de licença e requisitos para oferecer suporte a WIM, MSI e formatos de instaladores. As referências permanecem em `build/toolchain/references` ou apontam para especificações públicas; nenhuma é dependência do produto.

<a name="xdzip-wim"></a>

## WIM

- Implementação de referência: `ebiggers/wimlib`, commit `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- O repositório oferece GPLv3+ para o projeto e uma opção LGPL-2.1+ condicionada para a biblioteca. A opção LGPL depende de que componentes de terceiros, como `libntfs-3g`, não imponham os termos da GPL.

WIM e SWM sem compressão, com XPRESS/LZX em blocos de 32 KiB ou LZMS e ESD com um ou mais grupos sólidos LZMS. O nome, a arquitetura e a versão podem ser exibidos. O aplicativo exibe as imagens e carrega os diretórios ao selecionar uma delas. A pesquisa na raiz e a verificação usam um índice paginado de até 8.388.608 entradas. Índices grandes exigem espaço temporário privado.

**VHD, VHDX, GHO**

VHD/VHDX fixos, dinâmicos e diferenciais com FAT, exFAT, NTFS (LZNT1) ou ext2, ext3 ou ext4 e desmontagem limpa. Fluxos de setores GHO/GHS experimentais. Lê arquivos FAT e NTFS de uma ou várias partições do Ghost 11.5.1 sem compactação ou com compactação rápida ou alta, inclusive volumes GHS. Também é possível ler registros de arquivos NTFS não criptografados na estrutura testada do Norton Ghost 2003.

Abra `disk.gho` ao lado de `disk001.ghs` ou `disk0001.ghs`. Nomes curtos FAT usam GBK e, em caso de falha, CP437. A coluna de atributos mostra detalhes da imagem. Use `disk.parent.vhdx` ou informe em `XDZIP_VHD_PARENT` o nome do arquivo pai na mesma pasta. Caso contrário, o XDZip procura um ID correspondente único em até 1024 arquivos da pasta. A regra também vale para VHD, com até 1024 níveis. A reprodução do log VHDX pode expandir apenas a visualização em memória. O diagnóstico permite selecionar um disco pai externo por caminho absoluto. A busca automática é local e cada ID é verificado. Para vários níveis use `XDZIP_VHD_PARENTS` em ordem com o separador de caminhos do sistema. VHD e VHDX carregam pastas sob demanda. Se um sistema de arquivos falhar, outras partições podem permanecer acessíveis. Teste a imagem inteira.

Também é possível abrir uma parte GHS ou SWM numerada na pasta da primeira. Para partes renomeadas ou em outras pastas, defina `XDZIP_IMAGE_PARTS` com todos os caminhos absolutos na ordem correta, usando o separador de listas de caminhos do sistema. Abra o primeiro caminho. Os cabeçalhos e a ordem são verificados. Os atributos mostram rótulos disponíveis e a quantidade de discos pai. Entradas FAT ou NTFS danificadas podem exibir avisos sem impedir a leitura dos arquivos independentes. Nos arquivos Ghost NTFS compatíveis, todos os fluxos alocados são verificados e apenas o fluxo sem nome é extraído.

Com a senha correta, leia diretamente registros FAT e NTFS compatíveis do Ghost 11.5.1 e partes GHS, sem Ghost, WSL2 ou VHD intermediário.

Para outros formatos use o diagnóstico ou o script no Linux ou Windows com WSL2, com uma cópia licenciada do Ghost para DOS e FreeDOS 1.3. Proteja o VHD sem criptografia. A partir de 4 GiB no total é necessário NTFS-3G. O disco temporário com a reserva deve ficar abaixo de 2 TiB.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

Informe a capacidade do disco ou da partição em MiB com `--size-mib`. Para a partição 2 em NTFS, adicione `--partition 2 --partition-type ntfs`. Indique os volumes em ordem com `--span`. Reserve espaço temporário privado e uma pasta de saída confiável com suporte a links físicos.

VHD, VHDX e GHO aceitam até 8.388.608 entradas. O índice temporário admite 4 GiB e cada varredura lê até 8 GiB de metadados. O NTFS lê a tabela mestra por páginas e limita a memória dos registros ativos. Imagens complexas podem atingir os limites antes. Os limites de seleção permanecem. Os recursos WIM são verificados com SHA-1. Sem montagem nem gravação na origem.

<a name="xdzip-compound-file-and-msi"></a>

## Compound File e MSI

- Microsoft [MS-CFB] é a principal especificação pública: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . A página publica revisões em PDF/DOCX e um aviso de propriedade intelectual que permite implementar a tecnologia descrita; as licenças de patentes continuam sujeitas aos programas aplicáveis da Microsoft.
- Antes de interpretar dados específicos de MSI, um leitor CFB precisa tratar a alocação de setores e FAT/DIFAT, a travessia da árvore rubro-negra de diretórios, a alocação de mini-streams, os limites de tamanho dos fluxos e a detecção de ciclos.

Um leitor independente de metadados CFB é tecnicamente viável e já foi implementado na parte somente leitura `xdzip-codec-cfb`. Antes de expor linhas de armazenamentos e fluxos, ele valida os cabeçalhos CFB 3.0/4.0, incluindo as bases de setor de 512 e 4096 bytes, cadeias FAT/DIFAT, árvore de diretórios, alocação de mini-streams, limites de tamanho dos fluxos e ciclos. A cópia de fluxos brutos só está disponível após a correspondência com o retrato imutável dos metadados. Tabelas MSI, cabinets incorporados, ações personalizadas e transformações permanecem fora do contrato: não há execução do instalador, interpretação de ações personalizadas, instalação de pacotes ou gravação de volta. A extensão `.msi` não concede autorização de execução. As amostras e as evidências de execução são automatizadas nos testes do codec e do ambiente de execução.

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS e outros SFX

- Código de referência do NSIS: `kichik/nsis`, commit `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- Seu arquivo `COPYRIGHT` registra zlib/libpng para a maior parte do código e o compressor zlib, bzip2 para o módulo bzip2 e Common Public License 1.0 para o módulo LZMA.
- Arquivos NSIS são instaladores executáveis com scripts e conteúdo incorporado. Um analisador deve permanecer fora do limite de execução, limitar os intervalos de cabeçalho e conteúdo e manter os métodos de compressão separados do comportamento do instalador.
- O código público define o registro fixo `firstheader`: `flags`, `0xDEADBEEF`, as palavras de assinatura `NullsoftInstallSystem`, `length_of_header` e `length_of_all_following_data`. O XDZip valida esse registro e analisa os cabeçalhos e registros de arquivos compatíveis sem executar o código de inicialização PE.

O XDZip lê arquivos comuns em instaladores NSIS 3 Unicode padrão. Aceita Store, Deflate, NSIS BZip2 e LZMA, inclusive o modo sólido para os três últimos métodos. O leitor verifica a faixa física e o CRC do instalador quando presente. O NSIS Deflate aceita blocos sem compressão com ou sem `NLEN`. `$INSTDIR` corresponde à raiz do arquivo compactado. `$EXEDIR`, `$TEMP` e `$PLUGINSDIR` são nomes de pastas internas e nunca são convertidos em caminhos do sistema. Caminhos não resolvidos recebem nomes numerados em `NSIS/entries`. Instruções de arquivo repetidas permanecem como entradas distintas. Outras estruturas podem exibir metadados limitados em `NSIS/firstheader`. A extração estática processa até 64 MiB de entrada e 128 MiB de dados decodificados. O código e os arquivos incorporados são tratados como dados. Use o seletor de arquivos ou a linha de comando.

<a name="xdzip-admission-gates"></a>

## Requisitos de admissão

1. Fixar as revisões de código e os hashes dos textos de licença antes de usar uma ferramenta de referência.
2. Criar amostras completas e redistribuíveis para cada contêiner e método de compressão admitido; uma amostra apenas com cabeçalho é insuficiente.
3. Manter a análise de CFB/WIM/NSIS independente do Qt e das APIs de instalação, montagem, registro ou execução de scripts.
4. Adicionar entradas de ambiente de execução, CLI e desktop somente após passar nos testes de identidade física exata, entradas duplicadas, limites de ciclos, limites cumulativos de entrada, trabalho e saída, cancelamento, alteração da origem e falha terminal.
5. Manter os componentes de referência GPL/LGPL/CPL em build/toolchain, a menos que uma decisão separada de dependência e licença altere explicitamente a política do produto.
