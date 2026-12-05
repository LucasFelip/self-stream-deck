# Estudo: o gerenciador no PC

Data: 28/11/2026 · versão analisada: 0.2.1 · situação: **proposta**, nada implementado.

## O pedido

A versão de PC passa a ser um **programa gerenciador** do que aparece no celular:

1. adicionar um app informando o caminho dele, e remover;
2. trocar a imagem (e o nome) de um app;
3. esconder as abas que não são usadas;
4. mudar a posição das abas e dos apps.

## Resposta curta

**É possível.** A proposta é um programa novo, `ssd-manager.exe`: uma janela do Windows que mostra uma interface feita em React, como o painel, e fala com o agente que já roda. O celular continua só exibindo e tocando; o app Android não precisa mudar.

```
 PC                                                        Celular
┌──────────────────────┐        ┌──────────────────┐      ┌──────────────┐
│ ssd-manager.exe      │ ─────▶ │ ssd.exe (agente) │ ───▶ │ painel       │
│ janela, sem admin    │  API   │ guarda e executa │ SSE  │ atualiza só  │
│ escolhe .exe e imagem│        └──────────────────┘      └──────────────┘
└──────────────────────┘
```

Um navegador não serve para isso: uma página não recebe o caminho de um arquivo escolhido ou arrastado. É o motivo para existir um programa próprio.

## Como é hoje

| Peça | No PC |
|---|---|
| `ssd.exe` | agente sem janela, como administrador, com ícone na bandeja ([tray.rs](../agent/crates/agent/src/tray.rs)) |
| Painel (`web/`) | o mesmo no celular e no navegador do PC, em `http://127.0.0.1:7878` |
| Apps | só os atalhos `.lnk` da barra de tarefas ([platform-windows/taskbar.rs](../agent/crates/platform-windows/src/taskbar.rs)); nome e ícone vêm do atalho |
| Abas | lista fixa: Apps, Janelas, Som, PC, Energia ([sections.ts](../web/src/shell/sections.ts)) |
| Editor | macros e ocultar apps ([editor.rs](../agent/crates/api/src/editor.rs)); posições em `POST /api/layout` ([routes.rs](../agent/crates/api/src/routes.rs)) |
| Onde fica salvo | `%APPDATA%\SelfStreamDeck\config.json` |

### O que foi testado

Com um `ssd.exe --fake-platform` (PC de mentira, pasta de dados temporária, outra porta) e a interface compilada do código atual, no navegador:

| Teste | Resultado |
|---|---|
| Criar e salvar uma macro com o mouse numa janela de 1440×900 | funcionou |
| Um segundo painel (fazendo o papel do celular), 8 s depois de salvar | **não mostrou a macro nova**, embora a API já a devolvesse |
| `POST /api/hook/refresh` em seguida | o segundo painel **passou a mostrar** a macro |
| Painel no tamanho de PC | utilizável, mas esticado, com texto miúdo e muito espaço vazio |

Não foi testado: o agente real, um celular, arrastar teclas com o mouse e nada do gerenciador, que não existe.

## Programa gerenciador

### Escolha da tecnologia

| | Janela com WebView2 (`wry`/`tao`, em Rust) | Tauri | Nativo (egui, WinUI) |
|---|---|---|---|
| Reaproveita a interface React | sim | sim | não |
| Encaixa no repositório | mais um crate no workspace | traz estrutura e empacotador próprios | refaz as telas |
| Caminho de arquivo arrastado | sim | sim | sim |

**Recomendo a primeira.** O `wry`, base do Tauri, entrega ao Rust os caminhos dos arquivos soltos na janela ([DragDropEvent](https://docs.rs/wry/latest/wry/enum.DragDropEvent.html)); o seletor de arquivos é o do Windows. Depende do WebView2, que já vem no Windows 11. A interface continua dentro do `ssd.exe`, então o programa novo fica pequeno.

### Como abre

- Atalho no menu Iniciar e duplo clique no ícone da bandeja.
- **Sempre sem administrador.** Aberta pela bandeja, passa pelo `explorer.exe`, como os apps já fazem. Uma janela elevada não aceita arquivos arrastados do Explorer.
- Com o agente parado, mostra isso em vez de uma tela em branco.

### A tela

À esquerda, a prévia do celular (paisagem e retrato), onde se arrastam apps e abas. À direita, as propriedades do item selecionado: nome, imagem, caminho, argumentos, visível, remover. A grade já é calculada por uma função pura ([layout.ts](../web/src/features/deck/layout.ts)); a navegação em páginas depende da orientação da janela inteira, então a prévia precisa de um componente próprio.

## Adicionar e remover apps

1. Arraste um `.exe` ou `.lnk` para a janela, ou use *Adicionar app* e escolha o arquivo.
2. Ajuste nome, imagem e, se quiser, argumentos e pasta de trabalho.
3. O agente guarda em uma chave nova (`customApps`), cria um atalho `.lnk` na pasta de dados e a tecla aparece no celular junto das outras.

Gerando um `.lnk`, abrir, ícone, ponto verde de "aberto", macros e posição reaproveitam o caminho atual, inclusive a abertura pelo `explorer.exe`, que não herda o administrador do agente.

*Remover* apaga um app adicionado. Um app da barra de tarefas é só ocultado, porque a lista dele pertence ao Windows.

## Trocar imagem e nome

- Escolha qualquer imagem que o WebView abra (PNG, JPG, WebP, ICO). O gerenciador a reduz para PNG quadrado antes de enviar.
- O agente aceita só PNG, com limite de dimensões e tamanho, e guarda numa pasta separada, para a releitura da barra de tarefas não sobrescrever.
- Vale para apps adicionados e da barra de tarefas. *Restaurar* volta ao ícone original.
- A versão do ícone já faz parte do endereço, então o celular busca a imagem nova sem cache velho. A cor da tecla acompanha o ícone, como hoje.

## Abas e posições

Uma chave nova, por exemplo `"sections": ["apps", "sound", "pc"]`: o que está na lista aparece, nessa ordem, em todos os celulares daquele PC. Sem a chave, nada muda.

| Cuidado | Proposta |
|---|---|
| *Editar botões* e o botão Voltar do Android levam à aba Apps ([EditMode.tsx](../web/src/features/editor/EditMode.tsx), [Pager.tsx](../web/src/shell/Pager.tsx)) | Apps pode mudar de lugar, mas não pode ser escondida |
| O painel abre sempre em Apps | passar a abrir na primeira aba da lista |
| Jogos, regras e webhooks trocam de página | com a aba escondida, o pedido é ignorado; o contador de FPS continua |
| A contagem de um desligamento agendado e o botão de cancelar ficam na aba Energia | levar a contagem para o topo, ou não deixar esconder com algo agendado |

As posições dos apps já são salvas; no gerenciador, passam a ser arrastadas com o mouse na prévia.

## Segurança

Hoje o painel nunca recebe um caminho de arquivo. A regra passa a ser: **só o gerenciador envia caminhos; o celular continua enviando apenas identificadores.**

| Risco | Proteção |
|---|---|
| Alguém com o código de pareamento adicionar um programa | as rotas do gerenciador exigem uma segunda chave, gerada pelo agente a cada início e gravada em `manager.key` na pasta de dados, que o celular não consegue ler |
| Uso dessas rotas pela rede | aceitar só na porta local, nunca nas portas HTTPS; só o endereço não basta, porque o `adb reverse` também chega como `127.0.0.1` |
| Caminhos expostos ao celular | só as rotas do gerenciador devolvem caminhos |
| Programa aberto herdar o administrador | continuar abrindo pelo `explorer.exe`; se o programa pedir elevação, o Windows pergunta no PC |
| Outro programa do mesmo usuário ler a chave | não amplia o que ele já pode: o `config.json` e a pasta da barra de tarefas já são graváveis por ele, e a abertura não é elevada. Por isso o gerenciador não deve mexer em `typingKeys`, `update.*` ou `usb.adb` |
| Imagem malformada lida por um processo elevado | só PNG, com limites, conferido antes de gravar |

## Problemas a resolver junto

1. **O celular não atualiza sozinho** ([data.ts](../web/src/features/deck/data.ts)). Correção pequena: o agente emitir o evento `refresh`, que já existe ([hooks.rs](../agent/crates/api/src/hooks.rs)), depois de cada gravação.
2. **Duas edições ao mesmo tempo se sobrescrevem.** O editor grava a lista inteira. Solução: número de revisão e resposta `409` para gravação atrasada. (Deduzido do código, não reproduzido.)
3. **Edição manual do `config.json` pode ser perdida:** o agente lê o arquivo só ao iniciar e grava a partir da memória.
4. **A conferir:** *Abrir painel* usa `ShellExecuteW` a partir do agente elevado, o que pode abrir o navegador como administrador.

## Plano

Prazos estimados para uma pessoa.

| Etapa | Entrega | Onde mexe | Pronto quando | Esforço |
|---|---|---|---|---|
| 1 | Janela do gerenciador com o editor atual; celular atualiza sozinho; aviso de conflito | crate novo `agent/crates/manager`, `api`, contrato, `tray.rs`, [ssd.wxs](../agent/scripts/msi/ssd.wxs) e scripts de instalação | instalado pelo MSI, abre pela bandeja, e salvar muda o celular em até 2 s | 3–4 dias |
| 2 | Adicionar e remover apps por caminho; trocar nome e imagem | `core/config.rs`, `core/ports.rs`, `core/taskbar.rs`, `platform-windows/taskbar.rs`, `api`, contrato, gerenciador, `web` | um `.exe` arrastado vira tecla, abre pelo celular com a imagem escolhida e é removido; o código de pareamento sozinho não adiciona | 4–6 dias |
| 3 | Esconder e reordenar abas | `core/config.rs`, `api/routes.rs`, contrato, `web/shell`, gerenciador | a escolha aparece no celular e sobrevive a reinício | 1–2 dias |
| 4 | Tela completa: prévia do celular e arrastar apps e abas | `web/` | tudo feito numa tela só, sem tocar no celular | 4–6 dias |

Total: **12–18 dias**. A etapa 2 usa uma tela simples; a 4 dá o acabamento.

## Fora deste escopo

Páginas extras e pastas, cores escolhidas à mão, aparência definida pelo PC, regras e demais ajustes do `config.json`. O editor do celular continua como está.

## Decisões em aberto

1. Além de programas (`.exe` e `.lnk`), quer adicionar sites, pastas ou jogos (`.url`)? Cada tipo pode entrar depois da etapa 2.
2. Tudo bem a aba Apps ser obrigatória?
