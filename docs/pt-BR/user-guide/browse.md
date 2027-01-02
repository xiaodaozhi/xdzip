# Navegar, selecionar e visualizar arquivos

[English](../../user-guide/browse.md) | [简体中文](../../zh-CN/user-guide/browse.md) | [繁體中文](../../zh-TW/user-guide/browse.md) | [日本語](../../ja-JP/user-guide/browse.md) | [한국어](../../ko-KR/user-guide/browse.md) | [Français](../../fr-FR/user-guide/browse.md) | [Deutsch](../../de-DE/user-guide/browse.md) | [Español](../../es-ES/user-guide/browse.md) | Português (Brasil) | [Русский](../../ru-RU/user-guide/browse.md)

1. Abra um arquivo compactado. Para entrar em uma pasta, use a árvore de diretórios ou clique duas vezes na linha. Use a barra de caminho para voltar a uma pasta acima.
2. Digite parte de um nome de arquivo e pressione Enter. A busca inclui a pasta atual e suas subpastas. Escolha a visualização em lista ou grade e a ordem de classificação. As pastas aparecem antes dos arquivos nos dois sentidos.
3. Selecione entradas com as caixas de seleção ou com as teclas de seleção do sistema. **Selecionar tudo** abrange a busca atual, inclusive linhas fora da área visível. Confira quantos itens estão selecionados antes de extrair.
4. Com as propriedades visíveis, selecione um único arquivo para ver sua prévia. Passe o ponteiro sobre a prévia e clique no ícone de recarregar no canto superior direito. Se você selecionar vários itens, o cartão exibirá um aviso. O texto deve estar em UTF-8 ou UTF-16 com BOM e ter até 256 KiB. Imagens têm limites de tamanho próprios. Apenas um subconjunto de SVG estático é aceito. HEIC/HEIF está disponível no macOS. Se a visualização não estiver disponível, você ainda pode extrair o arquivo se a entrada aceitar essa operação. [Formatos e limites da visualização](../engineering/content-preview.md)

Nas propriedades de TTF ou OTF, ajuste o texto e o tamanho da amostra. Caixas riscadas indicam glifos ausentes. Use “Ver dados da mídia” para consultar duração, codecs, resolução, taxas de quadros e amostragem e canais disponíveis por faixa, sem reprodução.

Dê um clique duplo em um arquivo, pressione Enter ou escolha **Abrir** no menu. Textos, imagens e PDFs compatíveis abrem por padrão nas ferramentas integradas. Em **Configurações / Geral**, escolha separadamente como abrir textos, imagens e PDFs. As três janelas oferecem **Exportar** e **Mais ações / Abrir com o aplicativo associado**. O aplicativo associado recebe uma cópia temporária da entrada salva. **Salvar** no editor integrado substitui a entrada no arquivo compactado. Textos acima de 16 MiB e textos em arquivos compactados somente leitura podem ser consultados e exportados. [Abertura temporária](../engineering/archive-opening.md)

No editor, Ctrl+G vai até uma linha. A barra inferior mostra linha, coluna, codificação e quebra de linha. Em **Mais**, ajuste a quebra automática, o realce de sintaxe e a formatação de JSON. Ative `.*` para expressões regulares. Ao substituir, `$1` insere o primeiro grupo e `$$` um cifrão.

Em Mais, busque `12:34:56` ou `2026-03-21 12:34:56` para ir à primeira ocorrência e depois voltar à posição anterior. Separe até oito palavras de 64 caracteres com ponto e vírgula. Aplique o campo vazio para limpar. A visualização hexadecimal encontra `50 4B` entre páginas e aceita posições a partir de zero como `16` ou `0x10`. Selecione de um a oito bytes para ver valores sem sinal LE e BE. A cópia mantém a ordem.

Se o texto aparecer incorreto, reabra com outra codificação antes de editar. Escolha a codificação ao salvar e revise as mudanças. A visão hexadecimal mostra os bytes salvos. Se houver perda, escolha UTF-8. Para arquivos incompatíveis, acesse a visão hexadecimal no menu de contexto.

Clique no número de uma linha para destacar toda a linha lógica, incluindo as partes quebradas automaticamente. Clique novamente para remover o destaque. É possível marcar várias linhas, inclusive em arquivos somente para leitura. O destaque aparece junto aos resultados da busca e é limpo ao fechar a janela do editor.

Para escolher o modo apenas desta vez, clique com o botão direito no arquivo e escolha **Abrir com / Abrir com a ferramenta integrada** ou **Abrir com / Abrir com o aplicativo associado**.

Por padrão, os arquivos compactados abrem em abas. Altere a configuração para abri-los em janelas separadas. Um ZIP/ZIP64 comum em arquivo único pode indexar até um milhão de registros físicos. Índices grandes carregam linhas sob demanda. Você pode verificar todo o ZIP com índice em disco e extrair arquivos comuns selecionados dentro dos limites da tarefa. A edição continua indisponível. [Limites de arquivos grandes](../engineering/large-index.md)

No visualizador, use Alt+Left ou Alt+Right para percorrer arquivos do mesmo tipo na ordem da lista atual. Salve as alterações antes. Em Mais, ative ou desative a gravação do cursor, posição e quebra de linha ou limpe o histórico. A gravação fica desativada por padrão e no modo privado. Se a origem mudar, a leitura começa do início. Os resultados da pesquisa têm prioridade.

Na prévia de imagens, PDF e documentos, use Ctrl++ e Ctrl+- para o zoom, Ctrl+1 para tamanho real, Ctrl+2 para ajustar à largura e Ctrl+0 para redefinir. O texto é reorganizado e os limites de renderização de PDF continuam em vigor.

Após a edição externa, só é possível atualizar um original gravável se apenas a cópia temporária mudou. Se o original mudou, exporte a cópia para outro local.

## Prévia de documentos

Em Configurações, Geral, **Abrir arquivos PDF**, escolha o leitor interno ou o aplicativo do sistema. A atualização mantém a preferência anterior de arquivos de texto. Depois, as opções são independentes. Na barra inferior, mude de página, ajuste o zoom, gire ou atualize. No menu da barra de título, selecione página única, leitura contínua ou texto simples. A busca aceita diferenciação de maiúsculas, palavras inteiras e expressões regulares. PDFs são somente leitura.

O visualizador integrado permite navegar por páginas PDF estáticas, ampliar, girar e pesquisar na camada de texto. Digitalizações sem texto não permitem pesquisa. Ações e scripts de PDF não são executados. A exportação preserva o original.

Na prévia do editor, navegue pelos títulos Markdown, filtre CSV e TSV ou expanda nós JSON e XML e copie caminhos. Volte ao original para editar o rascunho. As imagens Markdown devem usar caminhos relativos do mesmo arquivo compactado.

## Busca e filtros rápidos

Clique na seta ao lado da lupa para escolher um filtro ou **Adicionar condição**. Edite o valor selecionado e pressione Enter. Salve até 12 filtros aplicados no dispositivo. Para remover um deles, aplique-o e escolha **Remover este filtro**.

A busca compara trechos do caminho na pasta atual e nas subpastas sem diferenciar maiúsculas. `*` corresponde a qualquer sequência e `?` a um caractere. Padrões com `/` comparam o caminho completo. Separe condições com espaços, use aspas para frases e `-` para excluir. `literal:` busca texto literal.

```text
ext:jpg,png size:>=1M -draft
*.txt date:2025-01-01..2025-12-31
type:file encrypted:yes -warning:yes
method:store size:1K..10M
```

Use tamanhos em bytes inteiros ou unidades binárias `K`, `M`, `G`. Datas usam o dia exibido. Intervalos incluem os limites. Valores desconhecidos não correspondem ao critério associado. `method:store` seleciona o método efetivo 0.

Clique com o botão direito e escolha **Abrir pasta do arquivo**. **Voltar aos resultados** restaura a busca, a ordenação e o arquivo exato mesmo com nomes repetidos. Sem seleção, a extração rápida e **Extrair resultados** processam apenas os arquivos correspondentes. Uma pasta encontrada não inclui seus descendentes.

Faça uma pausa ao digitar para filtrar nomes ou pressione Enter para buscar imediatamente. As condições ativas ficam no topo do menu da lupa. Clique na condição para editar o texto ou no botão de fechar ao lado para removê-la.

No menu de pesquisa, **Pesquisa de texto completo** combina texto sensível a maiúsculas e filtros. Escolha a pasta atual, abas abertas, arquivos compactados diretamente em uma pasta ou a seleção e defina a profundidade. Por padrão, a pesquisa diferencia maiúsculas. Você pode usar palavras inteiras ou expressões regulares. Durante a busca, expanda a contagem e clique duas vezes no trecho. Ao voltar, os filtros e a posição da aba são mantidos. Sem texto, só os atributos são pesquisados. **Exportar lista** refaz a pesquisa. Selecione origem, caminhos, tamanho e SHA-256 e salve como CSV, JSON, TXT ou HTML com um nome novo.

## Explorar arquivos compactados aninhados

Escolha a abertura em **Configurações / Geral** ou use o botão direito para mudar apenas desta vez. Por padrão, a navegação continua na aba atual. **Abrir com xdzip** abre uma cópia verificada conforme a preferência de abas ou janelas. O aplicativo associado pelo sistema também pode ser o xdzip.

Use a barra de caminho para voltar ou Alt+Up (Command+Up no macOS) para subir um nível. Você pode pesquisar, visualizar e extrair em cada nível. Para editar nesta aba, todos os níveis devem permitir alterações. Cada arquivo interno deve ter no máximo 64 MiB antes e depois da edição. Depois de verificar cada nível, o XDZip substitui o arquivo externo e volta à pasta externa.

Mantenha a aba original aberta. Se o aplicativo associado alterar a cópia temporária (até 64 MiB), você poderá atualizar, ignorar ou exportar. A atualização exige confirmação e a origem intacta.

## Ver imagens e ler quadrinhos CBZ

Abra uma imagem no visualizador integrado. A ordem natural (2 antes de 10) vale na pasta ou no CBZ inteiro. Vire páginas com as teclas esquerda e direita ou a roda do mouse. Use Ctrl com a roda para ampliar uma página. Home/End vão ao início e ao fim. Espaço alterna a apresentação de quatro segundos por página. F11 alterna a tela cheia e Esc sai dela. Mostre miniaturas na barra inferior e escolha uma página, rolagem contínua, duas páginas ou leitura da direita para a esquerda em **Mais / Modo de leitura**.

Em Mais, espelhe horizontalmente, consulte EXIF de JPEG ou compare imagens. A esquerda fica fixa enquanto você navega à direita. O zoom é vinculado e a exportação mantém o original. Ative o progresso CBZ no modo de leitura. Abrir a primeira página restaura página, zoom, layout e direção. Desativar o histórico interrompe a gravação. Limpá-lo apaga também o progresso.

## Ver o comentário do arquivo

Abra um arquivo ZIP ou RAR e escolha **Mais / Ver comentário do arquivo** na barra de ferramentas. Você pode selecionar e copiar o texto. Em um ZIP, ZIP64 ou ZIPX comum que permita gravação, edite o texto e escolha **Salvar**. Para excluir o comentário, apague o texto e salve. O limite é de 65.535 bytes em UTF-8. ZIPs divididos, autoextraíveis, criptografados ou com índice em disco, pacotes assinados ou derivados e comentários de RAR são somente leitura.

## Análise de espaço

Escolha **Mais / Análise de espaço**. O mapa agrupa os tamanhos originais conhecidos por pasta imediata ou extensão. Selecione um bloco para localizar o maior arquivo do grupo ou uma linha para selecionar um arquivo. Exporte o relatório em JSON. A economia é baixa quando o tamanho compactado atinge 90% do original. O mesmo tamanho diferente de zero e o mesmo CRC32 declarado indicam possíveis duplicatas. São exibidos dois exemplos por grupo. Compare o conteúdo antes de excluir.

## Comparar arquivos

Em **Mais / Comparar arquivos**, escolha um arquivo compactado ou uma pasta de referência. O arquivo aberto é a versão atual. Caminhos relativos iguais são pareados por ordem de ocorrência. A comparação rápida detecta diferenças de tamanho ou de somas de verificação comparáveis. Somas iguais ou datas diferentes não confirmam o conteúdo. Use **Comparar conteúdo** e selecione um arquivo alterado para ver as diferenças de texto disponíveis. Escolha novos e alterados, o filtro atual ou os marcados. As marcas permanecem ao filtrar. Confira a quantidade antes de extrair, copiar para outra aba, atualizar a base, salvar um novo arquivo compactado ou exportar JSON. Só arquivos novos ou alterados são gravados.

## Painel duplo e navegação

Abra um arquivo compactado e escolha painel duplo ao lado de Lista e Grade ou pressione Ctrl+Shift+D. O padrão é um painel. À direita aparece o local de outra aba ou a pasta do arquivo. Em cada barra de endereço, abra um arquivo compactado, uma pasta local ou o local de uma aba. Navegue de forma independente por arquivos aninhados ou duas pastas do mesmo arquivo. Arraste o divisor para ajustar a largura. Uma janela estreita volta temporariamente a um painel. Na raiz do arquivo compactado externo, clique no botão de subir para abrir no mesmo painel a pasta local que contém o arquivo.

Ao voltar à pasta, a posição e a seleção válida são restauradas. Na lista ou grade digite um prefixo ou repita uma letra para percorrer resultados. Clique na contagem para rever a seleção ou clique com o botão direito no espaço vazio para limpá-la. Passe o ponteiro sobre nomes abreviados para vê-los por inteiro.

Ctrl+L edita o caminho ativo, Tab completa, Enter abre e Esc cancela. Use caminhos a partir da raiz do arquivo ou caminhos absolutos do sistema. Clique com o botão direito para copiar o caminho ou um nível acima. O painel ativo aparece destacado e o botão de pasta leva ao destino da transferência.

Clique com o botão direito para fixar uma guia na janela atual. Fechar outras guias ou as da direita mantém as fixadas. Ctrl+Shift+A busca guias e Enter abre o primeiro resultado.

Em um painel local, clique duas vezes em um item ou pressione Enter. Pastas e arquivos com extensões de compactação reconhecidas abrem no painel atual. Os demais arquivos abrem no aplicativo associado pelo sistema.

Use os botões de direção, arraste a seleção ou pressione F5. Confira o destino antes de confirmar. Os originais são mantidos. A cópia local para em conflitos de nomes e mantém os arquivos já copiados. A cópia direta dentro do mesmo arquivo compactado é desativada. A comparação inclui as subpastas dos dois locais atuais. Com duas pastas locais você pode filtrar e exportar o relatório.

Em **Mais**, abra a navegação e os favoritos. Alt+Esquerda e Alt+Direita percorrem pastas e pesquisas. Salve locais aninhados e renomeie ou remova favoritos no menu. Ctrl+Shift+T reabre uma aba. A restauração opcional ao iniciar requer o histórico. Senhas nunca são salvas.

Arraste os cabeçalhos ou as bordas para ajustar a ordem e a largura. O menu de contexto permite ocultar colunas ou restaurar o layout. Clique com o botão direito ou pressione Enter em um caminho somente leitura para copiá-lo ou abrir a pasta local disponível.

## Somas de verificação e listas

Escolha Somas de verificação na tela inicial para arquivos locais. Clique com o botão direito na seleção ou use Mais para todo o arquivo compactado. Escolha o algoritmo, copie uma soma ou salve a lista. A verificação começa na pasta da lista ou na raiz do arquivo compactado. Ao criar, você pode gerar uma lista SHA-256 com uma entrada por volume.

## Arquivos recentes e barra de status

Na lista de recentes, a estrela adiciona um favorito e o alfinete fixa o arquivo no topo. Os itens fixados vêm antes dos favoritos. Cada grupo mostra primeiro os arquivos abertos mais recentemente. Ative **Lembrar a última pasta** em **Configurações / Privacidade**. Se a pasta não existir mais, o arquivo será aberto na raiz. Arquivos aninhados não alteram a pasta salva do arquivo externo.

A barra de status mostra a quantidade e o tamanho dos itens selecionados, o número de itens na lista, o tamanho compactado como porcentagem do original, o tamanho compactado e o espaço livre no volume do arquivo externo na abertura. Passe o ponteiro sobre os valores para ver detalhes. Se faltar um tamanho ou o original for zero, a porcentagem será desconhecida.
