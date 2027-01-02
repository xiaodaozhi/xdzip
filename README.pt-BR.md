<p align="center">
  <img src="design/assets/brand/xdzip-128.png" width="80" height="80" alt="Ícone do xdzip">
</p>

<h1 align="center">xdzip</h1>

<p align="center"><a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja-JP.md">日本語</a> | <a href="README.ko-KR.md">한국어</a> | <a href="README.fr-FR.md">Français</a> | <a href="README.de-DE.md">Deutsch</a> | <a href="README.es-ES.md">Español</a> | Português (Brasil) | <a href="README.ru-RU.md">Русский</a></p>

<p align="center"><strong>Compactar e extrair, com mais facilidade</strong></p>

<p align="center">O xdzip é um gerenciador de arquivos compactados multiplataforma e de código aberto. Os formatos são implementados em Rust e funcionam sem programas externos de extração. Navegue, procure entradas, extraia os arquivos selecionados, use arquivos criptografados e divididos em volumes e altere entradas nos formatos compatíveis.<br>O xdzip é compatível com ZIP, 7z, RAR, TAR, CAB, ISO/UDF e outros formatos no Windows, macOS e Linux.</p>

<p align="center">
  <a href="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml"><img src="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml/badge.svg?branch=main" alt="Integração contínua"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="Apache License 2.0"></a>
</p>

<p align="center">
  <a href="#xdzip-download-and-install">Baixar</a> / <a href="#xdzip-using-xdzip">Como usar</a> / <a href="#xdzip-format-support">Formatos compatíveis</a> / <a href="#xdzip-build-from-source">Compilar a partir do código-fonte</a> / <a href="docs/pt-BR/README.md">Documentação</a> / <a href="https://github.com/xiaodaozhi/xdzip/issues">Comentários</a>
</p>

![Página inicial do xdzip](docs/pt-BR/images/main-window.png)

<a name="xdzip-download-and-install"></a>

## Baixar e instalar

No Windows 11 x64, procure **XDZip** na Microsoft Store. Para baixar diretamente ou obter a CLI independente, escolha seu sistema na página da [versão estável mais recente no GitHub](https://github.com/xiaodaozhi/xdzip/releases/latest).

| Sistema | Ambiente compatível | Download no GitHub |
| --- | --- | --- |
| Windows | Versões do Windows 11 ainda mantidas, x86_64 | `setup.exe` por usuário ou `.zip` portátil |
| macOS | macOS 14 ou posterior, Apple Silicon (arm64), Intel (x86_64) a partir da versão 0.3.2 | `.dmg` ou pacote de aplicativo `.app.zip` |
| Linux | Ubuntu 24.04 LTS, x86_64, X11, glibc 2.39 ou posterior | Pacote `.deb` ou pasta de execução `.tar.gz` |

Os arquivos de desktop começam com `xdzip-<version>-`. Os da [CLI](#xdzip-command-line) independente começam com `xdzip-cli-<version>-`. Use `SHA256SUMS` na página da versão para conferir a integridade de downloads diretos. O instalador do Windows no GitHub não é assinado. O download do macOS tem assinatura ad hoc de integridade e não é notarizado. Consulte o [guia de instalação](docs/pt-BR/user-guide/install.md) para saber como iniciar cada pacote e configurar associações de arquivos.

A Microsoft Store gerencia as atualizações de sua edição e publica de forma independente do GitHub. Para downloads do GitHub, procure atualizações em **Sobre o xdzip**. A instalação pelo aplicativo está disponível para instalações por usuário compatíveis no Windows, aplicativos instalados em Aplicativos no macOS e instalações via DEB no Ubuntu. Atualize as cópias portáteis manualmente. Consulte [configurações e atualizações](docs/pt-BR/user-guide/settings-and-updates.md) e a [política de suporte](docs/pt-BR/engineering/support-policy.md).

**Nota sobre as versões.** Os recursos desta página correspondem ao código-fonte atual. Para pacotes publicados, consulte as notas da versão correspondente. Compilações a partir do código-fonte são versões experimentais de desenvolvimento.

<a name="xdzip-using-xdzip"></a>

## Como usar o xdzip

Abra um arquivo compactado para navegar por suas pastas, buscar e ordenar entradas e escolher o que extrair. As pastas aparecem primeiro em ambas as ordens. A interface oferece visualizações em lista e grade, propriedades dos arquivos, dez idiomas de interface selecionáveis nas configurações, temas claro e escuro e ajustes de tamanho do texto e densidade. Por padrão, o aplicativo usa o idioma do sistema quando disponível e inglês dos Estados Unidos nos demais casos. Um ZIP ou ZIP64 comum em um só arquivo pode indexar até um milhão de registros para navegação. A maioria dos outros formatos tem limites menores. A extração, a verificação completa e a alteração têm limites individuais. Consulte o [manual do usuário](docs/pt-BR/user-guide/README.md) e a [indexação de arquivos grandes](docs/pt-BR/engineering/large-index.md).

- **Prévia do conteúdo.** Com o cartão de propriedades aberto, a seleção de um único arquivo exibe automaticamente a prévia de texto simples, imagens raster ou SVG estático compatíveis. No macOS, também há suporte a HEIC e HEIF. A prévia aparece após a leitura completa e as verificações previstas pelo formato. É possível cancelar. Consulte [formatos e limites da prévia](docs/pt-BR/engineering/content-preview.md), incluindo tamanhos e limites de decodificação.
- **Extrair e abrir.** Escolha o destino e a regra de conflito de nomes, acompanhe o progresso e solicite o cancelamento se necessário. Textos e imagens compatíveis abrem em janelas integradas por padrão. Escolha o modo de abertura de cada tipo nos ajustes. O aplicativo associado abre uma cópia temporária verificada.
- **Criar e alterar.** Crie arquivos ZIP, TAR, TAR.GZ, GZIP, BZip2, TAR.BZ2, Brotli, TAR.BR, XZ, TAR.XZ, LZ4, TAR.LZ4, Zstandard, TAR.ZST, LZH e 7z, além de imagens de dados UDF 1.02 / ISO9660/Joliet. No Windows x64, também é possível criar arquivos ZIP autoextraíveis. Adicione, substitua, mova, renomeie ou exclua entradas em arquivos comuns de um único arquivo que sejam compatíveis. Você também pode arrastar arquivos para fora da lista ou soltá-los nela e confirmar a inclusão. Consulte os formatos e limites na tabela abaixo.
- **Verificar.** Teste todo o arquivo em segundo plano sem gravar arquivos. As verificações dependem do formato. TAR, ISO, UDF e Compound File (MSI), por exemplo, verificam a estrutura e a legibilidade sem somas de verificação de conteúdo por arquivo. Consulte [verificação de integridade](docs/pt-BR/engineering/archive-checking.md).
- **Vários arquivos compactados.** Por padrão, abrem em novas abas. Também é possível configurá-los para abrir em novas janelas. Uma sessão de usuário compartilha o processo do aplicativo e o ícone da bandeja. As tarefas em segundo plano continuam acessíveis pela lista de tarefas após fechar as telas de navegação.
- **Ações no gerenciador de arquivos.** Nas edições instaladas no Windows 11, use **Mostrar mais opções** para acessar o menu clássico. A edição da Store também pode aparecer no menu moderno. No Ubuntu, use Arquivos (Nautilus) com a extensão instalada. No macOS, ative a extensão do Finder nos Ajustes do Sistema ou use o serviço registrado do Finder. Consulte [extração pelo gerenciador de arquivos](docs/pt-BR/user-guide/extract.md#xdzip-from-the-file-manager).

Ao criar arquivos compactados ou adicionar arquivos, são excluídos os arquivos `.DS_Store` e as pastas `__MACOSX` e `_MACOSX`. A extração verifica caminhos e permissões no destino, trata conflitos de nomes e usa arquivos temporários antes da gravação final. Os formatos compatíveis também verificam o conteúdo. O tratamento de objetos especiais e links depende do formato e da plataforma. Consulte as [regras de extração segura](docs/pt-BR/engineering/zip-safe-extraction.md).

<a name="xdzip-format-support"></a>

## Formatos compatíveis

Use a tabela para saber se o xdzip pode abrir, criar ou alterar um arquivo compactado. “Alterar” engloba adicionar, substituir, mover, renomear ou excluir entradas em um arquivo já existente. A leitura e a verificação dependem do conteúdo real, do método de compactação e do tipo de registro. Ao abrir pela extensão, o xdzip inicia a detecção. Para detalhes dos limites, consulte o [registro de formatos internos](docs/pt-BR/engineering/format-registry.md) e o [guia de verificação de integridade](docs/pt-BR/user-guide/checks-and-tasks.md).

| Formato | Navegar, extrair e verificar | Criar | Alterar |
| --- | --- | --- | --- |
| ZIP e candidatos ZIPX/XPI/APK/IPA/CBZ | Store, Deflate, Deflate64, Shrink, Reduce, Implode, DCL Implode, PPMd, Zstandard, BZip2, LZMA e XZ, com perfis admitidos de ZipCrypto, AES-128/192/256 e volumes divididos | ZIP com Store, Deflate, Zstandard, AES-256 e volumes numerados | Arquivos ZIP/ZIPX compatíveis que usam os métodos listados |
| TAR, TAR.GZ (incluindo `.tgz`) | Arquivos comuns e pastas. As entradas esparsas GNU PAX 0.0, 0.1, 1.0 e GNU antigo de TAR são lidas como bytes lógicos. Linux e macOS podem restaurar links simbólicos TAR com destinos nos arquivos e diretórios selecionados. | Compatível. TAR reúne arquivos sem compactá-los | Arquivos comuns compatíveis em um só arquivo |
| GZIP (`.gz`) | Um arquivo lógico, incluindo membros GZIP concatenados. Um TAR dentro de GZIP exibe sua árvore TAR | Um arquivo comum, Deflate 0/1/6/9 | Sem suporte |
| BZip2 | Um arquivo comum dentro dos limites de fluxo e memória | 1/6/9 | Sem suporte |
| LZMA Alone, Lzip v1 | Um arquivo comum dentro dos limites de fluxo e memória | Sem suporte | Sem suporte |
| TAR.BZ2 | Arquivos comuns e pastas | 1/6/9 | Arquivos que atendem aos requisitos |
| TAR.LZMA, TAR.LZ | Arquivos comuns e pastas | Sem suporte | Arquivos que atendem aos requisitos |
| XZ, TAR.XZ (incluindo `.txz`) | Verificações declaradas, LZMA2, Delta/BCJ e fluxos concatenados | LZMA2 nos níveis 1/6/9, XZ com um arquivo comum | TAR.XZ |
| LZ4, TAR.LZ4 | Quadros padrão, blocos independentes ou vinculados, concatenação e verificações declaradas | LZ4 nos níveis 1/6/9, LZ4 comum com um arquivo normal | TAR.LZ4 |
| Zstandard, TAR.ZST (incluindo `.tzst`) | Quadros padrão, janelas admitidas, Huffman/FSE, deslocamentos repetidos e verificações declaradas | Zstandard nos níveis 1/6/9, Zstandard comum com um arquivo normal | TAR.ZST |
| 7z | Senhas, nomes de arquivos criptografados, arquivos sólidos e volumes numerados | Criptografia, arquivos sólidos e volumes numerados | Arquivos compatíveis sem criptografia e sem divisão em volumes |
| DEB | Membros ar comuns, visualizações TAR de controle e dados, perfis admitidos de GZIP/XZ/Zstandard/BZip2/LZMA | Sem suporte | Sem suporte |
| LHA/LZH | Cabeçalhos de nível 0–3, Store, LH1–LH7, LZS/LZ5 e CRCs declarados | LH5 nos níveis 1/6/9, cabeçalhos de nível 2, arquivos comuns e pastas | Arquivos de nível 2 compatíveis com CRC por entrada |
| [PMA](docs/pt-BR/engineering/pma-streams.md) | Nível 0, PM0/PM1/PM2, estrutura CP/M exata e CRCs declarados | Sem suporte | Sem suporte |
| [ARJ](docs/pt-BR/engineering/arj-streams.md) | Store e métodos 1–4, cabeçalhos validados e CRC-32 completo do membro, XOR | Sem suporte | Sem suporte |
| [ARC](docs/pt-BR/engineering/arc-streams.md) | Store antigo e novo, métodos 3–9, estrutura exata e CRC-16 completo do membro | Sem suporte | Sem suporte |
| [BH](docs/pt-BR/engineering/bh-containers.md) | Membros comuns `BH 05 07`, método 8 Deflate bruto, tamanhos exatos e CRC-32 | Sem suporte | Sem suporte |
| [ALZ](docs/pt-BR/engineering/ace-alz-egg-format-sources.md) | Membros de volume único ou dividido com Store, Deflate bruto e BZip2 modificado pelo ALZ, tamanhos exatos e CRC-32, ZipCrypto | Sem suporte | Sem suporte |
| [EGG](docs/pt-BR/engineering/ace-alz-egg-format-sources.md) | EGG aceita Store, Deflate bruto, BZip2, AZO e LZMA com um ou vários blocos em arquivos não sólidos, inclusive com ZipCrypto ou AES-128/256, LEA-128/256. Um arquivo EGG dividido pode ser aberto a partir de qualquer volume no mesmo diretório. O XDZip une os volumes pelos IDs dos cabeçalhos. Grupos sólidos aceitam os mesmos perfis quando todos os trechos criptografados usam a mesma senha. | Sem suporte | Sem suporte |
| [PEA](docs/pt-BR/engineering/disk-image-archive-format-sources.md) | PEA 1.x de volume único, nomes UTF-8 e PCOMPRESS0–3. Aceita senha com AES, Twofish e Serpent em EAX de 128 e 256 bits, além de AES-128 HMAC-SHA1. O EAX triplo também aceita derivação de chaves por PBKDF2, scrypt e modo híbrido. | Sem suporte | Sem suporte |
| [Compound File (MSI)](docs/pt-BR/engineering/wim-msi-installer-format-sources.md#xdzip-compound-file-and-msi) | Navegue pelos armazenamentos e extraia fluxos brutos. Verifique a estrutura e a legibilidade | Sem suporte | Sem suporte |
| [NSIS (`.exe`)](docs/pt-BR/engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx) | Navegar, verificar e extrair arquivos comuns de instaladores NSIS 3 Unicode compatíveis. | Sem suporte | Sem suporte |
| ASAR | Arquivos e pastas armazenados, intervalos de dados compartilhados e SHA-256 declarados de arquivos e blocos | Sem suporte | Sem suporte |
| Z, TAR.Z (incluindo `.taz`) | Unix compress LZW, dicionários de 9–16 bits e perfis admitidos de CLEAR e alinhamento | Sem suporte | TAR.Z |
| Brotli, TAR.BR | Fluxos RFC 7932 comuns, janelas de 10–24 bits e todas as transformações do dicionário estático | 1/6/9 | TAR.BR |
| AES Crypt (`.aes`) | Versões 0–3, senha de abertura, HMAC de todo o texto criptografado e regras de comprimento específicas da versão | Sem suporte | Sem suporte |
| UU/UUE, XXE | Linhas tradicionais de comprimento declarado e envelopes begin-base64 admitidos, inclusive múltiplos membros | Sem suporte | Sem suporte |
| RAR | Formatos antigos, RAR5 e extensões RAR 7, com senhas, arquivos sólidos e volumes divididos | Sem suporte | Sem suporte |
| [WIM](docs/pt-BR/engineering/wim-msi-installer-format-sources.md) | WIM e SWM sem compressão, com XPRESS/LZX em blocos de 32 KiB ou LZMS e ESD com um ou mais grupos sólidos LZMS. O nome, a arquitetura e a versão podem ser exibidos. O aplicativo exibe as imagens e carrega os diretórios ao selecionar uma delas. A pesquisa na raiz e a verificação usam um índice paginado de até 8.388.608 entradas. Índices grandes exigem espaço temporário privado. | Sem suporte | Sem suporte |
| VHD, VHDX, GHO | VHD/VHDX fixos, dinâmicos e diferenciais com FAT, exFAT, NTFS (LZNT1) ou ext2, ext3 ou ext4 e desmontagem limpa. Fluxos de setores GHO/GHS experimentais. Lê arquivos FAT e NTFS de uma ou várias partições do Ghost 11.5.1 sem compactação ou com compactação rápida ou alta, inclusive volumes GHS. Com a senha correta, leia diretamente registros FAT e NTFS compatíveis do Ghost 11.5.1 e partes GHS, sem Ghost, WSL2 ou VHD intermediário. Também é possível ler registros de arquivos NTFS não criptografados na estrutura testada do Norton Ghost 2003. | Sem suporte | Sem suporte |
| CAB | Store, MSZip, Quantum, LZX e volumes na mesma pasta | Sem suporte | Sem suporte |
| ISO | ISO9660, Joliet e Rock Ridge | Imagem de dados ISO9660 + Joliet | [XDZip ISO9660/Joliet](docs/pt-BR/engineering/iso-creation.md) |
| UDF | UDF | UDF 1.02 | Sem suporte |
| ZIP SFX | Arquivos ZIP autoextraíveis validados | Windows x64, Store/Deflate, `.sfx.exe` | Sem suporte |

- A leitura de ZIP aceita ZipCrypto tradicional e WinZip AES-128/192/256. A criptografia cobre o conteúdo dos arquivos e os nomes continuam visíveis. É possível ler arquivos divididos com `.zip.001`, PKZIP `.z01` e convenções relacionadas. A criação usa volumes numerados. Consulte [extração com senha](docs/pt-BR/engineering/password-extraction.md) e [abertura de arquivos multivolume](docs/pt-BR/engineering/archive-opening.md).
- ZIP usa Deflate por padrão. Selecione **ZIP (Zstandard)** ou `--method zstd` para usar o método 93. O destinatário precisa de um leitor compatível. ZIP SFX aceita apenas Store e Deflate.
- LZMA Alone e Lzip v1 independentes são somente para leitura. LZMA não tem soma de verificação de conteúdo. O teste verifica estrutura, tamanhos e legibilidade. Veja [especificação de fluxos de um único arquivo](docs/pt-BR/engineering/single-file-streams.md) para extensões, entradas, limites de memória e admissão.
- XZ verifica o conteúdo conforme as checagens declaradas no fluxo. Se o fluxo declarar None, a verificação abrange apenas estrutura e legibilidade. ZIPX lê os métodos ZIP da tabela. Isso inclui WavPack para WAV sem perdas e PPMd I com reinício ou poda do modelo. A edição mantém os dados compactados e o método das entradas ZIP/ZIPX preservadas. Novas entradas usam Deflate.
- Ao alterar um 7z, os arquivos mantidos e adicionados são gravados em blocos em um novo arquivo compactado. Os limites são de 8 GiB por arquivo e 20 GiB por tarefa. Arquivos ZIP (AE-2) e 7z compatíveis com AES-256 e uma única senha mantêm a proteção ao editar. Conjuntos numerados compatíveis podem ser editados em uma nova cópia mantendo os originais somente leitura. Consulte [alteração de arquivos compactados](docs/pt-BR/engineering/archive-transfers.md).
- RAR / CAB são somente leitura. A [criação de ISO](docs/pt-BR/engineering/iso-creation.md) aceita arquivos comuns e pastas de um único volume, arquivos menores que 4 GiB e nomes Joliet com até 64 caracteres UCS-2 por componente. Somente imagens ISO com a estrutura de dados ISO9660/Joliet do XDZip podem ser editadas. As demais imagens ISO e as imagens UDF existentes permanecem somente leitura. Ler uma imagem nunca a monta nem executa. Consulte a [especificação de RAR](docs/pt-BR/engineering/rar-format-sources.md) e a [especificação dos módulos de formato](docs/pt-BR/engineering/native-codecs.md).
- A [criação de SFX](docs/pt-BR/engineering/sfx-creation.md) gera um extrator ZIP independente para Windows x64, sem precisar de Qt ou do xdzip instalado. Ele permite escolher o destino, tratar conflitos e cancelar, e nunca executa os arquivos extraídos. Senhas, volumes e comandos de início automático são incompatíveis. Arquivos `.exe` genéricos ficam fora das associações de arquivos.
- DEB exibe `members/`, `control/` e `data/` como visualizações de exportação. Extrair tudo inclui os membros brutos e o conteúdo expandido. Nada é instalado e nenhum script é executado. A área de controle aceita dados sem compactação, GZIP, XZ e Zstandard. A de dados aceita também BZip2 e LZMA. A verificação cobre a legibilidade do contêiner e os testes declarados, sem autenticar o pacote. Consulte a [especificação de DEB](docs/pt-BR/engineering/deb-containers.md).
- Z e TAR.Z permitem verificar a estrutura e a legibilidade sem somas de verificação. A criação de Z independente e o reparo de fluxos antigos danificados não estão disponíveis. Veja [especificação de Unix compress](docs/pt-BR/engineering/compress-streams.md).
- UU/UUE e XXE validam a estrutura e a legibilidade sem somas de verificação. Os caminhos e modos dos cabeçalhos não concedem permissão para gravar ou executar. Nomes codificados no padrão GNU e reparo de arquivos multipartes estão fora do [perfil de envelopes de texto](docs/pt-BR/engineering/text-envelopes.md).
- Abrir ou extrair um ASAR somente leitura não inicia o aplicativo contido nele. Dados externos `unpacked` e links declarados ficam visíveis e não são processados. Não há acesso a pastas vizinhas nem restauração de permissões de execução. Hashes opcionais detectam danos. Os registros sem hash oferecem apenas verificações de estrutura e legibilidade. Consulte a [especificação de ASAR](docs/pt-BR/engineering/asar-containers.md).
- Abra instaladores NSIS compatíveis pelo seletor de arquivos. O XDZip lê os arquivos incorporados como dados e verifica o CRC do instalador quando presente.
- A criação LHA/LZH usa LH5, cabeçalhos de nível 2 e nomes UTF-8. Ferramentas antigas do Windows podem exibir os nomes na página de códigos tradicional. Arquivos compatíveis de nível 2 podem ser alterados. Nomes antigos são decodificados antes dos separadores, e os CRCs presentes são verificados durante a decodificação do conteúdo. Entradas antigas sem CRC permitem verificar apenas estrutura e legibilidade. Senhas, volumes e reparo ficam fora do escopo. PMA usa um perfil separado somente para leitura. Veja [especificação de LHA](docs/pt-BR/engineering/lha-containers.md).
- ARJ é somente leitura. Membros binários e de texto legado entregam os bytes cobertos pelo CRC sem converter quebras de linha. Volumes, perfis de recuperação ou segurança, links e objetos especiais são incompatíveis. Métodos desconhecidos permanecem visíveis e impedem a verificação completa.
- ARC continua somente para leitura. Use `--password-stdin` com `xdzip test` ou `xdzip extract` para ler ARC Garble com senha ASCII. Sem senha, a verificação segue o perfil ARC comum. [ARC](docs/pt-BR/engineering/arc-streams.md)
- A leitura de BH aceita o perfil `BH 05 07` de método 8 Deflate bruto. Métodos desconhecidos, criptografia, pastas, volumes, dados finais e prefixos SFX ficam excluídos.

- Você pode verificar todo o ZIP com índice em disco e extrair arquivos comuns selecionados dentro dos limites da tarefa. A edição continua indisponível. [indexação de arquivos grandes](docs/pt-BR/engineering/large-index.md)
- GZIP normal e candidatos XPI/APK/IPA/CBZ derivados de ZIP seguem a [especificação de fluxos de um único arquivo](docs/pt-BR/engineering/single-file-streams.md). Codificações antigas de nomes são detectadas quando possível. Nomes curtos ou codificações misturadas nem sempre podem ser identificados de forma conclusiva. Veja [codificação de nomes de arquivos](docs/pt-BR/engineering/filename-encoding.md).

- AES Crypt exige a senha de abertura antes de exibir os metadados. Todos os MACs do texto criptografado precisam ser válidos. As versões 0–2 deixam sem autenticação o resto do comprimento final. Extensões não concedem permissões. Consulte a [especificação de AES Crypt](docs/pt-BR/engineering/aescrypt-envelopes.md).

- A detecção de Brotli e TAR.BR sem uma assinatura inequívoca exige validar todo o conteúdo. O formato não tem soma de verificação. Brotli usa uma janela de 64 KiB, metablocos sem compressão e referências anteriores. A saída pode ser maior. É possível editar arquivos TAR.BR compatíveis. Dicionários compartilhados e extensões de janela grande ficam fora de [perfil Brotli aceito](docs/pt-BR/engineering/brotli-streams.md).

<a name="xdzip-command-line"></a>

## Linha de comando

A CLI independente funciona sem Qt ou sessão gráfica. Ela lista, extrai, cria, adiciona arquivos a um arquivo compactado e verifica, com suporte a saída JSON. Descompacte o arquivo `xdzip-cli-<version>-` e execute `./bin/xdzip --help` no macOS ou Linux, ou `.\bin\xdzip.exe --help` no Windows PowerShell. Mantenha o programa auxiliar incluído ao lado do executável. O [guia rápido da CLI](docs/pt-BR/integration/README.md) explica os primeiros comandos e a instalação no PATH. Também é possível compilar a partir do código-fonte.

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/cli.py build
python3 scripts/cli.py test
build/cli/bin/xdzip --help
build/cli/bin/xdzip list archive.zip --json
build/cli/bin/xdzip list archive.zip --include "*.txt" --jsonl
build/cli/bin/xdzip batch jobs.jsonl
build/cli/bin/xdzip volumes data.zip.002 -C output
build/cli/bin/xdzip volumes data.7z.001 -C output --volume-size 10MiB
build/cli/bin/xdzip recover damaged.zip --json
build/cli/bin/xdzip extract archive.zip -C output
```

No Windows, use `python` e acrescente `.exe` ao nome do executável. No Linux, a execução requer OpenSSL 3 e certificados do sistema. A compilação requer também `libssl-dev` e `pkg-config`. Consulte o [guia da CLI](docs/pt-BR/engineering/command-line.md) para senhas, uso não interativo, códigos de saída, instalação do comando e limites de atualização.

<a name="xdzip-build-from-source"></a>

## Compilar a partir do código-fonte

A interface de desktop usa Qt Quick/QML conectado ao núcleo Rust por uma camada fina de C++. A lógica de formato, consulta e tarefas é independente do Qt. A leitura de 7z, RAR, CAB, ISO e UDF e a gravação de 7z usam processos isolados. A criação de ISO ocorre no processo principal Rust. O SFX independente do Windows usa caixas de diálogo do sistema sem Qt.

A documentação fica em `docs/`. Os parâmetros visuais, a terminologia e as listas de dependências usados por geradores e verificações ficam em `specs/`. Os projetos de alta fidelidade ficam em `design/hifi/`.

Instale Python 3.10+, Git, CMake 3.24+, Ninja, rustup e o compilador e SDK da sua plataforma. Em seguida, obtenha o código-fonte e compile. Se já clonou o repositório para a CLI, comece por `prepare`.

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/desktop.py prepare --install-rust --install-qt
python3 scripts/desktop.py doctor
python3 scripts/desktop.py build
python3 scripts/desktop.py test
```

No Windows, use um ambiente de desenvolvimento MSVC x64. No macOS, use um terminal Apple Silicon nativo e Xcode Command Line Tools. As ferramentas padrão do Qt 6.8.2 ficam em `build/toolchain/`. Use `--qt-prefix` se o Qt já estiver instalado. O [guia de compilação](docs/pt-BR/engineering/developer-build.md) descreve dependências, inicialização, empacotamento e verificação. A CLI e o desktop usam pontos de entrada separados. A compilação para desktop também inclui uma CLI privada cujo ponto de entrada deve ser ativado explicitamente.

Os pacotes de desenvolvimento são experimentais. Os arquivos de desenvolvimento para Windows e Linux também ficam disponíveis em execuções manuais bem-sucedidas do [fluxo de componentes Qt](https://github.com/xiaodaozhi/xdzip/actions/workflows/qt-components.yml). A CI habitual não gera pacotes de desenvolvimento automaticamente.

<a name="xdzip-documentation-and-contributing"></a>

## Documentação e contribuições

| Tema | Onde começar |
| --- | --- |
| Uso no desktop e scripts | [Manual do usuário](docs/pt-BR/user-guide/README.md), [integração pela linha de comando](docs/pt-BR/integration/README.md) |
| Projeto e implementação | [Referência técnica](docs/pt-BR/reference/README.md) |
| Privacidade e tratamento dos dados | [Política de privacidade](PRIVACY.md), [versão em chinês](PRIVACY.zh-CN.md) |
| Compilar e contribuir | [Guia de contribuição](docs/pt-BR/contributing/README.md) |
| Alterações e trabalho planejado | [Histórico de alterações](CHANGELOG.pt-BR.md), [issues do GitHub](https://github.com/xiaodaozhi/xdzip/issues) |
| Contribuições | [Regras de contribuição](CONTRIBUTING.md), [código de conduta](CODE_OF_CONDUCT.md) |
| Políticas do projeto | [Governança](GOVERNANCE.md), [segurança](SECURITY.md) |

Comentários e contribuições são bem-vindos. Ao reportar um erro, inclua a versão ou o commit, o sistema e a arquitetura, etapas de reprodução e o resultado observado. Crie suas próprias amostras e evite incluir informações sensíveis. Relate problemas de segurança de forma privada em [Report a vulnerability](https://github.com/xiaodaozhi/xdzip/security/advisories/new).

<a name="xdzip-license"></a>

## Licença

O conteúdo original do projeto é licenciado sob a [Apache License 2.0](LICENSE). Consulte também [COPYRIGHT](COPYRIGHT). Qt, codecs, fontes e outras dependências têm as próprias licenças. A [documentação de licenças](docs/pt-BR/engineering/licensing.md) lista origens e avisos. As publicações oficiais não fornecem um arquivo separado do código-fonte correspondente. Consulte a [entrega do código-fonte](docs/pt-BR/engineering/source-delivery.md). As obrigações aplicáveis relativas ao código-fonte, à religação e aos avisos continuam valendo. Cada candidato a lançamento requer uma revisão própria. Os registros históricos estão em [#4](https://github.com/xiaodaozhi/xdzip/issues/4) e [#53](https://github.com/xiaodaozhi/xdzip/issues/53).
