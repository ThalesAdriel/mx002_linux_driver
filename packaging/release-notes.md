## AppImage

Um arquivo só, para instalar, configurar e remover o driver. Baixe o `mx002-@VERSION@-x86_64.AppImage`, permita a execução e abra com dois cliques, ou use o terminal:

```bash
chmod +x mx002-@VERSION@-x86_64.AppImage
./mx002-@VERSION@-x86_64.AppImage              # abre a página, com os botões Instalar e Desinstalar
./mx002-@VERSION@-x86_64.AppImage --install
```

Se o sistema não tiver FUSE, acrescente `--appimage-extract-and-run`.

## Arquivo tar.gz

Executável pronto para Linux x86_64 com glibc 2.31 ou mais nova. Não precisa de Rust nem da libusb instalada.

```bash
tar xf mx002-@VERSION@-x86_64-linux.tar.gz
cd mx002-@VERSION@-x86_64-linux
./mx002 --install
```

## Depois de instalar

Faça logout e login uma vez, para a sessão pegar o grupo `mx002`. O driver passa a iniciar sozinho. Para mudar as opções, rode `mx002 --configure`.

Para remover, rode `mx002 --uninstall`, ou `--purge` para apagar também a configuração.

Este binário ainda não foi testado com um tablet físico.
