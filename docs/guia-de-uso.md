# Guia de uso

O painel é dividido em **páginas**, agrupadas em **seis abas** fixas (uma faixa vertical à esquerda em paisagem, uma barra embaixo em retrato). Não há rolagem na tela principal.

![As abas e a grade de aplicativos](img/apps.png)

- Tocar numa aba abre a página dela (a última que você tinha aberto naquele grupo); tocar na aba **ativa** avança para a próxima página do grupo.
- Arrastar percorre todas as páginas em ordem: para os lados em retrato, para cima e para baixo em paisagem.
- O botão **⚙** abre o menu: nome do PC, *Editar botões*, *Câmera do celular*, *Escurecer após…*, *Endereço do PC…* e *Atualizar*.
- Quando o PC não responde, uma barra vermelha aparece no topo com **Tentar agora** (e, dentro do app Android, **Bloquear tela**).

## Vários PCs

O app Android guarda **todos** os PCs que você já pareou. No menu ⚙ → *Endereço do PC…* aparece a lista **Meus PCs**: o que está em uso vem marcado (●), *Usar* troca para outro e *Esquecer* o tira da lista. Para acrescentar mais um, cole o endereço de pareamento dele no campo de cima e toque em *Conectar*.

Com o **cabo USB** plugado, o PC do cabo vence: o app testa o endereço de cabo de cada PC pareado (o ativo primeiro) e, se um responde, ele vira o ativo. Sem cabo, o app só tenta o Wi-Fi do PC ativo: o painel nunca pula para outro PC sozinho. Quem pareou antes dessa versão não precisa fazer nada: o PC de antes vira o primeiro da lista.

## Apps

Os aplicativos **fixados na barra de tarefas** do Windows, na ordem em que você os arrumar.

- Ponto **verde**: o programa tem janela aberta; tocar o traz para a frente. Ponto **cinza**: o processo está rodando, sem janela.
- Tocar num programa fechado o abre. O painel nunca recebe um caminho: só o identificador de um item da barra de tarefas.
- Todos os apps cabem numa página (as teclas encolhem); só com muitíssimos apps a página rola na vertical.
- A tecla de **câmera** liga e desliga a transmissão da câmera do celular ([câmera](camera.md)).

### Reorganizar

Segure uma tecla por meio segundo (ela levanta e o celular vibra), arraste e solte **sobre outra tecla: as duas trocam de lugar**. Soltar num espaço vazio manda a tecla para o fim. Vale para apps, macros e a tecla da câmera, e a ordem é guardada ao soltar.

## Janelas

![Mapa de janelas e telas](img/janelas.png)

Um **mapa em escala das suas telas**, com cada janela desenhada onde ela está.

- **Arraste** uma janela para movê-la, inclusive de uma tela para outra; arraste até a borda esquerda ou direita de uma tela para **encaixar** (metade da tela) ou até o topo para **maximizar**.
- **Toque** numa janela para selecioná-la (e trazê-la para a frente); toque no vazio para desmarcar.
- A lista de todas as janelas (inclusive minimizadas) fica no topo; as ações da selecionada ficam à direita: minimizar, maximizar ou restaurar, esquerda, direita, outra tela e fechar (com dois toques).
- Sem seleção, esse espaço mostra os controles das telas: desligar telas e projeção (estender, duplicar; "só tela 1" e "só tela 2" exigem segurar). O **brilho** de cada monitor (DDC/CI) fica logo abaixo dele no mapa.

## Som

![Mídia e áudio](img/som.png)

- **Mídia** (a faixa no topo): o que está tocando, de qualquer player ou navegador, com capa, título, artista, barra de tempo com busca e anterior/play/próxima. Vários players viram abas.
- **Saída**, **Entrada** e **Aplicativos**: trocar o dispositivo padrão, volume e mudo de cada um (inclusive o microfone) e o volume de cada aplicativo.

## PC

![Desempenho](img/pc.png)

**Desempenho** (CPU total e por núcleo, clock, temperatura e potência, memória, GPU, disco e rede, ao vivo).

Com um jogo desenhando quadros, o cartão **FPS** mostra a taxa e o tempo de quadro (lidos do RTSS, o mesmo do MSI Afterburner).

**Fontes opcionais:** o Windows não expõe os sensores de temperatura, potência e clock reais de todo processador; o painel os lê do **MSI Afterburner** (memória compartilhada) quando ele está aberto, e sem ele esses campos ficam em "–". A GPU vem do `nvidia-smi` (placas NVIDIA); sem ele o cartão da GPU fica vazio.

## Energia

![Energia](img/energia.png)

Teclas para bloquear, suspender, hibernar, sair da conta, reiniciar, desligar e reiniciar para a BIOS ou para o menu avançado.

**Como a segurança funciona:** tudo que encerra a sessão abre uma janela que explica o efeito, lista as janelas abertas (podem ter trabalho não salvo) e **só confirma se você segurar o botão por ~1,2 s**. Reiniciar, desligar e as opções de BIOS podem ser agendados (de 10 s a 2 h); o agendamento aparece como contagem no cabeçalho em qualquer página e pode ser cancelado. Com atraso, o Windows força o fechamento dos apps (a regra do `shutdown /t`), e a janela avisa. Para remover essas ações da API: `"powerControls": false` no `config.json`.

## Editor de botões e macros

Menu **⚙ → Editar botões** (ou direto no `config.json`). Duas abas:

- **Macros:** uma lista de passos executados em ordem com um toque (a tecla mostra "n passos" e fica marcada enquanto roda). Passos disponíveis: abrir ou focar um app; posicionar a janela de um app (metade esquerda, direita ou tela cheia, em uma tela); pressionar teclas; tecla de mídia; definir o volume; mudo do som; mudo do microfone; trocar a saída ou a entrada de áudio padrão; esperar (0,5 a 10 s); ligar ou desligar a câmera do celular. As macros aparecem na tela Apps, junto dos apps. Se um passo falha (app fechado, dispositivo ausente), os outros continuam e o aviso diz quantos falharam.
- **Apps:** ocultar ou mostrar os apps da barra de tarefas.

O que é salvo (e a ordem das teclas, mudada segurando e arrastando) aparece na hora nos outros celulares e navegadores com o painel aberto. Se a lista que você está editando for salva em outro painel antes de você
salvar, aparece um aviso: *Recarregar* mostra a versão atual (e descarta as suas mudanças naquela lista); *Continuar editando* mantém o rascunho,
que segue sem salvar.

**Segurança:** o agente só aceita passos de uma lista fixa e confere tudo ao salvar (apps por identificador da barra de tarefas, dispositivos pela lista atual, teclas pelos nomes conhecidos). Não existe passo de linha de comando, caminho de arquivo, texto digitado ou energia, e uma tecla que escreve (letra, número, Enter, Espaço) só é aceita junto de Ctrl, Alt ou Win. Mesmo assim, quem tem o token passa a poder montar atalhos de teclado pelo celular; para impedir, ponha `"editor": false` no `config.json`.

## Apps do PC (no gerenciador)

O **gerenciador** abre o painel numa janela do PC: pelo menu Iniciar (**Self Stream Deck**), com duplo clique no ícone perto do relógio ou pelo item *Abrir gerenciador* dele. Clique em *Gerenciador conectado*, no canto do painel (ou **⚙ → Apps do PC**):

- **Adicionar app** abre a escolha de arquivos do Windows para um programa (`.exe`) ou atalho (`.lnk`); também dá para **arrastar** os arquivos do Explorer para a janela. Arquivos da rede não são aceitos.
- Em cada app dá para mudar o **nome** e a **imagem** (PNG, JPG, WebP ou ICO) e voltar aos originais. Nos que você adicionou, também os **argumentos** e a **pasta inicial**.
- **Ocultar** tira o botão do celular; **Remover** apaga um app que você adicionou (o programa continua no PC). Um app usado numa macro precisa sair dela antes.

A parte **Painel**, a primeira, mostra o celular como ele está, deitado ou em pé: arraste um botão sobre outro para trocar os dois (ou sobre um espaço vazio para levá-lo ao fim), arraste as abas, e clique para ver as propriedades ao lado.

Na parte **Abas** você escolhe quais abas o celular mostra e a ordem delas (arrastando ou pelas setas); *Apps* sempre aparece e *Energia* não pode ser escondida com um desligamento agendado.

Tudo aparece nos celulares na hora. Aberto como administrador, o gerenciador não aceita arrastar arquivos (é uma regra do Windows) e avisa.

## Notificações

O painel pode mostrar as notificações do Windows de alguns aplicativos, mesmo com "Não incomodar" ou um jogo em tela cheia. Configure em `"notifications"` ([configuração](configuracao.md#notificações)).

## Escurecer a tela

*⚙ → Escurecer após…* apaga a tela do celular depois de 1, 2 ou 5 minutos sem toque (o primeiro toque só acorda). No app Android baixa o brilho do sistema ao mínimo; no iPhone é um véu preto, sem baixar o brilho. O relógio do app some junto.
