# Extrair todos os arquivos ou apenas a seleção

[English](../../user-guide/extract.md) | [简体中文](../../zh-CN/user-guide/extract.md) | [繁體中文](../../zh-TW/user-guide/extract.md) | [日本語](../../ja-JP/user-guide/extract.md) | [한국어](../../ko-KR/user-guide/extract.md) | [Français](../../fr-FR/user-guide/extract.md) | [Deutsch](../../de-DE/user-guide/extract.md) | [Español](../../es-ES/user-guide/extract.md) | Português (Brasil) | [Русский](../../ru-RU/user-guide/extract.md)

<a name="xdzip-from-the-archive-window"></a>

## Pela janela do arquivo compactado

1. Abra o arquivo compactado. O botão principal da barra de ferramentas extrai os itens selecionados ou o arquivo inteiro se não houver seleção. Use a seta ao lado do botão para escolher **Extrair tudo** ou **Extrair seleção**.
2. Confirme os itens e escolha um destino em que você possa gravar. Se a opção estiver disponível, você pode criar uma pasta com o nome do arquivo compactado.
3. Decida como resolver conflitos. **Perguntar o que fazer** pausa a extração para você decidir. **Ignorar arquivos existentes** preserva o arquivo existente. **Renomear e manter as duas versões** salva o novo arquivo separadamente. **Sobrescrever arquivos existentes** substitui um arquivo existente quando permitido, após a verificação.
4. Inicie a extração e confira o resultado. Em caso de falha ou cancelamento, os arquivos extraídos antes da interrupção podem permanecer no destino. Consulte os detalhes para saber o que falta antes de tentar novamente. [Verificações, tarefas e resultados](checks-and-tasks.md)

Na janela de extração, use Gerenciar para salvar, atualizar ou excluir até 24 predefinições. Inclua ou exclua extensões e confira a prévia após cada troca. Caminhos, senhas e autorizações de capacidade não são salvos. Abrir a pasta, localizar o arquivo, tocar um som ou fechar a aba de origem sem alterações exige uma saída bem-sucedida sem arquivos ignorados. As ações ocorrem uma vez por lote.

Sem seleção, a prévia abrange todo o arquivo compactado. Você pode selecionar arquivos e pastas, inclusive as implícitas. O limite após a expansão é de 100.000 entradas. Escolha o destino e as regras. **Visualizar** mostra caminhos, conflitos e entradas ignoradas ou bloqueadas sem criar arquivos ou pastas.

Exclua extensões, substitua somente arquivos existentes ou adicione apenas novos. Remova níveis iniciais ou use uma única pasta. Caminhos vazios são ignorados. Ao agrupar, as pastas vazias são omitidas. A estimativa inclui substituições completas e exclui a sobrecarga do sistema de arquivos. Valores indisponíveis aparecem como desconhecidos. A extração verifica novamente a origem, o destino e os conflitos. Alterações e decisões podem mudar os caminhos finais. Regras personalizadas não restauram links. [Verificação prévia e limites da extração](../engineering/extraction-preflight.md)

Arquivos ZIP grandes com índice em disco permitem extrair arquivos comuns selecionados dentro dos limites da tarefa. Se o arquivo compactado inteiro passar do limite, selecione um grupo menor. Se a origem mudar ou for trocada, abra-a novamente e refaça a seleção. [Limites de arquivos grandes](../engineering/large-index.md)

<a name="xdzip-from-the-file-manager"></a>

Na janela de extração, escolha **Visualizar** ou inicie a extração. ZIP e ZIP64 sem links na seleção exigem confirmação acima de 8 GiB por arquivo ou 20 GiB por tarefa. Confira o maior arquivo, o total e o espaço livre. Reserve espaço até para arquivos que podem ser ignorados. Se o espaço for insuficiente ou desconhecido, escolha outro destino. Volte para cancelar.

A confirmação vale uma vez, até 32 GiB por arquivo e 64 GiB por tarefa. Para tentar de novo, reabra a janela. Outros formatos, extração rápida, CLI, abertura temporária, verificação e conversão mantêm os limites habituais.
Escolha uma pasta comum ou recente. Selecione uma pasta recente para removê-la do histórico. O modo privado não lê nem registra destinos recentes. Na prévia, filtre por resultado, exclua ou restaure arquivos e ajuste as regras de gravação e conflito. A prévia em lotes mostra apenas totais. Nos detalhes, pesquise por causa ou caminho, localize arquivos salvos ou copie erros. Os filtros não afetam o escopo da nova tentativa.

## Pelo gerenciador de arquivos

No Windows 11, use **Mostrar mais opções** para abrir o menu clássico. A edição da Microsoft Store também pode mostrar ações no menu moderno. No Ubuntu, use a extensão do Nautilus. No macOS, ative a extensão do Finder nos ajustes do sistema ou use o serviço registrado no Finder. Se o menu não estiver disponível, abra o arquivo compactado no xdzip e faça a extração pela janela do aplicativo.

No menu do gerenciador, você pode extrair na pasta atual de cada arquivo compactado, criar uma pasta separada para cada um, definir a pasta automaticamente ou escolher o destino. O modo automático só dispensa uma pasta externa se o resultado validado já contiver exatamente uma pasta no nível superior. O processamento em lote exibe o resultado de cada arquivo compactado e continua se houver uma falha individual. Cancelar impede os próximos itens e solicita a interrupção do trabalho em andamento. [Ações e configurações do gerenciador de arquivos](../engineering/shell-actions.md)
