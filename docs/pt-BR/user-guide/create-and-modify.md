# Criar e modificar arquivos compactados

[English](../../user-guide/create-and-modify.md) | [简体中文](../../zh-CN/user-guide/create-and-modify.md) | [繁體中文](../../zh-TW/user-guide/create-and-modify.md) | [日本語](../../ja-JP/user-guide/create-and-modify.md) | [한국어](../../ko-KR/user-guide/create-and-modify.md) | [Français](../../fr-FR/user-guide/create-and-modify.md) | [Deutsch](../../de-DE/user-guide/create-and-modify.md) | [Español](../../es-ES/user-guide/create-and-modify.md) | Português (Brasil) | [Русский](../../ru-RU/user-guide/create-and-modify.md)

<a name="xdzip-create-an-archive"></a>

## Copiar arquivos e pastas entre arquivos compactados

Abra os dois arquivos na mesma instância do XDZip. Copie a seleção, mude de aba ou janela e cole na pasta de destino. Também é possível arrastá-la para outra aba ou para a lista, uma pasta ou a árvore de outra janela. Confira o destino e os conflitos e clique em **Copiar**. Pastas com o mesmo nome são mescladas. Para arquivos, escolha perguntar, ignorar, renomear ou substituir. A origem é preservada. Digite a senha quando solicitado.

## Criar um arquivo compactado

1. Abra a janela de criação na tela inicial ou com **Novo**. Adicione arquivos ou pastas e confira a lista de entrada.
2. Defina o nome e o destino. Escolha o formato e uma de suas opções de compactação. ZIP é uma opção comum para compartilhar arquivos. Consulte a [tabela de formatos](../../../README.pt-BR.md#xdzip-format-support) para ver as opções de criação. Um fluxo de arquivo único, como GZIP, aceita um arquivo comum.
3. ZIP e 7z permitem criptografia e volumes divididos quando as opções escolhidas oferecem esses recursos. Selecione ISO para criar uma imagem de disco de dados ou use o perfil SFX do Windows x64 para criar um ZIP autoextraível. Inicie a operação e confira no resultado quais arquivos foram salvos. [Senhas e volumes](passwords-and-volumes.md)
4. Se precisar cancelar ou tentar novamente, confira o resultado primeiro. O arquivo compactado é gravado em local temporário antes de publicar o resultado concluído.

<a name="xdzip-add-replace-or-move-files"></a>

## Converter ou salvar a seleção

Em **Mais**, escolha **Converter arquivo** ou converta juntos os arquivos compactados da janela. Para parte do conteúdo, selecione arquivos ou pastas e escolha **Salvar seleção como arquivo compactado** no menu de contexto. Defina destino, formato e compactação. Configure novamente a senha e os volumes se necessário. Os originais e as pastas vazias são mantidos. Comentários, permissões e precisão das datas podem ser perdidos.

## Perfis e exclusões

Nas opções de compactação, escolha **Gerenciar**, digite um nome e salve. Depois de reiniciar, você pode selecionar o perfil, atualizá-lo pelo nome ou excluí-lo. Ele guarda formato, nível, tamanho do volume, opções de criptografia, compactação sólida, regra de nome e exclusões. Digite o nome ou use o primeiro item com ou sem data. Informe a senha a cada uso. Senhas, caminhos de entrada, destinos e nomes reais de saída não são salvos.

Separe as regras com ponto e vírgula, por exemplo `*.tmp; cache/; **/build/*.o`. Confira o conteúdo no arquivo criado.

A **prévia** mostra itens incluídos, exclusões, regras e nomes potencialmente sensíveis. Só os nomes são verificados localmente. Exclua para repetir a análise ou restaure pela lista de exclusões. Confira novamente após alterações. Além das regras manuais, você pode usar arquivos `.gitignore` aninhados ou indicar um arquivo de regras em cada raiz.

A compactação separada gera uma saída por origem. `{name}`, `{dir}`, `{date}`, `{time}` e `{n:03}` indicam nome, pasta pai, data, hora e número de três dígitos. Salve o modelo na predefinição e use números para evitar duplicatas. O cancelamento mantém os resultados concluídos e a nova tentativa os ignora. Para ZIP e 7z, a estimativa usa o tamanho sem compactação. Uma nova divisão usa o fluxo existente.

Confira os arquivos, o destino, o formato e o nível. Abra as opções avançadas para configurar volumes, nomes, exclusões e criptografia. Selecione uma predefinição e digite outro nome para renomear ou copiar. É possível reordenar e definir um padrão. Excluir o padrão restaura a predefinição integrada.

Pesquise caminhos ou abra uma pasta na prévia. Marque vários itens para excluí-los ou restaurá-los na lista de exclusões manuais. Altere a regra para restaurar os itens excluídos por ela. Ao compactar separadamente, identifique as origens pelo nome de saída. O resultado mostra os tamanhos, a diferença, a taxa e o tempo.

## Adicionar, substituir ou mover arquivos

Abra um ZIP/ZIPX, 7z, LHA/LZH, TAR ou TAR compactado compatível e acesse a pasta de destino dentro dele. Arraste arquivos ou pastas locais para a lista ou a grade, depois confira e confirme a inclusão. Um caminho idêntico interrompe a adição e preserva o arquivo compactado original. Para mover uma entrada, arraste-a para outra pasta do mesmo arquivo compactado e confirme. Arrastar para fora da janela exporta uma cópia. [Como arrastar e soltar em cada plataforma](../engineering/archive-transfers.md)

Antes de adicionar, confira os caminhos de origem na lista de conflitos de nomes. Ela mostra nomes em uso no destino, nomes repetidos na seleção e caminhos ocupados por pastas. Remova os itens em conflito ou renomeie-os no disco e selecione-os novamente. Quando a origem voltar a ficar disponível, clique em “Verificar de novo”. Se o formato permitir, nomes que diferem apenas em maiúsculas ou na representação Unicode podem coexistir.

A criação e a inclusão ignoram arquivos `.DS_Store` e pastas `__MACOSX` e `_MACOSX`. As opções de modificação dependem do formato, do conteúdo e da origem. O fluxo normal de modificação não aceita arquivos criptografados, divididos ou indexados em disco. Quando não for possível editar, extraia o conteúdo em uma nova pasta e crie outro arquivo compactado. [Regras de modificação e arraste](../engineering/archive-transfers.md)

Abra um conjunto numerado ZIP ou 7z completo e escolha **Gerenciar volumes** em **Mais**. Adicione arquivos à raiz e, se desejar, substitua os de mesmo nome. Para excluir itens, selecione-os antes de abrir a janela. Confira a ação e o novo nome e escolha **Salvar cópia**. Conjuntos numerados compatíveis podem ser editados em uma nova cópia mantendo os originais somente leitura.

<a name="xdzip-rename-or-delete-entries"></a>

## Renomear ou excluir entradas

Em uma pasta comum de um arquivo compactado editável, clique com o botão direito em um arquivo ou pasta na lista ou grade. Se o item já estiver selecionado, a seleção atual será mantida. Caso contrário, apenas o item clicado será selecionado.

- Clique com o botão direito em um espaço vazio para criar uma pasta ou um arquivo de texto vazio. Selecione vários itens para visualizar substituições simples ou por expressão regular, prefixos e sufixos, numeração na ordem exibida ou conversão entre maiúsculas e minúsculas. Renomear uma pasta atualiza todos os caminhos nela.
- **Excluir** aceita um ou mais itens selecionados. Confira o nome ou a quantidade antes de confirmar. Ao excluir uma pasta, todo o conteúdo dela também é excluído. Se você excluir todos os itens da raiz, o arquivo compactado continuará disponível, vazio. Use uma extensão TAR composta, como `.tar.xz`, se o arquivo vazio for interpretado como fluxo compactado independente.

Você pode renomear, excluir, copiar ou salvar os resultados selecionados com outro nome. [Regras de alteração de arquivos compactados](../engineering/archive-transfers.md)

## Gerenciar arquivos

Em **Mais**, abra **Gerenciar arquivos**. Inverta a seleção ou use `*.txt`, `type:dir` ou `ext:jpg,png` na lista ou nos resultados. Desfaça e refaça com Ctrl+Z e Ctrl+Y (Command+Z e Shift+Command+Z no macOS).

Verifique duplicatas pelo conteúdo e mantenha ao menos uma cópia por grupo conforme o caminho ou a data. A sincronização da pasta local mantém itens exclusivos do arquivo compactado. Confirme separadamente a exclusão no espelhamento. As alterações exigem reconstrução completa.

Até 10 etapas ficam na memória da aba. Não é possível desfazer se as versões juntas excederem 128 MiB, após alterações externas ou limpeza do histórico. Novas edições descartam a opção de refazer. Só são removidos caches verificados e inativos com mais de 7 dias.

Antes de excluir, use **Salvar cópia** para guardar a seleção em um novo arquivo compactado e manter o original. Também é possível exportar uma cópia antes de salvar texto ou aplicar alterações externas. Confira as condições para desfazer na confirmação. O espelhamento mostra as quantidades de exclusões, substituições e adições. Confira as quantidades de tarefas e registros antes de apagar. Feche o menu para cancelar.

A barra de status da aba mostra brevemente o resultado e permite desfazer se houver registro válido. Após uma alteração externa, resolva edições pendentes antes de recarregar ou adie a ação. Se a criação, extração ou renomeação falhar e a seleção continuar válida, escolha **Revisar ajustes**. Digite a senha novamente e confira o destino. Se a extração foi parcial, tente novamente apenas os itens pendentes nos resultados.
