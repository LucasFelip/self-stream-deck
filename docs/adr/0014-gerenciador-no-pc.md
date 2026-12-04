# 0014. O gerenciador no PC: uma janela do próprio painel, com uma chave própria

Estado: **aceito**.

## Contexto

Quem usa o deck quer escolher o que aparece no celular: acrescentar programas que não estão na barra de tarefas, trocar o nome e a imagem deles,
esconder as abas que não usa e mudar a ordem de tudo. Isso pede um caminho de arquivo, que o celular não pode enviar nem receber, e uma tela maior
que a do telefone. O agente roda como administrador; o que a pessoa abre não deve herdar isso.

## Decisão

- Um programa separado, `ssd-manager.exe` (crate `agent/crates/manager`), abre numa janela com o WebView2 (`wry` + `tao`) **o mesmo painel** que o
  agente serve, **sem administrador**. As telas do gerenciador são parte do painel (`web/src/features/manager`) e só existem quando a janela entrega
  a chave a elas.
- A cada início o agente grava uma chave nova em `manager.key`, na pasta de dados. As rotas `/api/manager/*` só respondem na porta local e só a essa
  chave: o código de pareamento, a chave dos webhooks e os celulares (mesmo pelo cabo USB, que também chega por `127.0.0.1`) ficam de fora.
- Só `.exe` e `.lnk` deste PC podem ser acrescentados. O agente faz um atalho seu na pasta de dados e o abre pelo Explorer, como um clique na barra
  de tarefas, o que tira o administrador do caminho. O celular recebe identificador, nome e ícone.
- O que a pessoa escolhe fica no `config.json` (`customApps`, `appOverrides`, `sections`), gravado só pelas rotas do gerenciador; cada lista tem uma
  revisão, e gravar sobre uma lista que mudou é recusado.
- A janela cuida do que a página não alcança: a escolha de arquivos do Windows e o arrasto de arquivos. Ela não navega para fora do agente local, e só
  uma build de depuração aceita a depuração remota do navegador.
- A bandeja abre o gerenciador pelo Explorer (um atalho `manager.lnk` na pasta de dados leva o `--data-dir`).

## Descartado

| Alternativa | Por que não |
|---|---|
| Abrir no navegador padrão | não há como receber o caminho de um arquivo arrastado, e a chave passaria por um programa com extensões e histórico |
| Interface nativa separada (Win32, WinUI) | duas interfaces para manter; a prévia não seria igual ao painel |
| Electron ou Tauri completo | peso e dependências grandes para uma janela que o WebView2 do Windows já resolve |
| Deixar o celular acrescentar programas | quem tem o código de pareamento passaria a escolher o que o PC executa |
| Abrir os programas direto do agente | eles herdariam o administrador |

## O que muda

- O instalador leva o `ssd-manager.exe` (no alvo GNU, com a `WebView2Loader.dll` ao lado). O atalho do menu Iniciar passa a abrir o gerenciador; um
  segundo atalho inicia o agente.
- Precisa do Microsoft Edge WebView2 Runtime, que já vem no Windows 11 e no Windows 10 atualizado; sem ele o gerenciador explica o que instalar.
- Aberto como administrador, o Windows não deixa arrastar arquivos para a janela; ela avisa.
- Quem já pode escrever no `config.json` continua podendo escolher o que o painel abre.
