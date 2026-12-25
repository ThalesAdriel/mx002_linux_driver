# Driver MX002 para Linux

Driver de espaço de usuário para a mesa digitalizadora vendida no Brasil como
Multilaser MX002, e para as versões rebatizadas do mesmo hardware.

Read this in [English](README.md).

## Dispositivos suportados

- Multilaser MX002
- VINSA 1060Plus
- Gotop Information Inc. [T501] Driver Inside Tablet
- 10moons G10 / 1060plus

Para conferir se o seu é compatível:

```bash
lsusb | grep 08f2:6811
```

Um dispositivo suportado imprime algo assim:

```
Bus 001 Device 005: ID 08f2:6811 Gotop Information Inc. [T501] Driver Inside Tablet
```

## Recursos

- Usa a área inteira do tablet.
- Os 12 botões físicos funcionam, com combinações de teclas configuráveis.
- Os dois botões da caneta funcionam.
- Cerca de 700 níveis úteis de pressão. O produto é anunciado com 8192, mas o
  hardware só reporta 1024, e passar muito de 700 arrisca danificar a ponta.
- A faixa impressa na borda do tablet vira 10 atalhos configuráveis.
- Mapeia a área do tablet para um monitor só sem depender do `xinput`, então
  funciona no Wayland também.

## Instalação

A [página de releases](https://github.com/ThalesAdriel/mx002_linux_driver/releases)
tem arquivos prontos para Linux x86_64 com glibc 2.31 ou mais nova. Não precisa de
Rust.

### AppImage

Um arquivo só, que instala, configura e remove o driver. Permita a execução e dê
dois cliques para abrir a [página de configuração](#página-de-configuração), que
tem botões para instalar e desinstalar. No terminal:

```bash
chmod +x mx002-*-x86_64.AppImage
./mx002-*-x86_64.AppImage              # abre a página
./mx002-*-x86_64.AppImage --install
```

O driver é copiado para o sistema, então você pode apagar o AppImage depois. Sem
FUSE, acrescente `--appimage-extract-and-run`.

### Arquivo tar.gz

```bash
tar xf mx002-*-x86_64-linux.tar.gz
cd mx002-*-x86_64-linux
./mx002 --install
```

### A partir do código

Você precisa do [Rust](https://wiki.archlinux.org/title/rust) instalado.

```bash
git clone https://github.com/marvinbelfort/mx002_linux_driver.git
cd mx002_linux_driver
./install.sh
```

O script compila o projeto como o seu usuário e roda `mx002 --install`.

### Instalar, atualizar e desinstalar

O próprio executável faz tudo, e pede a sua senha pelo `sudo` ou pelo `pkexec`:

```bash
mx002 --install      # instala, ou atualiza para esta versão
mx002 --uninstall    # remove, mantendo a configuração e o grupo
mx002 --purge        # remove tudo
```

A instalação copia o binário para `/usr/local/bin`, adiciona uma entrada no menu,
cria o grupo `mx002` e te adiciona nele, instala as regras udev e ativa um serviço
systemd de usuário que inicia no login. Faça logout e login uma vez para que a
sessão pegue o grupo `mx002`.

### Instalação manual

```bash
cargo build --release
sudo install -Dm755 target/release/mx002 /usr/local/bin/mx002
sudo install -Dm644 packaging/99-mx002.rules /etc/udev/rules.d/99-mx002.rules
sudo groupadd --system mx002 && sudo usermod -aG mx002 "$USER"
sudo modprobe uinput && sudo udevadm control --reload-rules && sudo udevadm trigger
```

Rodar com `sudo ./mx002` também funciona. Nesse caso o driver abre mão do root
assim que termina de abrir o dispositivo USB e o `/dev/uinput`.

## Configuração

O driver lê `$XDG_CONFIG_HOME/mx002.conf`, `~/.config/mx002.conf` ou
`/etc/mx002.conf`, nessa ordem. Sem nenhum deles ele cai nos padrões, que são os
mesmos do driver original. Um exemplo comentado está em
[packaging/mx002.conf](packaging/mx002.conf).

```bash
mx002 --list-keys      # nomes de tecla que a configuração aceita
mx002 -c ./meu.conf    # testa um arquivo específico
mx002 --no-config      # ignora os arquivos e usa os padrões
```

As mensagens do programa e os comentários do arquivo de exemplo estão em inglês,
como é praxe no código.

### Página de configuração

```bash
mx002 --configure
```

Abre no navegador uma página com todas as opções abaixo: grave atalhos pelo
teclado, escolha um monitor conectado e ajuste a caneta. Salvar edita o
`~/.config/mx002.conf` no lugar, mantém os seus comentários e reinicia o serviço
se ele estiver rodando. A página fica disponível só em `127.0.0.1`, em um endereço
aleatório que muda a cada execução, até você apertar Ctrl+C ou, se foi aberta sem
terminal, até você fechar a página. Ela também instala e desinstala o driver,
e tem tema claro e escuro: segue o do sistema até você escolher um. O idioma,
português ou inglês, segue o do navegador, e um botão no topo troca. Para editar outro
arquivo, use `--config CAMINHO`.

### Teclas

```ini
button.0  = KEY_TAB
button.7  = KEY_LEFTCTRL+KEY_KPMINUS
pen.4     = BTN_STYLUS
```

Os botões vão de 0 a 13, sendo que 10 e 11 não existem no hardware. Cada
associação aceita até quatro teclas. Os botões da caneta são indexados pelo valor
cru que o dispositivo envia, que é 4 para um e 6 para o outro.

Segurar um botão repete a tecla como um teclado faz, em vez de disparar uma vez
por relatório do tablet como era antes. Para voltar ao comportamento antigo, ou
para parar de repetir:

```ini
repeat_delay_ms = 300   # 0 repete na hora
repeat_rate_hz  = 30    # 0 desliga a repetição
```

### Múltiplos monitores

Descubra a geometria das suas telas:

```bash
xrandr | grep " connected"
```

```
HDMI-0 connected primary 2560x1080+0+0 ...
DP-2   connected 1680x1050+2560+84 ...
```

Essas duas telas ocupam um desktop de 4240x1134. Para prender a caneta no DP-2:

```ini
desktop = 4240x1134
screen  = 1680x1050+2560+84
```

Você também pode usar só um pedaço da superfície do tablet, o que permite casar a
proporção da sua tela para que o traço não fique esticado. Recorte a área em
unidades cruas de 0 a 4096:

```ini
tablet_area = 0,500,4096,3600
```

Para tablet girado existem `swap_axes`, `invert_x` e `invert_y`.

A abordagem antiga com `xinput` continua funcionando no X11:

```bash
xinput                                  # ache o id de "virtual_tablet Pen"
xinput map-to-output 10 "DP-2"
```

### Sensibilidade da caneta

```ini
pressure_base      = 1740   # valor cru com a caneta fora da superfície
pressure_threshold = 600    # menor é mais sensível, e mais sujeito a toque falso
pressure_scale     = 2      # força do traço
```

Quanto mais baixo o limiar, mais provável a caneta registrar um contato que não
houve. Suba o suficiente e o toque para de funcionar de vez, embora o cursor
continue acompanhando a caneta.

### Botões virtuais

A faixa impressa na borda do tablet não é hardware separado. Ela é parte da área
de desenho. O driver divide um retângulo dessa área em 10 zonas iguais no eixo X,
e tocar uma zona dispara um atalho em vez de desenhar.

```ini
strip.enabled = true
strip.area    = 0,0,4096,300
strip.0 = KEY_LEFTCTRL+KEY_Z
strip.1 = KEY_LEFTCTRL+KEY_Y
```

Onde a faixa fica varia de modelo para modelo. Para achar a sua, rode o driver,
abra o `evtest` no dispositivo `virtual_tablet Pen`, então toque nos cantos da
faixa impressa e anote as coordenadas.

## Segurança

O driver interpreta bytes que vêm de um dispositivo USB, então trata essa entrada
como não confiável:

- Ele lê um campo do relatório só quando o dispositivo mandou bytes suficientes.
  Um relatório curto não faz o driver reinterpretar dados velhos do buffer.
- Nenhum caminho alcançável por dados do dispositivo entra em pânico. O binário
  compila com `panic = "abort"`, o que transformaria um pânico em negação de
  serviço.
- Ele grampeia coordenadas e pressão na faixa que declarou ao kernel.
- Ele reivindica só a interface HID de que realmente lê.
- Sob `sudo` ele chama `prctl(NO_NEW_PRIVS)` e larga os privilégios de forma
  irreversível assim que os dispositivos estão abertos.
- Rodando como root, ele recusa arquivos de configuração que não pertençam ao
  root, ou em que grupo ou outros possam escrever.
- Os arquivos de configuração têm limite de tamanho, e o driver valida os nomes de tecla contra a tabela do
  evdev.
- As regras udev dão o `/dev/uinput` ao grupo `mx002` em vez de a todo usuário
  logado. Quem está nesse grupo consegue injetar eventos de entrada.

## Sonda do protocolo

```bash
mx002 --probe
```

Varre as combinações de SET REPORT do HID e imprime a faixa de pressão observada
em cada uma, o que mostra se alguma delas libera os 8192 níveis anunciados.
Mantenha a caneta pressionada e em movimento durante o teste, que leva cerca de
um minuto. Se o tablet parar de responder depois, desconecte e conecte de novo.

## Roteiro

- [x] Configuração direta das combinações de teclas emitidas.
- [x] Mapeamento da área do tablet contra múltiplos monitores.
- [x] Suporte aos 10 botões virtuais.
- [ ] Esgotar as combinações do SET REPORT para determinar se alguma habilita a
      pressão anunciada de 8192. A ferramenta está escrita (`--probe`), mas ainda
      falta rodar contra o hardware. A suspeita continua sendo que 1024 é tudo
      que existe.

## Desenvolvimento

```bash
cargo test
cargo clippy --all-targets
tests/ui.py            # página de configuração em um Firefox headless
```

O `tests/driver.rs` roda o binário de verdade contra uma libusb e um uinput falsos
(`tests/shim.c`), então precisa de um compilador C, mas não do tablet. Para comparar
dois builds relatório por relatório, ou medir o desempenho em 1000 rodadas:

```bash
MX002_BASELINE=/caminho/do/mx002/antigo cargo test --release
MX002_BASELINE=/caminho/do/mx002/antigo cargo test --release --test driver -- --ignored --nocapture
```

O CI roda tudo isso, além de instalar e desinstalar o pacote e o AppImage, a cada push e pull
request. Para publicar um release, mude a versão no `Cargo.toml`, faça o commit e envie
uma tag igual, como `v1.2.3`.

## Referências

- [Ferramenta que habilita o modo expandido, da DigiMend](https://github.com/DIGImend/10moons-tools)
- [Aprendendo sobre a possibilidade de criar drivers de espaço de usuário](https://github.com/alex-s-v/10moons-driver)

Este código é uma combinação dos dois acima, com algumas melhorias.
