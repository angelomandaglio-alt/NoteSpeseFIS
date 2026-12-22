# Server di Note Spese FIS su Linux (Rocky / Alma, Podman rootless + Quadlet)

Il server è un solo programma, senza servizi esterni:

- il database è un file SQLite;
- i backup giornalieri finiscono nella cartella `backup` accanto al database;
- l'app dei telefoni si mette nella cartella `app-telefono`, sempre accanto al database.

Nel container tutto sta nel volume **`/dati`**.

L'immagine la compila GitHub a ogni modifica:
`ghcr.io/angelomandaglio-alt/notespese-server:latest`.

La porta di base è la 8080. Se in azienda è già occupata, si cambia senza
toccare il programma, in uno di questi modi:
- nella pagina **Server e backup › Porta del server** (vale dal riavvio);
- con `Environment=NOTESPESE_PORTA=8081` nel Quadlet;
- con `--porta 8081` all'avvio.

| Porta    | A cosa serve                                                         |
|----------|----------------------------------------------------------------------|
| 8080/tcp | Pagine web (amministratore, responsabili) e sincronizzazione di PC e telefoni |
| 8079/udp | "Cerca il server" dei telefoni, solo in LAN (broadcast)              |

## 1. Preparazione (una volta, da root)

```bash
dnf install -y podman
useradd -m contenitori            # utente non privilegiato che fa girare i container
loginctl enable-linger contenitori   # i suoi servizi partono all'avvio senza login
firewall-cmd --permanent --add-port=8080/tcp --add-port=8079/udp   # o la porta scelta
firewall-cmd --reload
```

## 2. Quadlet (come utente `contenitori`)

```bash
mkdir -p ~/.config/containers/systemd
cp notespese.container ~/.config/containers/systemd/
systemctl --user daemon-reload
systemctl --user start notespese
journalctl --user -u notespese -f      # deve dire "Pagine: http://localhost:8080"
```

Poi, dal browser: `http://<ip-del-server>:8080`.

Aggiornamenti: `podman auto-update`. Per farlo in automatico:
`systemctl --user enable --now podman-auto-update.timer`.

## Primo accesso e password

Nelle pagine si entra con **nome (o email) e password personale**.

- Al primo avvio della versione con le password, se nessuno ne ha ancora
  una, il server stampa nel log una **password provvisoria** per chi
  gestisce gli utenti (o crea l'utente «Amministratore»). Si legge con
  `journalctl --user -u notespese | grep -A3 "PRIMO ACCESSO"`.
- Al primo accesso la provvisoria si cambia.
- Le password degli altri le dà l'amministratore: pagina **Utenti ›
  Password provvisoria**. Il server salva solo l'impronta (PBKDF2), mai la
  password.
- Password dimenticata da tutti gli amministratori:
  `podman exec notespese notespese-server --db /dati/notespese-server.db --password-provvisoria "Nome Cognome"`

## 3. Portare i dati dal PC Windows

1. Sul PC spegni il server. I dati sono in
   `%LOCALAPPDATA%\FIS\NoteSpeseServer\`: `notespese-server.db` e le cartelle
   `backup` e `app-telefono`.
2. Sul server Linux:

```bash
systemctl --user stop notespese
podman volume inspect notespese-dati --format '{{.Mountpoint}}'   # cartella del volume
podman unshare cp notespese-server.db <cartella-del-volume>/
podman unshare chown 1000:1000 <cartella-del-volume>/notespese-server.db
systemctl --user start notespese
```

I file `-wal` e `-shm` non servono, se il server Windows era spento.

## 4. Telefoni e PC

- **In LAN**: Impostazioni › Cerca il server. Se la ricerca non trova
  niente, scrivi l'indirizzo `http://<ip-del-server>:8080`.
- **Fuori sede (WireGuard)**: il broadcast non passa nel tunnel. Si scrive
  l'indirizzo del server raggiungibile dentro il tunnel.
- Il QR della pagina Utenti contiene l'indirizzo che il server vede da
  dentro il container. Se è sbagliato, mettilo a mano: pagina
  **Server e backup › Indirizzo per i telefoni**.

## Note

- **SELinux**: il volume con nome (`notespese-dati`) non ha bisogno di
  etichette. Con una cartella montata invece, va usato `Volume=/percorso:/dati:Z`.
- **HTTPS**: il server parla HTTP. Fuori sede il traffico è già cifrato da
  WireGuard. In LAN si può mettere davanti un reverse proxy (Caddy,
  Traefik) con il certificato interno.
- **Backup**: oltre a quelli giornalieri in `/dati/backup`, dalla pagina
  Server e backup si può indicare una seconda cartella. Nel container deve
  essere montata, per esempio `Volume=/mnt/nas/notespese:/backup2:Z`.
- **Docker** invece di Podman:
  `docker run -d --name notespese --restart always -p 8080:8080 -p 8079:8079/udp -v notespese-dati:/dati ghcr.io/angelomandaglio-alt/notespese-server:latest`
- **Senza container**: `cargo build --release -p notespese-server` (serve
  `sqlite-devel`), poi `notespese-server --db /var/lib/notespese/notespese-server.db`.
