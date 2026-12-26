<a name="xdzip-iso9660-and-joliet-creation"></a>
# Imagens de dados (ISO / UDF)

[English](../../engineering/iso-creation.md) | [简体中文](../../zh-CN/engineering/iso-creation.md) | [繁體中文](../../zh-TW/engineering/iso-creation.md) | [日本語](../../ja-JP/engineering/iso-creation.md) | [한국어](../../ko-KR/engineering/iso-creation.md) | [Français](../../fr-FR/engineering/iso-creation.md) | [Deutsch](../../de-DE/engineering/iso-creation.md) | [Español](../../es-ES/engineering/iso-creation.md) | Português (Brasil) | [Русский](../../ru-RU/engineering/iso-creation.md)

O primeiro módulo de gravação cria uma única imagem de dados não inicializável, com setores de 2048 bytes, um espaço de nomes principal ISO9660 e um suplementar Joliet. Ele segue a [quinta edição da ECMA-119](https://ecma-international.org/wp-content/uploads/ECMA-119_5th_edition_december_2024.pdf), incluindo a especificação Joliet reproduzida no Anexo C. Nenhum mecanismo externo de criação de imagens é vinculado ou executado.

São aceitos apenas arquivos comuns e pastas explícitas. Joliet preserva os nomes exatamente em UCS-2 big-endian, com até 64 caracteres por componente. O caminho Joliet codificado completo tem limite de 240 bytes, incluindo os bytes de versão do arquivo e a contagem de pastas pai. Caracteres dos planos suplementares, `*`, `?`, `;`, caminhos relativos inseguros, caminhos duplicados, pastas pai ausentes e conflitos entre arquivos e pastas são rejeitados antes da gravação. Os identificadores principais são aliases ASCII únicos e determinísticos. Os nomes em Joliet são preservados. O perfil limita a hierarquia a oito níveis com a raiz, a quantidade de pastas a 65535 com a raiz, o tamanho de cada arquivo a menos de 4 GiB, toda a imagem a 20 GiB e os metadados planejados a 64 MiB. Os horários usam UTC e ficam na faixa representável no disco.

O gravador planeja as duas árvores e as tabelas de caminhos em little-endian e big-endian antes de gravar o conteúdo dos arquivos em fluxo. Registros de pastas não atravessam limites de setores. Cada setor é preenchido com zeros e as duas representações numéricas são equivalentes. Os índices de entrada fixados permitem acesso aos fluxos, sem acesso aos caminhos do sistema de arquivos. Cancelamento, entrada curta ou crescente, erros de saída ou esgotamento de recursos interrompem a codificação. Apenas o processo hospedeiro pode gravar a saída temporária em definitivo.

Antes da gravação definitiva, a criação reabre a imagem inteira, compara os registros pelos nomes Joliet decodificados sem depender da ordem e compara os bytes dos arquivos com a origem fixada. A verificação estrutural de imagens ISO arbitrárias é separada dessa comparação. ISO não fornece somas de verificação para arquivos comuns. Leitores independentes devem verificar os aliases principais, os nomes Joliet exatos e os bytes dos arquivos.

## UDF 1.02

Imagem de dados UDF 1.02 em um volume. Arquivos menores que 4 GiB e nomes de até 127 caracteres UCS-2 e 255 bytes UTF-8. Sem inicialização. O UDF usa uma partição física, setores de 2048 bytes e Unicode compactado OSTA. Aceita arquivos comuns e diretórios com até oito níveis incluindo a raiz e 20 GiB por imagem. O nível é fixado em 0, sem compactação, criptografia ou divisão.

## ISO9660 / Joliet

Somente imagens ISO com a estrutura de dados ISO9660/Joliet do XDZip podem ser editadas. As demais imagens ISO e as imagens UDF existentes permanecem somente leitura. Antes de editar, o XDZip reconstrói e compara os dois espaços de nomes, tabelas de caminhos, datas e preenchimento. Dados de inicialização, Rock Ridge, estruturas híbridas, dados adicionais ou qualquer divergência impedem a regravação. Os aliases ASCII primários são gerados novamente. Antes da substituição, o XDZip reabre a imagem temporária e compara nomes e bytes dos arquivos com as fontes. Em caso de cancelamento ou falha na verificação, o original é preservado.
