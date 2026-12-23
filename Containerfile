# Server di Note Spese FIS in un container Linux (Podman o Docker).
# GitHub lo compila da solo ad ogni modifica e lo pubblica su
#   ghcr.io/angelomandaglio-alt/notespese-server:latest
# Per compilarlo a mano: podman build -t notespese-server -f Containerfile .
# Istruzioni per Rocky/Alma con Podman rootless e Quadlet: deploy/README.md

FROM docker.io/library/rust:1-bookworm AS compila
RUN apt-get update \
 && apt-get install -y --no-install-recommends libsqlite3-dev \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY assets ./assets
COPY crates ./crates
RUN cargo build --release --locked -p notespese-server

FROM docker.io/library/debian:bookworm-slim
# sqlite: database · curl: «Scarica da GitHub» dell'app dei telefoni
RUN apt-get update \
 && apt-get install -y --no-install-recommends libsqlite3-0 curl ca-certificates tzdata fonts-liberation \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 1000 --home-dir /dati notespese \
 && mkdir /dati && chown notespese:notespese /dati
COPY --from=compila /src/target/release/notespese-server /usr/local/bin/notespese-server
USER notespese
ENV TZ=Europe/Rome
# database, backup giornalieri (/dati/backup) e app dei telefoni (/dati/app-telefono)
VOLUME /dati
# 8080: pagine web e sincronizzazione · 8079/udp: i telefoni cercano il server in LAN
EXPOSE 8080/tcp 8079/udp
LABEL org.opencontainers.image.source="https://github.com/angelomandaglio-alt/NoteSpeseFIS" \
      org.opencontainers.image.title="Note Spese FIS – server"
ENTRYPOINT ["notespese-server", "--db", "/dati/notespese-server.db"]
CMD ["--porta", "8080"]
