<a name="xdzip-extraction-preflight-metadata-phase"></a>

# Prévia da extração

[English](../../engineering/extraction-preflight.md) | [简体中文](../../zh-CN/engineering/extraction-preflight.md) | [繁體中文](../../zh-TW/engineering/extraction-preflight.md) | [日本語](../../ja-JP/engineering/extraction-preflight.md) | [한국어](../../ko-KR/engineering/extraction-preflight.md) | [Français](../../fr-FR/engineering/extraction-preflight.md) | [Deutsch](../../de-DE/engineering/extraction-preflight.md) | [Español](../../es-ES/engineering/extraction-preflight.md) | Português (Brasil) | [Русский](../../ru-RU/engineering/extraction-preflight.md)

Exclua extensões, substitua somente arquivos existentes ou adicione apenas novos. Remova níveis iniciais ou use uma única pasta. Caminhos vazios são ignorados. Ao agrupar, as pastas vazias são omitidas.

<a name="xdzip-implementation-and-boundaries"></a>

## Implementação e limites

A prévia e a extração usam as mesmas regras de extensão. A inclusão exige ao menos uma extensão válida e omite outros arquivos e pastas vazias. Mudar a predefinição revoga a permissão de alta compressão. O destino é verificado novamente ao iniciar. Pastas inteligentes não aceitam regras personalizadas.

`xdzip-extract-plan` depende apenas de interfaces de domínio e metadados, sem Qt, analisadores de formato ou dependências extras de terceiros. A entrada é um retrato de sessão, um conjunto de EntryIds físicos e cancelamento; a saída é apenas um relatório limitado, não caminhos utilizáveis para gravação nem um indicador de aprovação de segurança. `xdzip-runtime` mantém o retrato; o Qt o chama pela ponte da thread de trabalho.

Sem seleção, a prévia abrange todo o arquivo compactado. Você pode selecionar arquivos e pastas, inclusive as implícitas. O limite após a expansão é de 100.000 entradas.

A pré-verificação usa o serviço de comandos e eventos, com admissão limitada e cancelamento independente. O ambiente verifica a identidade da origem aberta antes e depois da inspeção. Para ZIP indexado em disco, carrega do índice os registros físicos selecionados e descendentes necessários. Alterar seleção, consulta ou sessão limpa o relatório. Os resultados são estimativas dos metadados registrados. A pré-verificação nunca decodifica conteúdo de membros, reserva caminhos de destino ou autoriza gravações.

<a name="xdzip-rules-performed"></a>

Em ZIPs grandes, o cálculo ocorre após aplicar as regras de saída. A identidade do destino e o espaço livre são verificados de novo antes da gravação. A decodificação e a saída têm limites de 64 GiB cada, com 32 GiB por arquivo. Todas as tentativas compartilham 65 GiB de leitura ZIP, mesmo com senhas incorretas. Os controles de caminhos, compressão, metadados, memória, cancelamento e integridade continuam ativos.
As exclusões usam IDs físicos da sessão e, como as regras personalizadas, valem apenas para esta tarefa. Confirme após atualizar. Mescle ou renomeie pastas e ignore ou renomeie itens protegidos. A comparação de conteúdo confere os dados temporários verificados em blocos, ignora arquivos idênticos e substitui os diferentes com segurança. A comparação de datas só substitui se a origem continuar mais recente após descontar 14 horas de margem de fuso horário. Datas desconhecidas são ignoradas.

## Regras executadas

- Nomes devem ser resolvidos como UTF-8, com no máximo 4 KiB, 64 componentes e 255 bytes por componente; nomes originais não são reparados nem reescritos.
- Rejeitar caminhos absolutos, componentes vazios, `.`, `..`, barras invertidas, dois-pontos, caracteres de controle e controle bidirecional e espaços ou pontos finais em componentes.
- Rejeitar nomes comuns de dispositivos Windows, inclusive com extensão e dígitos COM/LPT sobrescritos, aplicando de forma conservadora um subconjunto portátil multiplataforma.
- Informar avisos de metadados existentes e usar os indicadores de capacidade de conteúdo e senha do registro. Um registro criptografado pode informar requisito de senha suportado ou criptografia não suportada. Um registro com tamanho conhecido e conteúdo não suportado também informa problema de método. A pré-verificação usa metadados e capacidades projetados pelo leitor; não descriptografa, autentica nem decodifica o conteúdo.
- Verificar nomes exatamente duplicados, colisões por comparação Unicode em minúsculas, aliases de diretórios pais com diferenças de maiúsculas e conflitos arquivo/diretório nas duas ordens de inserção. Um diretório pai implícito pode ser complementado por um explícito do mesmo nome; registros explícitos duplicados de diretório continuam em conflito.
- Informar tamanhos declarados por arquivo acima de 8 GiB, totais acima de 20 GiB e estouro de inteiro. Para registros ZIP, taxa de compressão declarada acima de 1000:1 solicita revisão. Tamanhos de diretórios não contam como bytes de saída.

Comparação Unicode em minúsculas não é conversão completa de caixa nem equivalência NFC/NFD do sistema de arquivos. Qualquer componente não ASCII acrescenta um aviso de que equivalências e colisões ainda precisam ser verificadas no sistema de arquivos de destino. Mesmo um relatório sem achados não autoriza saída.

<a name="xdzip-resources-and-failures"></a>

## Recursos e falhas

Verificar no máximo 100.000 registros do retrato; nomes selecionados ou expandidos totalizam no máximo 4 MiB. Chaves de comparação e grafias originais no índice de colisões totalizam no máximo 8 MiB, sem sobrecarga do contêiner. A profundidade de percurso é limitada e o cancelamento é verificado em cada registro externo. Relatórios contam todos os achados, mas no máximo 64 problemas representativos atravessam a ponte, com apenas IDs físicos e motivos estáveis, sem texto arbitrário de erro do arquivo compactado.

Seleção expirada, IDs externos, limites do índice ou cancelamento retornam erros, não relatórios parcialmente bem-sucedidos. Totais com estouro exibem “Indisponível” em vez de serem truncados para zero. Achados básicos são apenas informados; não sobrescrevem, renomeiam, ignoram ou pulam automaticamente.

Tamanhos descompactados desconhecidos informam o motivo estável `unknown_size`. `declared_bytes=None` significa total desconhecido e é diferente de `Some(0)` para arquivo vazio conhecido. Valores desconhecidos não inventam achados de tamanho total ou método desconhecido; estouro real ainda produz achado de limite total. Tarefas de saída rejeitam separadamente registros de tamanho desconhecido antes de decodificar, preparar ou interagir com senha.

<a name="xdzip-desktop-entry-point"></a>

## Entrada de desktop

[Prévia da extração](../user-guide/extract.md)  Escolha o destino e as regras. **Visualizar** mostra caminhos, conflitos e entradas ignoradas ou bloqueadas sem criar arquivos ou pastas.

<a name="xdzip-boundary-with-actual-extraction"></a>

## Limite com a extração real

A estimativa inclui substituições completas e exclui a sobrecarga do sistema de arquivos. Valores indisponíveis aparecem como desconhecidos. A extração verifica novamente a origem, o destino e os conflitos. Alterações e decisões podem mudar os caminhos finais. Regras personalizadas não restauram links. [extração segura real](zip-safe-extraction.md)

<a name="xdzip-window-and-result-presentation"></a>

## Janela e apresentação dos resultados

A pré-verificação usa uma janela de operação compartilhada de 491 pixels lógicos de largura, corpo adaptável ao conteúdo, altura máxima da área cliente de 600, lista longa de problemas rolável e rodapé fixo acessível. Os limites de autorização das fases de dados e metadados não mudam. Consulte os [parâmetros de pré-verificação](../../../specs/visual/preflight-reference.json) para parâmetros e fonte de design.

A posição da explicação foi revisada em 2026-10-15: mover “Este relatório verifica apenas metadados…” para o fim do corpo rolável com texto explicativo de 12 pontos. O rodapé não contém mais a explicação; mantém somente a ação Voltar e tem a mesma altura de um rodapé compartilhado apenas de ações no mesmo tamanho de fonte, independentemente do comprimento do relatório.
