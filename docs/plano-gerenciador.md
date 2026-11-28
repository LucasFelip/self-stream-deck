# Plano de implementação: gerenciador no PC

Data: 28/11/2026 · base: versão 0.2.1 · origem: [estudo](estudo-editor-pc.md) · situação: **em execução** desde 28/11/2026.

Cada task é implementada por um agente, testada por outro e validada por um terceiro. Uma task só está **concluída** quando passa nos dois. Não existe validação geral no fim: a regressão é cobrada em toda task.

## 1. Premissas

Valem se você não disser o contrário antes de começar.

| # | Premissa |
|---|---|
| P1 | O gerenciador é `ssd-manager.exe`, uma janela Windows com WebView2 (`wry`/`tao`), sem administrador. |
| P2 | Dá para adicionar apenas `.exe` e `.lnk`. Sites, pastas e `.url` ficam fora. |
| P3 | A aba Apps pode mudar de lugar, mas não pode ser escondida. |
| P4 | O duplo clique na bandeja abre o gerenciador; *Abrir painel* continua no menu. |
| P5 | O app Android não muda. Um navegador em tamanho de celular vale como "celular", exceto na T11. |
| P6 | Mandar executar o plano autoriza **commits locais**. Push, PR, merge, instalação e publicação só com pedido seu. |

Fora do escopo: páginas extras, pastas, cores escolhidas à mão, aparência definida pelo PC, regras e demais ajustes do `config.json`.

## 2. Papéis

| Papel | Faz | Não faz |
|---|---|---|
| **Orquestrador** (a sessão principal) | escolhe a próxima task, chama os agentes, atualiza o [quadro](#7-quadro-de-andamento), faz o commit | implementar, testar, aprovar ou mudar critérios |
| **Dev** | implementa a task, escreve os testes, atualiza contrato e documentação, entrega o relatório | aprovar o próprio trabalho, mexer em outra task, enfraquecer testes |
| **QA** | tenta quebrar a entrega, confere cada critério com evidência, roda a regressão, pode **acrescentar** testes | alterar código de produção, aprovar com item não testado |
| **Validador** (cliente e analista de negócios) | usa o produto como a pessoa usaria e julga se o pedido foi atendido | alterar arquivos, aprovar com base no relato do Dev ou do QA |

QA e Validador são **agentes novos a cada rodada**: recebem o texto da task, o branch e as regras deste plano, sem o raciocínio de quem implementou. O Validador sabe apenas que o QA aprovou.

## 3. Fluxo

```mermaid
flowchart LR
  P[Pendente] --> D[Dev]
  D -->|portão do Dev| Q[QA]
  Q -->|reprovado| D
  Q -->|aprovado| V[Validação]
  V -->|reprovado| D
  V -->|aprovado, sem item H| C[Concluída: commit]
  V -->|aprovado, com item H| H[Aguardando você]
  H -->|confirmado| C
  H -->|falhou| D
```

| Regra | Texto |
|---|---|
| R1 | Uma task em desenvolvimento por vez, na ordem das dependências. |
| R2 | Reprovação volta ao Dev. Depois de qualquer mudança no código, o QA **refaz tudo** e só então o Validador volta. |
| R3 | Não há aprovação parcial nem "com ressalvas". Item não executado conta como reprovado. |
| R4 | Três reprovações na mesma task: ela fica **Bloqueada** e o orquestrador pergunta a você. |
| R5 | Critério ambíguo, impossível ou errado também bloqueia. Só você muda um critério. |
| R6 | Concluída a task, a próxima começa sem perguntar. |
| R7 | Item **H** depende de você. A task fica *Aguardando você* e o fluxo para ali até a sua resposta (só a T08 e a T11 têm itens assim). |
| R8 | Defeito achado numa task já concluída reprova a task atual, se ela o causou; se não, vira uma task de correção, com o mesmo fluxo, antes da próxima. |

### Como cada critério é verificado

| Marca | Significa | Evidência exigida |
|---|---|---|
| **A** | teste automatizado | nome do teste, comando, código de saída e trecho da saída |
| **T** | agente usando a tela (navegador sem tela ou janela do gerenciador pelo protocolo de depuração) | passos e capturas |
| **H** | exige você: arrastar do Explorer, instalar o MSI, aceitar o UAC, usar o celular | sua confirmação, com o passo a passo dado pelo orquestrador |

Agentes não marcam um item **H** como aprovado. Na T08, se você autorizar o controle do computador, o seletor e o arrastar podem ser conferidos pelos agentes e passam a contar como **T**.

## 4. Regras de validação

### Pré-voo (antes da T01)

`node tools/check.js --full` precisa passar na base. Se falhar, nada começa e você é avisado. As mudanças locais que já existiam (`.gitignore`, `.ignore`) não entram em nenhum commit do plano.

### Portão do Dev

| # | Para entregar ao QA |
|---|---|
| D1 | `node tools/check.js --full` passa. |
| D2 | Cada critério **A** da task tem um teste que falharia sem a mudança. |
| D3 | Rota nova ou alterada: primeiro em [openapi.yaml](../contracts/openapi.yaml), depois `npm run gen:api`, com casos em `tools/contract-test/cases.js`. |
| D4 | Convenções do [CONTRIBUTING](../CONTRIBUTING.md): código em inglês, textos em português, Windows atrás de uma porta com `Fake*`, `unsafe` comentado. |
| D5 | O que a pessoa percebe entra no [CHANGELOG](../CHANGELOG.md) e na documentação afetada. |
| D6 | Dependência nova passa em `cargo deny check` e `npm audit --omit=dev`, e é justificada no relatório. |
| D7 | O diff contém só o que a task pede. |

### Portão do QA

| # | Para aprovar |
|---|---|
| Q1 | Partindo do branch da task, compila o painel e o agente e roda `node tools/check.js --full`. |
| Q2 | Todos os critérios da task conferidos um a um, com a evidência da marca. |
| Q3 | Casos negativos além dos escritos: entrada vazia, enorme, repetida, inválida, sem permissão, agente reiniciado no meio. |
| Q4 | Regressão: os testes de todas as tasks anteriores continuam passando, sem `skip` novo, teste apagado ou asserção afrouxada. |
| Q5 | [Invariantes de segurança](#invariantes-de-segurança) conferidos. |
| Q6 | Todo defeito relatado tem passos para reproduzir, resultado esperado e obtido. |

### Portão do Validador

| # | Para aprovar |
|---|---|
| V1 | Cumpre o roteiro **Validação** da task pela tela, sem ler o código. Onde a tela ainda não existe (T05 e T06), faz os pedidos descritos no contrato e confere o resultado no "celular". |
| V2 | O resultado atende ao pedido original, não só à letra do critério. |
| V3 | Textos em português do Brasil, sem jargão; erros dizem o que aconteceu e o que fazer. |
| V4 | Ação destrutiva pede confirmação; nada se perde sem aviso. |
| V5 | A mudança feita no PC aparece no celular, sem recarregar à mão. |
| V6 | Utilizável: janela de 1280×720 sem corte; celular em 915×412 e 412×915. |

### Invariantes de segurança

| # | Nunca pode deixar de valer |
|---|---|
| S1 | O celular não envia nem recebe caminhos de arquivo. |
| S2 | O código de pareamento e a chave de webhook, sozinhos, não acessam nenhuma rota `/api/manager/*`. |
| S3 | Rotas do gerenciador só respondem na porta local, nunca nas portas HTTPS, e exigem a chave. |
| S4 | Programas abertos pelo agente não herdam o administrador. |
| S5 | A chave do gerenciador e os tokens não aparecem em log, `diagnose`, resposta de erro ou evidência. |
| S6 | `typingKeys`, `update.*`, `usb.adb` e portas não são graváveis por rota nova. |

### Segurança do ambiente de teste

Há um agente de verdade instalado neste PC. Todo agente do plano:

- usa `--fake-platform`, `--data-dir` temporário, portas 7890 a 7899 e `SSD_NO_FIREWALL=1`;
- não toca em `%APPDATA%\SelfStreamDeck`, na porta 7878, na tarefa agendada nem no firewall;
- encerra apenas processos que ele mesmo iniciou, pelo número do processo (**nunca** `taskkill /im ssd.exe`);
- não instala o MSI, não executa ação de energia real e não envia nada para fora;
- grava evidências em `dist/evidencias/TNN/`, que fica fora do git.

## 5. Tasks

| Task | Entrega | Depende de |
|---|---|---|
| T00 | Correção: girar a tela mantém a página | — |
| T01 | Celular atualiza sozinho | T00 |
| T02 | Aviso de edição conflitante | T01 |
| T03 | Janela do gerenciador | T01 |
| T04 | Chave e permissão do gerenciador | T03 |
| T05 | Adicionar e remover apps (agente) | T02, T04 |
| T06 | Nome e imagem de apps (agente) | T05 |
| T07 | Abas configuráveis (agente e painel) | T02, T04 |
| T08 | Tela de apps do gerenciador | T05, T06 |
| T09 | Tela de abas do gerenciador | T07, T08 |
| T10 | Prévia do celular e arrastar | T09 |
| T11 | Instalação e entrega | T10 |

Os nomes de rotas abaixo são a proposta; o contrato é a palavra final, desde que o comportamento seja o mesmo.

### T00 · Correção: girar a tela mantém a página

Criada pela regra R8, a seu pedido. No pré-voo, o teste de navegador da página Apps falhou uma vez: depois de girar de paisagem para retrato, o painel estava em Apps e não em Janelas (`web/e2e/apps.e2e.cjs`, teste das páginas empilhadas). Não se sabe se a falha é do teste ou do painel.
Onde: `web/`.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T00.1 | A causa é identificada (teste ou painel) e há um jeito de reproduzir a falha antes da mudança, de preferência determinístico. | A |
| T00.2 | A correção ataca a causa, sem enfraquecer asserções, pular testes ou repetir até passar. Se o erro é do painel, há um teste que falha sem a correção. | A |
| T00.3 | O cenário de giro passa 30 vezes seguidas, inclusive com o processador sobrecarregado; a suíte `apps.e2e.cjs` passa 5 vezes seguidas. | A |
| T00.4 | Em cada uma das cinco abas, girar de paisagem para retrato e de volta mantém a mesma aba, inclusive girando durante o deslizamento entre abas. | A, T |
| T00.5 | `node tools/check.js --full` passa. | A |

**Validação:** no "celular", girar a tela em cada aba, parado e no meio de uma troca, e confirmar que a pessoa continua onde estava.

### T01 · Celular atualiza sozinho

Depois de cada gravação, o agente emite o evento `refresh` que já existe.
Onde: `api/editor.rs`, `api/routes.rs`.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T01.1 | Dois painéis abertos; salvo macros ou apps ocultos em um; o outro mostra a mudança em até 2 s. | A, T |
| T01.2 | Idem ao trocar duas teclas de lugar. | A, T |
| T01.3 | Gravação recusada (400 ou 403) não emite evento. | A |
| T01.4 | Quem salvou continua na mesma página, sem tela em branco nem aviso repetido. | T |

**Validação:** com o "celular" aberto ao lado, criar uma macro, mudar a ordem e ocultar um app; tudo aparece sozinho.

### T02 · Aviso de edição conflitante

Cada lista (macros, atalhos, apps ocultos, posições) ganha um número de revisão; gravar sobre uma revisão antiga responde `409`.
Onde: `core/config.rs`, `api`, contrato, `web/features/editor`.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T02.1 | A e B abrem o editor; A salva; B salva a mesma lista: B recebe `409` e o que A salvou permanece. | A |
| T02.2 | B vê o aviso com *Recarregar* e *Continuar editando*; o rascunho não some sem confirmação. | T |
| T02.3 | Mudar a ordem das teclas não gera conflito em quem edita macros. | A |
| T02.4 | Depois de recarregar, salvar funciona. | T |
| T02.5 | Pedido sem revisão continua aceito (compatibilidade). | A |

**Validação:** reproduzir o conflito entre duas telas; a mensagem é compreensível e ninguém perde trabalho sem saber.

### T03 · Janela do gerenciador

Crate `agent/crates/manager`: janela que abre o painel do agente local, com o editor atual.
Onde: crate novo, `agent/Cargo.toml`, CI.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T03.1 | Compila nos alvos `x86_64-pc-windows-gnu` e `-msvc`; arquivos extras necessários (como uma DLL do WebView2) são listados no relatório. Sem o alvo no PC, o QA reprova ou pede a você. | A |
| T03.2 | O job de Linux do CI continua sem depender do crate. | A |
| T03.3 | `ssd-manager --data-dir DIR` lê porta e token dali e mostra o painel em menos de 5 s. | T |
| T03.4 | Agente parado: tela explicando, com *Tentar de novo*; quando ele sobe, carrega sem reabrir a janela. | T |
| T03.5 | Segunda execução foca a janela existente. | T |
| T03.6 | Navegação para outra origem é bloqueada. | A, T |
| T03.7 | A depuração remota só existe em build de depuração; o binário de release não a aceita. | A |
| T03.8 | Sem WebView2, mostra mensagem com o que instalar (testável por opção de depuração). | T |
| T03.9 | Executada como administrador, avisa que arrastar arquivos não funciona assim (testável por opção de depuração que simula a elevação). | A, T |
| T03.10 | Fechar a janela não encerra o agente. | T |

**Validação:** abrir, criar uma macro, fechar e reabrir; parece um programa, sem endereço nem código para digitar.

### T04 · Chave e permissão do gerenciador

O agente grava `manager.key` a cada início; o gerenciador a entrega à própria página; rotas `/api/manager/*` a exigem.
Onde: `api/access.rs`, módulo novo em `api`, `agent`, gerenciador, contrato.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T04.1 | Cada início gera chave nova de pelo menos 128 bits; a antiga deixa de valer. | A |
| T04.2 | `GET /api/manager/ping` com a chave certa na porta local: 200. | A |
| T04.3 | Sem chave, com chave errada, só com token ou só com a chave de webhook: recusado, e as falhas contam para o bloqueio. | A |
| T04.4 | Pelas portas HTTPS, mesmo com a chave certa: recusado. | A |
| T04.5 | Toda ação do gerenciador gera linha de auditoria sem segredos; `diagnose` não mostra a chave. | A |
| T04.6 | Reiniciado o agente, a janela aberta volta a funcionar sozinha. | T |
| T04.7 | O gerenciador indica que está conectado com permissão; no navegador comum, nada do gerenciador aparece. | T |

**Validação:** o gerenciador mostra que está conectado com permissão; o painel do "celular" não ganhou nada novo.

### T05 · Adicionar e remover apps (agente)

Chave `customApps`; o agente cria um `.lnk` na pasta de dados e junta o app à lista.
Onde: `core/ports.rs`, `core/taskbar.rs`, `core/config.rs`, `platform-windows/taskbar.rs`, `api`, contrato.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T05.1 | `POST /api/manager/apps` com `.exe` ou `.lnk` existente: o app aparece em `/api/apps` com nome e ícone, e o celular o mostra em até 2 s. | A, T |
| T05.2 | Recusados com motivo: caminho relativo, de rede, inexistente, pasta, outra extensão, texto acima dos limites (nome 40, argumentos 1024), mais de 60 apps. | A |
| T05.3 | Mesmo caminho e argumentos: `409`. Mesmo programa com argumentos diferentes: duas teclas. | A |
| T05.4 | Um app adicionado que aponta para um programa já fixado na barra não some nem substitui o da barra. | A |
| T05.5 | Tocar abre o programa com argumentos e pasta de trabalho; teste no adaptador real com um programa inofensivo que grava um arquivo marcador. | A |
| T05.6 | O app sobrevive a reinício do agente e a *Atualizar*; funciona em macros, ocultar e ordem; mostra o ponto de "aberto". | A, T |
| T05.7 | Arquivo apagado depois: a tecla fica, o toque diz que o arquivo não foi encontrado e o gerenciador o marca. | A |
| T05.8 | Remover apaga atalho, ícone, posição e ajustes. App usado em macro: `409` com os nomes das macros. | A |
| T05.9 | Remover um app da barra de tarefas é recusado (só ocultar). | A |
| T05.10 | `/api/apps`, `/api/editor`, eventos e o `diagnose` não contêm os caminhos adicionados. | A |
| T05.11 | `customApps` malformado no `config.json`: aviso no log, itens ruins ignorados, agente no ar. | A |

**Validação:** por pedidos da API (a tela vem na T08), adicionar um programa, vê-lo no "celular", usar, remover; mensagens de erro fazem sentido.

### T06 · Nome e imagem de apps (agente)

Chave `appOverrides`; imagens numa pasta própria.
Onde: `core`, `api`, contrato, `web/features/deck`.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T06.1 | Trocar nome (1 a 40 caracteres) e imagem de um app da barra ou adicionado; o celular mostra em até 2 s. | A, T |
| T06.2 | Só PNG íntegro, até 256×256 e 256 KB; outro formato, arquivo truncado ou dimensão forjada: 400, sem gravar nada. | A |
| T06.3 | O endereço do ícone muda quando a imagem muda; a cor da tecla acompanha. | A, T |
| T06.4 | A troca sobrevive a reinício, *Atualizar* e releitura da barra de tarefas. | A |
| T06.5 | *Restaurar* volta ao nome e ao ícone originais, separadamente. | A |
| T06.6 | Macros, janelas e editor mostram o nome novo onde mostram o app. | T |

**Validação:** trocar imagem e nome, conferir no "celular" em paisagem e retrato, restaurar.

### T07 · Abas configuráveis (agente e painel)

Chave `sections`, lida em `GET /api/layout` e gravada só por rota do gerenciador.
Onde: `core/config.rs`, `api`, contrato, `web/shell`, demonstração.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T07.1 | Sem a chave, as cinco abas na ordem de hoje. | A |
| T07.2 | Lista vazia, repetida, com id desconhecido ou sem `apps`: 400. No arquivo: aviso e padrão. | A |
| T07.3 | O celular mostra só as abas escolhidas, na ordem; deslizar segue a mesma ordem; muda em até 2 s. | T |
| T07.4 | O painel abre na primeira aba. Se a aba atual for escondida, vai para a primeira. | T |
| T07.5 | Aba escondida não consulta o PC nem assina eventos próprios. | A, T |
| T07.6 | Jogo, regra ou webhook para aba escondida: nada acontece, sem erro; o contador de FPS continua. | A, T |
| T07.7 | *Editar botões* e Voltar continuam funcionando com Apps em qualquer posição. | T |
| T07.8 | Esconder Energia com ação agendada: `409` explicando que é preciso cancelar antes. | A |
| T07.9 | Com uma, duas e cinco abas, a barra fica alinhada em paisagem e retrato; a demonstração continua abrindo. | A, T |

**Validação:** deixar só as abas que usaria, reordenar e usar o painel por alguns fluxos sem encontrar beco sem saída.

### T08 · Tela de apps do gerenciador

Lista de apps com adicionar, editar, imagem, ocultar e remover.
Onde: `web/features/manager`, gerenciador (seletor de arquivo e arrastar).

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T08.1 | *Adicionar app* abre o seletor do Windows filtrando `.exe` e `.lnk`; escolher cria a tecla; cancelar não muda nada. | T, H |
| T08.2 | Arrastar do Explorer para a janela adiciona; vários de uma vez adicionam os válidos e explicam os recusados. | A, H |
| T08.3 | Editar nome, argumentos e pasta; descartar alterações pede confirmação. | T |
| T08.4 | Escolher PNG, JPG, WebP ou ICO: a tela mostra a prévia, converte para PNG quadrado sem distorcer e envia; imagem inválida é explicada. | A, T |
| T08.5 | Remover pede confirmação; app usado em macro mostra quais. | T |
| T08.6 | App da barra oferece ocultar, não remover; app com arquivo ausente aparece marcado. | T |
| T08.7 | Erro do agente ou queda de conexão não perde o que foi digitado. | T |
| T08.8 | Dá para fazer tudo só com o teclado. | T |

**Validação:** sem receber instruções de uso, colocar um programa no celular com imagem própria e depois removê-lo.

### T09 · Tela de abas do gerenciador

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T09.1 | Cada aba tem liga/desliga; Apps aparece fixa, com o motivo. | T |
| T09.2 | Arrastar com o mouse (e botões de subir e descer) reordena; o celular reflete em até 2 s. | A, T |
| T09.3 | Recusa do agente (T07.8) aparece em texto claro e a tela volta ao estado real. | T |
| T09.4 | *Restaurar padrão* volta às cinco abas. | T |

**Validação:** esconder duas abas e inverter a ordem; o resultado no "celular" é o esperado.

### T10 · Prévia do celular e arrastar

Tela principal: prévia em paisagem e retrato, onde se arrastam apps e abas; propriedades do item ao lado.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T10.1 | Com 4, 13 e 30 apps, colunas, linhas e ordem da prévia são iguais às do painel em 915×412 e 412×915. | A |
| T10.2 | Arrastar uma tecla com o mouse muda a ordem (mesma regra do celular: soltar sobre outra troca; em espaço vazio, vai para o fim). | A, T |
| T10.3 | Arrastar abas na prévia equivale à T09. | T |
| T10.4 | Clicar numa tecla abre suas propriedades; **nenhum clique na prévia abre programa** no PC. | A, T |
| T10.5 | Mudança feita no celular aparece na prévia em até 2 s. | T |
| T10.6 | Janela de 1280×720 até tela cheia sem corte nem rolagem horizontal. | T |

**Validação:** organizar um painel do zero numa tela só: adicionar, trocar imagem, ordenar apps e abas.

### T11 · Instalação e entrega

Onde: [ssd.wxs](../agent/scripts/msi/ssd.wxs), `agent/scripts`, `agent/tray.rs`, atualização, documentação.

| Critério | Dado / quando / então | Marca |
|---|---|---|
| T11.1 | `build-msi.ps1` e `package.ps1` geram pacotes com o gerenciador e o que ele precisa; `sign.ps1` o assina. | A |
| T11.2 | O atalho do menu Iniciar abre o gerenciador; o agente continua subindo no logon. | H |
| T11.3 | Duplo clique e *Abrir gerenciador* na bandeja abrem a janela sem administrador (sem o aviso da T03.9); *Abrir painel* continua. | A, H |
| T11.4 | Atualizar por cima da 0.2.1 mantém pareamento, macros e posições; desinstalar fecha e remove o gerenciador e mantém os dados. | H |
| T11.5 | `tools/update-check/run.ps1` passa. | A |
| T11.6 | Num app adicionado, aberto pelo agente instalado, o Gerenciador de Tarefas mostra que ele não está elevado. | H |
| T11.7 | No celular de verdade, app novo, imagem, ordem e abas aparecem como no gerenciador. | H |
| T11.8 | README, guia de uso, instalação, configuração, arquitetura, segurança e um ADR do gerenciador atualizados; `docs-check` passa. | A |

**Validação:** seguir o guia de instalação como um usuário novo e conferir que ele basta.

## 6. Relatórios

```text
DEV · TNN · rodada N
Branch: ...            Arquivos alterados: ...
Critério → como foi atendido → teste
node tools/check.js --full: saída final
Dependências novas: ...   Riscos ou pendências: ...

QA · TNN · rodada N · APROVADO | REPROVADO
Critério → passou/falhou → evidência
Casos negativos tentados: ...
Regressão: ...         Segurança S1–S6: ...
Defeitos: passos · esperado · obtido

VALIDAÇÃO · TNN · rodada N · APROVADO | REPROVADO
Roteiro executado: passos e capturas
V1–V6 → ok/falhou
O que impede a aprovação, em linguagem de usuário: ...
```

### Instruções dos agentes

| Agente | Instrução base (o orquestrador anexa a task) |
|---|---|
| Dev | "Implemente apenas a task TNN de `docs/plano-gerenciador.md`. Siga o portão do Dev, os invariantes e a segurança do ambiente. Não faça commit. Devolva o relatório DEV. Se um critério for impossível ou ambíguo, pare e explique." |
| QA | "Você é o QA da task TNN. Não confie em relatos: compile, execute e tente quebrar. Siga o portão do QA. Não altere código de produção. Devolva APROVADO ou REPROVADO com evidências." |
| Validador | "Você é o cliente e analista de negócios da task TNN. Use o produto pela tela, siga o roteiro de validação e o portão do Validador. Não leia o código nem altere arquivos. Devolva APROVADO ou REPROVADO." |

### Commit e branches

Aprovada a task, o orquestrador faz um commit (`feat(escopo): …`, sem coautoria) num branch `feat/gerenciador-tNN-nome`, criado sobre o branch da task concluída antes dela (o da T01 parte da `main`). Push e PR (um por branch, como manda o [CONTRIBUTING](../CONTRIBUTING.md)) aguardam seu pedido.

## 7. Quadro de andamento

| Task | Estado | Rodadas | QA | Validação | Itens H | Commit |
|---|---|---|---|---|---|---|
| T00 | Dev | 1 | | | — | |
| T01 | Pendente | | | | — | |
| T02 | Pendente | | | | — | |
| T03 | Pendente | | | | — | |
| T04 | Pendente | | | | — | |
| T05 | Pendente | | | | — | |
| T06 | Pendente | | | | — | |
| T07 | Pendente | | | | — | |
| T08 | Pendente | | | | T08.1, T08.2 | |
| T09 | Pendente | | | | — | |
| T10 | Pendente | | | | — | |
| T11 | Pendente | | | | T11.2–T11.4, T11.6, T11.7 | |
