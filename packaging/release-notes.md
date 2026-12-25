**[Português](#português)** | **[English](#english)**

## Português

### O que mudou

- Adicionei à página de configuração a escolha entre tema claro, escuro e automático.
- Traduzi a página para o inglês. Ela segue o idioma do navegador, e um botão no topo troca.

### AppImage

Um arquivo só, para instalar, configurar e remover o driver. Baixe o `mx002-@VERSION@-x86_64.AppImage`, permita a execução e abra com dois cliques, ou use o terminal:

```bash
chmod +x mx002-@VERSION@-x86_64.AppImage
./mx002-@VERSION@-x86_64.AppImage              # abre a página, com os botões Instalar e Desinstalar
./mx002-@VERSION@-x86_64.AppImage --install
```

Se o sistema não tiver FUSE, acrescente `--appimage-extract-and-run`.

### Arquivo tar.gz

Executável pronto para Linux x86_64 com glibc 2.31 ou mais nova. Não precisa de Rust nem da libusb instalada.

```bash
tar xf mx002-@VERSION@-x86_64-linux.tar.gz
cd mx002-@VERSION@-x86_64-linux
./mx002 --install
```

### Depois de instalar

Faça logout e login uma vez, para a sessão pegar o grupo `mx002`. O driver passa a iniciar sozinho. Para mudar as opções, rode `mx002 --configure`.

Para remover, rode `mx002 --uninstall`, ou `--purge` para apagar também a configuração.

Ainda não testei este binário com um tablet físico.

## English

### What changed

- I added a choice of light, dark or automatic theme to the settings page.
- I translated the page to English. It follows the browser language, and a button at the top changes it.

### AppImage

A single file to install, configure and remove the driver. Download `mx002-@VERSION@-x86_64.AppImage`, allow it to run and double-click it, or use the terminal:

```bash
chmod +x mx002-@VERSION@-x86_64.AppImage
./mx002-@VERSION@-x86_64.AppImage              # opens the page, with buttons to install and uninstall
./mx002-@VERSION@-x86_64.AppImage --install
```

If the system has no FUSE, add `--appimage-extract-and-run`.

### tar.gz archive

A ready-made executable for x86_64 Linux with glibc 2.31 or newer. It needs neither Rust nor an installed libusb.

```bash
tar xf mx002-@VERSION@-x86_64-linux.tar.gz
cd mx002-@VERSION@-x86_64-linux
./mx002 --install
```

### After installing

Log out and back in once, so that the session picks up the `mx002` group. The driver then starts by itself. To change the settings, run `mx002 --configure`.

To remove it, run `mx002 --uninstall`, or `--purge` to delete the configuration too.

I have not tested this binary with a physical tablet yet.
