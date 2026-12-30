<a name="xdzip-archive-passwords-and-encrypted-directory-opening"></a>

# Senhas de arquivos compactados e abertura de diretórios criptografados

[English](../../engineering/password-extraction.md) | [简体中文](../../zh-CN/engineering/password-extraction.md) | [繁體中文](../../zh-TW/engineering/password-extraction.md) | [日本語](../../ja-JP/engineering/password-extraction.md) | [한국어](../../ko-KR/engineering/password-extraction.md) | [Français](../../fr-FR/engineering/password-extraction.md) | [Deutsch](../../de-DE/engineering/password-extraction.md) | [Español](../../es-ES/engineering/password-extraction.md) | Português (Brasil) | [Русский](../../ru-RU/engineering/password-extraction.md)

Este contrato complementa a [extração segura](zip-safe-extraction.md) e define senhas, autenticação e interação de tarefas. A lógica de formato e segurança de arquivos continua independente do Qt; a janela de senha envia apenas a intenção do usuário. Veja o [issue #11](https://github.com/xiaodaozhi/xdzip/issues/11) para o progresso real e a verificação das plataformas. Relatórios de execução não pertencem aqui.

<a name="xdzip-capability-and-format-boundaries"></a>

## Capacidades e limites de formato

A leitura de ZIP e ZIP64 aceita ZipCrypto tradicional e WinZip AES-128/192/256 (AE-1 e AE-2) com Store, Deflate, Deflate64, Shrink, Reduce, Implode, DCL Implode, PPMd, BZip2, LZMA e XZ. Entradas em claro, criptografadas e mistas podem ser selecionadas; arquivos vazios também devem verificar autenticação. Arquivos podem ter senhas diferentes. Volumes divididos suportados usam [entrada lógica unificada](archive-opening.md) com as mesmas regras de senha e autenticação. Nomes, estrutura de diretórios e metadados ZIP comuns permanecem visíveis; a função de senha não os criptografa nem autentica.

ALZ aceita ZipCrypto com Store, Deflate bruto e BZip2 modificado pelo ALZ. EGG aceita Store, Deflate bruto, BZip2 e LZMA com um ou vários blocos em um volume não sólido, inclusive com ZipCrypto ou AES-128/256, LEA-128/256. ARJ aceita XOR clássico, GOST-40 e os dois perfis de senha GOST-256 com Store e os métodos de 1 a 4. ZipCrypto e a criptografia ARJ verificam o CRC-32 de todo o texto em claro. WinZip e EGG AES também verificam o código de autenticação do conteúdo criptografado.

Se uma entrada selecionada usar criptografia não compatível, o planejamento da extração retorna `unsupported_encryption` antes de solicitar uma senha ou gravar arquivos.

Campos AES seguem a [especificação WinZip](https://www.winzip.com/en/support/aes-encryption/): método marcador 99, indicador de criptografia ativo e um único extra AES com fornecedor AE, versão conhecida, força de 128/192/256 bits e método real suportado. Atualmente apenas sete bytes de dados definidos são aceitos; extensões desconhecidas continuam rejeitadas. AE-1 também verifica CRC do conteúdo decodificado; o CRC armazenado de AE-2 deve ser zero. Declarações do diretório central, cabeçalhos locais e descritor são verificadas independentemente; códigos de autenticação não substituem validação estrutural.

O adaptador compara primeiro identidade do registro físico, nome bruto, tipo, tamanho, método, indicador de criptografia e marcador de suporte a senha do instantâneo congelado. Depois registra indicadores completos e perfil AES para a tarefa e verifica consistência de cabeçalhos locais, diretório central, descritores e intervalos de conteúdo. O instantâneo inicial não mantém todos os indicadores nem o perfil. Mudanças da fonte continuam sujeitas à detecção por identidade/versão de melhor esforço, não a instantâneo atômico do conteúdo. Sentinelas de tamanho ZIP64 em cabeçalhos locais ou centrais determinam a largura do descritor. O projeto implementa independentemente o contêiner ZIP e a camada AES com [primitivas criptográficas admitidas](../engineering/dependencies.md), sem chamar a função de extração de uma biblioteca de formato.

O decifrador lê apenas o intervalo verificado de texto cifrado de uma entrada e não recebe caminho de saída. Store ou Deflate bruto compartilhado verifica consumo exato de bytes compactados, tamanho decodificado e CRC AE-1. Após consumir todo o texto cifrado, verifica-se o código HMAC; somente sucesso completo retorna sucesso. Arquivos vazios também completam autenticação. Texto cifrado e dados decodificados usam buffers limitados sem acumular arquivos inteiros em memória; não se constrói uma visão privada do arquivo compactado para biblioteca ZIP de terceiros.

<a name="xdzip-7z-rar-and-encrypted-directories"></a>

## 7z, RAR e diretórios criptografados

7z e RAR mantêm o mesmo coletor de decodificação do host, saída segura, cotas reais e classificação de erros. Veja o [contrato do backend isolado](native-codecs.md) e o [contrato de implementação independente](independent-rust-codecs.md) para rotas atuais e limites de candidatos próprios. Quando 7z AES-CBC não tem verificador de senha independente, falhas de decodificação/análise de metadados criptografados reconhecidos ou de tamanho/término/CRC de conteúdo criptografado usam `password_or_integrity`, indicando senha incorreta ou dados criptografados corrompidos sem fingir que se sabe `wrong_password`. Falhas de verificação de cabeçalho externo em claro continuam sendo corrupção de contêiner. E/S e alterações de fonte, limites de recursos, cancelamento, recursos sem suporte e falhas de saída não são reclassificados como erros de senha. RAR mantém limites históricos e atuais; combinações de formatos antigos/atuais, cabeçalhos criptografados, arquivos sólidos e volumes divididos são admitidas separadamente.

Nomes ou diretórios criptografados exigem um segredo antes da varredura de metadados. OpenWithPassword é o único comando de abertura que o transporta; contêineres de senha são limitados antes de entrar na fila e zerados ao liberar, e eventos não contêm segredos. Nenhum índice parcial navegável é publicado antes de uma varredura completa bem-sucedida. Após sucesso, a sessão mantém um contêiner que é zerado; tarefas admitidas podem clonar cópia privada para continuar após fechar a página. Cópias não entram em instantâneos, logs ou configurações. Quando decodificadores da tarefa reabrem, usam a mesma senha; senhas de entradas posteriores continuam usando respostas separadas do controle de solicitação.

A criação 7z suporta senha de conteúdo e criptografia de nomes juntas. Criptografia de nomes exige senha de criação não vazia e está disponível apenas para 7z. ZIP mantém criptografia somente de conteúdo; TAR/TAR.GZ rejeitam argumentos de criptografia. Arquivos 7z criptografados e todos os RAR rejeitam modificação.

<a name="xdzip-secret-and-control-protocol"></a>

## Protocolo de segredos e controle

`extraction::Password` é separado das senhas de criação. A extração aceita UTF-8 como digitado, até 1.024 bytes, incluindo valores vazios, espaços e caracteres de controle. Não é aparado nem sujeito à regra de criação de 1–128 bytes. A interface textual atual não consegue expressar senhas brutas não UTF-8. A capacidade de alocação de entrada também é limitada. Contêineres de propriedade Rust sempre ocultam saída Debug e são zerados em rejeição, substituição, cancelamento ou saída do escopo.

`Client::respond_password(task, prompt, Password)` transmite segredos por um espaço de controle independente, fora da fila comum de comandos. Cada solicitação usa ID local à tarefa e de uso único, distinguindo conflitos de nome e senhas. Rejeitar IDs antigos, respostas de tipo incorreto, duplicadas e respostas após estado terminal ou cancelamento. Instantâneos contêm apenas `PasswordPrompt { id, name, retry }` e `waiting_password`, sem senhas ou resumos. Limites de bytes da caixa GUI continuam incluindo nomes das solicitações.

A primeira necessidade de senha faz a tarefa esperar uma resposta explícita. Senha usada com sucesso na tarefa pode ser reutilizada em entradas criptografadas posteriores. Divergência do verificador ou `password_or_integrity` explícito limpa o cache antigo e solicita novamente, até dez falhas por entrada física. No limite, manter a categoria real do erro terminal; uma falha incerta não pode ser forçada a `wrong_password`. Abrir diretório 7z criptografado também reutiliza a janela e identidade da solicitação de abertura; o usuário pode cancelar essa abertura. Quando um formato tem autenticador independente, divergência do autenticador continua sendo falha de integridade e interrompe, sem nova tentativa de senha. Um verificador de dois bytes não exclui toda senha errada; a autenticação final continua necessária.

Cancelamento e saída não dependem de capacidade da fila comum; despertam esperas de senha e limpam segredos não consumidos. No mecanismo de execução, senhas de conteúdo duram apenas a tarefa; senhas de diretórios criptografados limitam-se à sessão aberta e suas tarefas admitidas. Nenhuma entra em configurações, eventos, logs, linhas de comando, registros de recuperação ou capturas de teste. Limpar entrada Qt e buffers de transporte controlados ao enviar, fechar, cancelar, mudar solicitação e sair. Qt, métodos de entrada do sistema e componentes internos de dependências não garantem apagar todas as cópias históricas; zerar o contêiner Rust não garante isso para todo o processo.

<a name="xdzip-output-retries-and-links"></a>

## Saída, novas tentativas e links

Os limites abaixo são os padrões. Consulte a [exceção de uso único para ZIP](extraction-preflight.md).

Cada tentativa de arquivo comum usa um novo arquivo privado de preparação. Senha errada, falha de autenticação, erro de fluxo e cancelamento encerram essa vida útil e tentam excluir o arquivo após verificar identidade. Se a exclusão falhar, a limpeza final do espaço de trabalho informa aviso e mantém materiais de recuperação; exclusão imediata não pode ser prometida. Publicar ou substituir pela política existente apenas após verificação completa, sincronização, nova verificação da fonte e permissão de confirmação. Preparação não autenticada nunca é publicada como destino. Destinos existentes permanecem inalterados em falha de autenticação. Contagens reais decodificadas/gravadas das tentativas permanecem e estão sujeitas a 8 GiB por arquivo, 20 GiB por tarefa e limites de leitura da fonte; tentativas não reiniciam orçamentos.

Tarefas ZIP têm orçamento de 64 MiB de leituras reais de metadados durante a criação de decodificadores e depois passam a orçamento compartilhado de 20 GiB de leitura de entrada. Cabeçalhos locais, descritores, texto cifrado e cada tentativa de senha consomem a mesma contagem. Leituras de entrada diferem do comprimento do arquivo de origem e da saída salva; interromper ao exceder, sem reiniciar nas tentativas.

Uma tarefa pode já ter confirmado arquivos verificados anteriores antes de outro falhar; não se promete reversão de todo o arquivo compactado. Ignorar conflito pode dispensar a leitura do arquivo e não pode ser contado como autenticado. Itens confirmados, avisos de limpeza e contagens incertas após cancelamento seguem o contrato de extração segura.

Ao selecionar links simbólicos criptografados, autenticar e verificar todos os conteúdos dos links selecionados e seu grafo de dependências durante Preparing, antes de obter autorização de saída ou criar diretórios derivados. Publicar primeiro arquivos comuns e links por último. Regras de caminho, 4.096 bytes por link/4 MiB no total, 64 seguimentos, dependências fechadas, proibição de link como pai de escrita e rejeição de folhas ocupadas não são relaxadas. POSIX restaura somente bits seguros de execução admitidos; links ZIP no Windows e links TAR continuam sem suporte.

<a name="xdzip-interface-and-verification"></a>

## Interface e verificação

Veja [interação de senha](../ux/password-extraction.md) para janela e referências de alta fidelidade. A janela modal da aplicação aparece automaticamente quando tarefas esperam e pode ser reaberta na janela de tarefas. Respostas com erro usam novos tokens e limpam a entrada antiga; respostas aceitas impedem envio duplicado. Fechar pelo sistema ou Cancelar cancela a tarefa atual. Escape mantém a regra compartilhada: primeiro sair do foco do controle, depois fechar a janela.

Campos de senha de criação e extração expõem nomes de acessibilidade por rótulos explícitos independentes da entrada. Qt 6.8.2 suprime nomes anexados no estado de senha; por isso o aplicativo instala interface de acessibilidade dedicada para esses dois campos, substituindo apenas nomes e mantendo estado, texto/valor e ações Qt. Indicadores de senha e mascaramento não mudam. A interface herda uma classe privada Qt Quick e exige versões correspondentes de compilação e execução Qt Quick. Ao atualizar ou substituir a biblioteca, reconstruir e verificar interfaces, sigilo de senha e compatibilidade das três plataformas. Verificações automatizadas de interface e aceitação manual por leitor de tela do sistema são registradas separadamente.

A aceitação cobre campos AES brutos/CRC/descritores/ZIP64, registros físicos com nomes duplicados, senhas corretas e incorretas, corrupção de autenticação, arquivos mistos, senhas diferentes, senhas vazias/caracteres de controle, recursos acumulados de tentativas, filas cheias, despertar em cancelamento/saída, mudanças de fonte, proteção de destinos antigos, links e permissões de execução e verificações independentes bidirecionais de bytes com 7-Zip. Verificações de interface cobrem separadamente fluxo real do controlador, ações de acessibilidade, layouts bilíngues com vários tamanhos, temas claro/escuro, DPR e janelas nativas. Automação não é aceitação manual por leitor de tela do sistema.

Para RAR sem verificador de senha confiável, falhas de integridade ao decodificar cabeçalho ou conteúdo criptografado também usam `password_or_integrity`. Um verificador confiável já correspondido, verificações de cabeçalho em claro e falhas não relacionadas à senha mantêm categorias próprias. Veja a [base de implementação RAR](rar-format-sources.md) para senhas históricas por entrada e projeção de caracteres por plataforma. Tamanhos desconhecidos são rejeitados antes da decodificação ou solicitação de senha; não solicitar segredos para entradas sem saída possível.

Registros RAR criptografados antigos não têm verificador que diferencie com segurança senha errada de conteúdo corrompido; solicitar senha separadamente antes de decodificar cada entrada criptografada. Não aplicar diretamente a senha anterior a uma entrada posterior que possa usar outro segredo. RAR5 e outros formatos suportados continuam reutilizando localmente na tarefa. CRC ou cabeçalho RAR antigo danificado continua sendo falha de integridade, não senha errada confirmada.

AES Crypt v0–3 exige a credencial de abertura mesmo sem criptografar nomes. A autenticação completa do texto cifrado admite metadados de tamanho exato antes de publicar qualquer linha. Verificação, prévia e exportação mantêm essa credencial de sessão no espaço existente, sem nova solicitação por entrada. Ambiguidade do verificador v0, verificação da chave envolvida v1–3 e campos antigos de comprimento/extensão não autenticados seguem o [contrato AES Crypt](aescrypt-envelopes.md).

## Alterar senha

Em Mais, gerencie senhas de ZIP e 7z editáveis de volume único com dados. O conteúdo verificado passa por um espaço privado. Após a compactação, caminhos, tamanhos, resumos e proteção dos nomes são verificados antes da substituição atômica. Cancelar ou falhar preserva o original. Remover a proteção ou exibir nomes 7z requer confirmação. Os arquivos serão compactados novamente e verificados antes da substituição. Comentários e atributos extras podem ser perdidos. Não é possível desfazer.

Somente por escolha explícita e após verificação, a senha vai para o Gerenciador de Credenciais do Windows, Chaves do macOS ou Secret Service do Linux (requer /usr/bin/secret-tool). Caminho e versão devem coincidir. Caso contrário, digite a senha. Arquivos aninhados não a herdam e as configurações não a incluem.

O modo privado preserva registros existentes e não registra a recuperação de novas tarefas. Cópias internas são removidas ao fechar. Outras janelas e aplicativos mantêm o prazo original.
