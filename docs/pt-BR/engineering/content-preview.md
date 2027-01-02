<a name="xdzip-content-preview"></a>

# Visualização de conteúdo

[English](../../engineering/content-preview.md) | [简体中文](../../zh-CN/engineering/content-preview.md) | [繁體中文](../../zh-TW/engineering/content-preview.md) | [日本語](../../ja-JP/engineering/content-preview.md) | [한국어](../../ko-KR/engineering/content-preview.md) | [Français](../../fr-FR/engineering/content-preview.md) | [Deutsch](../../de-DE/engineering/content-preview.md) | [Español](../../es-ES/engineering/content-preview.md) | Português (Brasil) | [Русский](../../ru-RU/engineering/content-preview.md)

A prévia aguarda 120 ms de estabilidade da sessão, consulta e item. Ocultar propriedades ou iniciar a pesquisa de texto completo cancela a solicitação. Resultados obsoletos são descartados. O visualizador recebe chaves opacas. São mantidos até 100 registros de texto. Após a limpeza, janelas anteriores não podem restaurá-los. A janela principal localiza arquivos adjacentes pela consulta atual. A versão de origem e o resumo da cópia são verificados novamente antes de enviar alterações externas e os controles de confirmação são mantidos.

Quando o cartão de propriedades está visível, selecionar um arquivo suportado inicia a visualização após a seleção se estabilizar. O ícone de atualização aparece no canto superior direito quando o ponteiro está sobre a visualização ou o botão recebe foco do teclado; ele recarrega o arquivo selecionado. O cartão informa falhas de leitura ou decodificação e mostra uma mensagem para seleção múltipla. A janela principal e o visualizador independente de propriedades compartilham esses comportamentos e a janela de senha existente. Os metadados permanecem disponíveis separadamente.

<a name="xdzip-capabilities-and-budgets"></a>

O visualizador independente usa um processo separado com limite de 15 segundos por solicitação. Os PDFs podem ter até 32 MiB e 500 páginas. Apenas páginas estáticas são renderizadas, sem executar scripts ou ações. O texto é extraído somente para a pesquisa ou a visualização de texto. Em UTF-8, o limite é de 1 MiB para Markdown e 4 MiB para CSV, TSV, JSON e XML. As tabelas exibem até 20.000 registros. XML não aceita DTD.

## Capacidades e orçamentos

TTF e OTF aceitam até 16 MiB. Um processo isolado desenha glifos de 12 a 48 pixels para até 48 unidades UTF-16, sem instalação ou substituição. Escritas complexas podem variar. Trocar de arquivo ou fechar as propriedades libera a prévia.

WAV, FLAC, MP3, MP4, M4A, M4V e MOV são lidos sob demanda até 64 MiB e verificados antes da análise em Rust. A família MP4 admite 8192 blocos e 32 faixas. A taxa de quadros é a média quando disponível. Não há decodificação de mídia nem carregamento externo.

Apenas arquivos regulares legíveis, com tamanho conhecido e sem nomes perigosos são suportados. A prévia e o editor integrado usam as mesmas regras para os nomes de arquivo. Eles reconhecem formatos de texto como GPX e verificam o conteúdo de arquivos sem extensão ou com uma extensão desconhecida. Os arquivos do PowerShell são reconhecidos pelas mesmas regras em todas as plataformas. Para tipos de texto conhecidos, a prévia e o editor também detectam UTF-16 sem BOM, GB18030, Big5, Shift_JIS e Windows-1252. A declaração XML de uma codificação compatível tem prioridade sobre a detecção de codificações antigas. Tipos desconhecidos exigem UTF-8 válido ou UTF-16 com BOM. A entrada e o UTF-8 convertido têm limite de 256 KiB cada. Cabeçalhos binários e caracteres de controle decodificados, como NUL, são rejeitados. Tags, URLs, código e macros aparecem como texto simples.

| Tipo de imagem | Escopo e comportamento real nas três plataformas |
| --- | --- |
| PNG, JPEG (jpg, jpeg, jfif, jpe) | Ler integralmente uma imagem estática e aplicar metadados de transformação disponíveis para orientação |
| GIF, WebP | Imagem estática ou primeiro quadro de animação; animações não são reproduzidas |
| BMP, ICO/CUR | Imagem comum ou imagem padrão do decodificador; CUR não ativa cursor do sistema |
| ICNS | Imagens PNG ou JPEG2000 incorporadas suportadas por decodificador de sistema disponível, até 256 blocos; tipos incorporados desconhecidos e ícones antigos de bitmap bruto/RLE são explicitamente rejeitados |
| TGA | Imagens true-color não comprimidas de 16/24/32 bits, sem mapa de cores nem ID de imagem, com origem à esquerda; completar rodapé legado ausente para o mesmo layout; sem RLE ou cor indexada |
| TIFF (tif, tiff) | Apenas primeira página; páginas não são percorridas automaticamente |
| SVG | Vetor estático UTF-8 rasterizado após análise restrita; veja o subconjunto abaixo |
| HEIC/HEIF | Apenas macOS, usando o plugin oficial Qt com ImageIO do sistema; explicitamente rejeitado nas demais plataformas |

AVIF, RAW, PSD, EXR, PDF, Office e bibliotecas independentes de decodificadores de terceiros não são adicionados. Extensão, verificações Rust de assinatura de formato e decodificadores Qt fixados determinam juntos a admissão. Plugins adicionais instalados no sistema não se tornam recursos do produto e outros decodificadores não são sondados automaticamente.

O conteúdo de imagem codificado é limitado a 16 MiB. As filas de eventos Rust e a caixa Qt têm limite de 32 MiB cada; o orçamento de comandos permanece 8 MiB. Largura e altura originais têm no máximo 16.384 cada, com no máximo 33.554.432 pixels no total. Admissão da fonte e miniatura de saída são contabilizadas separadamente: largura e altura finais de no máximo 512 cada, proporção preservada e RGBA8 de no máximo 1 MiB. Fotos como imagens de 12 MP podem ser lidas como miniaturas dentro dos orçamentos. Alguns decodificadores leem o original antes de reduzir, portanto o tamanho da miniatura não comprova uso interno de apenas 1 MiB. Perfis de cor disponíveis são convertidos para sRGB; perfis desconhecidos mantêm o resultado do decodificador. Não se promete prova profissional de cores.

O provedor assíncrono de imagens Qt recebe apenas tokens aleatórios, não caminhos de sistema nem URLs de rede. No máximo 32 MiB de conteúdo codificado são mantidos globalmente e até duas tarefas de decodificação executam em paralelo. Cada tarefa cancelada ainda em liberação pode manter no máximo uma entrada de 16 MiB. Cada tarefa inicia o processo privado adjacente fixado `xdzip-image-preview`, sem passar caminhos do arquivo compactado, senhas, identificadores de destino ou credenciais do aplicativo. A saída permite apenas um cabeçalho de tamanho fixo e RGBA8 com largura, altura e comprimento estritamente correspondentes, sem saída adicional. Falhas, quedas, quadros inválidos, tempo esgotado e resultados tardios não podem ser exibidos.

O host impõe prazo total de cinco segundos desde o início e verifica a validade da solicitação a cada 50 ms. Fechar, cancelar ou mudar de entrada encerra e recolhe o processo. O processo limita alocações QImage a 128 MiB. Windows usa um Job com 512 MiB de memória comprometida do processo e três segundos de CPU de usuário. Unix usa três segundos de CPU, desativa core dumps e limita descritores de arquivo. Linux limita espaço de endereços a 512 MiB e tamanho de arquivos regulares a zero. macOS acrescenta 512 MiB de espaço de endereços além das reservas virtuais dyld existentes; não é um limite rígido de RSS. O ImageIO do sistema pode usar recursos de runtime apoiados em arquivos, portanto cada arquivo regular é limitado a 16 MiB e excessos ainda encerram a decodificação. O aplicativo não exporta cópia de entrada do arquivo compactado; recursos do sistema e saída da entrada são gerenciados separadamente. Isso isola falhas e recursos de um decodificador privado, não é uma caixa de permissões do kernel para programas arbitrários de terceiros.

Cada visualização pode ler até 256 MiB do arquivo compactado e executar até 256 MiB de trabalho auxiliar. A visualização automática admite até 64 MiB de decodificação e avanço sequencial. Se um arquivo sólido ou sequencial ultrapassar esse orçamento, **Continuar a leitura** inicia uma visualização cancelável com 512 MiB de decodificação. Os limites do arquivo, da imagem, da origem e do mecanismo do formato continuam aplicáveis. O painel informa o limite atingido ou se a visualização de imagens está ocupada.

ZIP e ZIP64 verificam novamente o diretório central e os limites físicos da entrada selecionada e leem apenas os dados dessa entrada. TAR sem compactação verifica os cabeçalhos e a estrutura antes de ler a entrada na posição correspondente. TAR compactado usa o mesmo orçamento para verificar o diretório e decodificar até a entrada. Se a visualização não puder continuar, o painel de propriedades permite extrair o arquivo selecionado.

<a name="xdzip-static-svg-subset"></a>

## Subconjunto SVG estático

SVG usa o mesmo caminho de renderização Qt Svg nas três plataformas desktop. Antes da renderização, um analisador XML em fluxo reconstrói gráficos estáticos, texto, estilos, definições internas, gradientes, e recortes suportados. Os limites são 8.192 elementos, 64 níveis, 64 atributos por elemento, 1 MiB por atributo e 16 MiB de saída total. Metadados não participam da renderização. Elementos de estilo aceitam apenas texto; combinar segmentos de texto XML e CDATA antes de verificar todo o CSS para que a segmentação não contorne restrições de referências externas.

Rejeitar DTDs, entidades, instruções de processamento, scripts, eventos, animação, foreignObject, elementos image, arquivos de fontes, estilos externos e referências a recursos externos. href e CSS url aceitam apenas identidades de fragmento simples no documento atual. xml:base, src, importações CSS e formas escapadas são proibidos. Bitmaps incorporados e SVGZ estão fora do subconjunto. Elementos de desenho desconhecidos ou conteúdo proibido fazem toda a visualização falhar em vez de serem descartados silenciosamente e apresentados como completos. Isso suporta SVG estático comum sem afirmar todas as capacidades SVG ou de navegador. A prévia SVG exclui padrões, marcadores, máscaras e filtros.

<a name="xdzip-integrity-passwords-and-lifecycle"></a>

## Integridade, senhas e ciclo de vida

A visualização reutiliza identidade física congelada, versão da fonte, localização dos dados e decodificadores existentes. O conteúdo deve ser totalmente decodificado até EOF e concluir as verificações disponíveis de integridade e autenticação do formato antes de texto ou imagens codificadas chegarem à visualização. Formatos como TAR sem somas de conteúdo por arquivo mantêm apenas as garantias existentes de estrutura e legibilidade. Índices grandes em disco usam leituras limitadas de dados selecionados sem carregar todos os metadados no Qt.

Senhas são vinculadas apenas à solicitação atual e usam o contêiner existente que zera os dados; erros, ambiguidade de autenticação e cancelamento seguem categorias existentes, com até dez tentativas. Fechar a janela de senha cancela apenas a visualização e mantém o diretório utilizável. Abrir, navegar e outros comandos de leitura em primeiro plano têm prioridade sobre uma leitura de visualização pendente. Fechar a visualização, mudar de entrada, ocultar uma página de arquivo compactado ou fechar uma sessão limpa o conteúdo; solicitações invalidadas e resultados de decodificação não podem restaurar conteúdo antigo. Falha e cancelamento descartam conteúdo parcial não verificado, não gravam cópia da entrada nem iniciam aplicativo do sistema. A abertura temporária por clique duplo segue seu [fluxo separado](archive-opening.md).

<a name="xdzip-toolchain-and-acceptance"></a>

## Ferramentas e aceitação

`desktop.py prepare --install-qt` adiciona qtimageformats do Qt 6.8.2 fixado a SDKs novos ou existentes; doctor verifica Svg e plugins necessários antes da compilação. Fontes oficiais, hashes, avisos e correspondência do SDK estão na configuração compartilhada. libwebp/libtiff incluídos pelo Qt e bibliotecas de formatos adicionadas separadamente são gerenciados independentemente. `check-image-preview.py` verifica o processo real, plugins e decodificação mínima em testes padrão, verificação de implantação Windows/Linux e empacotamento Mac autorizado. Mac inclui offscreen explicitamente e limpa substituições de busca do SDK antes da autoverificação; pastas de plugins do SDK de desenvolvimento não substituem testes do pacote de runtime real.

A compilação para desktop usa Qt 6.8.2 com o QtGui reconstruído com libpng 1.6.59 e o plug-in TIFF reconstruído com libtiff 4.7.2. O registro do SDK associa esses binários ao código-fonte e aos textos de licença fixados. A verificação da implantação decodifica imagens PNG e TIFF próprias e confere os pixels resultantes.

Regressões usam imagens próprias cobrindo cada tipo, primeiros quadros de animação, primeiras páginas TIFF, transparência, fotos de 12 MP, HEIC no macOS e rejeição em outras plataformas, definições internas SVG e rejeição de recursos externos, entrada danificada, excesso de pixels, quadros inválidos, tempo esgotado e cancelamento. Caminhos reais de arquivos compactados continuam cobrindo senhas, integridade, identidade da fonte e limpeza após invalidação da interface. O layout segue o [padrão visual](../visual/design-standard.md#主动内容预览); reutilizar evidências de layout inalteradas conforme a [verificação](../../../developers/qa/README.md) e observar a exibição real das imagens adicionadas.
