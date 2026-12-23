Executável pronto para Linux x86_64 com glibc 2.31 ou mais nova. Não precisa de Rust nem da libusb instalada.

```bash
tar xf mx002-@VERSION@-x86_64-linux.tar.gz
cd mx002-@VERSION@-x86_64-linux
sudo ./install.sh
```

Faça logout e login uma vez, para a sessão pegar o grupo `mx002`. Depois:

```bash
systemctl --user enable --now mx002
mx002 --configure
```

Para remover, rode `sudo ./install.sh --uninstall`, ou `--purge` para apagar também a configuração.

Este binário ainda não foi testado com um tablet físico.
