# Verificar arquivos compactados e gerenciar tarefas

[English](../../user-guide/checks-and-tasks.md) | [简体中文](../../zh-CN/user-guide/checks-and-tasks.md) | [繁體中文](../../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../../ko-KR/user-guide/checks-and-tasks.md) | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../../de-DE/user-guide/checks-and-tasks.md) | [Español](../../es-ES/user-guide/checks-and-tasks.md) | Português (Brasil) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

<a name="xdzip-test-an-archive"></a>

## Verificar um arquivo compactado

1. Abra o arquivo compactado e selecione **Verificar** na barra de ferramentas.
2. Digite a senha se ela for solicitada e aguarde o resultado. A tarefa verifica o conteúdo compatível sem gravar arquivos extraídos.
3. Em caso de falha, veja o motivo e a entrada afetada, se for exibida. Alguns formatos fornecem somas de verificação ou autenticação. Outros verificam a estrutura e se os dados podem ser lidos. Um resultado bem-sucedido cobre apenas as verificações previstas pelo formato. [Verificação de integridade](../engineering/archive-checking.md)

Você pode verificar todo o ZIP com índice em disco e extrair arquivos comuns selecionados dentro dos limites da tarefa. A edição continua indisponível. [limites de arquivos grandes](../engineering/large-index.md) e [formatos compatíveis](../../../README.pt-BR.md#xdzip-format-support).

Abra o instalador pelo seletor de arquivos ou pela linha de comando. Navegar, verificar e extrair arquivos comuns de instaladores NSIS 3 Unicode compatíveis. O XDZip verifica o CRC do instalador, se houver, sem executá-lo. Se aparecer apenas [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx), somente o cabeçalho foi reconhecido e não é possível extrair os arquivos.

<a name="xdzip-progress-cancellation-and-results"></a>

## Progresso, cancelamento e resultados

Abra o menu de tarefas para voltar a uma tarefa em andamento ou ver resultados. Fechar a aba de um arquivo compactado não cancela a tarefa em segundo plano. Pode ser necessário digitar uma senha ou resolver um conflito para que a operação continue.

Selecione **Cancelar** na janela da tarefa para solicitar a interrupção e aguarde o estado final. Arquivos já gravados em definitivo podem permanecer no destino. Expanda os detalhes para distinguir itens concluídos, ignorados e não concluídos. Use as quantidades e os motivos exibidos para decidir o que tentar novamente. Apagar o histórico de tarefas concluídas remove as entradas do histórico e mantém os arquivos no disco. [Janela de tarefas](../ux/task-windows.md)

Abra uma tarefa em espera no menu de tarefas para ver a posição e o motivo da espera. Você pode movê-la para cima ou para baixo ou cancelá-la antes do início. A pausa ocorre no próximo ponto seguro. As outras tarefas aguardam a retomada ou o cancelamento. O tempo restante aparece quando o total é conhecido e há progresso suficiente.

## Repetir uma extração

Após uma falha ou cancelamento, mantenha o arquivo aberto. No resultado, escolha **Tentar de novo** ou primeiro **Alterar pasta**. Só os itens pendentes são processados. Os arquivos salvos permanecem no local anterior e os ignorados continuam excluídos. Em lotes, somente os arquivos compactados com falha são processados de novo.
