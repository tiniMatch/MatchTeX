FROM node:22-trixie-slim AS web
WORKDIR /src/frontend
COPY frontend/package.json frontend/pnpm-lock.yaml ./
RUN npm install -g pnpm@10.33.4 && pnpm install --frozen-lockfile
COPY templates /src/templates
COPY frontend ./
RUN pnpm run build --mode server

FROM rust:1-slim-trixie AS backend
WORKDIR /src
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && touch src/main.rs && cargo fetch --locked
COPY backend/src ./src
RUN --mount=type=cache,target=/src/target cargo build --release --locked --features server && cp target/release/matchtex /matchtex

FROM debian:trixie-slim AS tex
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    ca-certificates latexmk texlive-xetex texlive-luatex texlive-lang-chinese texlive-latex-extra \
    texlive-fonts-recommended texlive-bibtex-extra texlive-extra-utils biber fonts-texgyre \
    util-linux procps && rm -rf /var/lib/apt/lists/*
# The Debian TeX Live snapshot predates the 2025 reference style.
FROM tex AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends fontconfig && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /usr/local/share/texmf/tex/latex/gb7714
ARG GB_STYLE=https://raw.githubusercontent.com/hushidong/biblatex-gb7714-2015/211af6baed61236c1a86dd1a92b97d05edc6fe53
ADD --chmod=644 --checksum=sha256:0383596b52cd8113cb9dd27e5e57ab355b2101da46f73b6ab56c3ae9d46474f7 ${GB_STYLE}/gb7714-2025.bbx /usr/local/share/texmf/tex/latex/gb7714/
ADD --chmod=644 --checksum=sha256:4cc4574d9f7d06166580231969cbff61af256baca3563205e3943c685ce2dfb9 ${GB_STYLE}/gb7714-2025.cbx /usr/local/share/texmf/tex/latex/gb7714/
RUN mktexlsr
WORKDIR /opt/matchtex
COPY backend/config/texmf.cnf docker/server.toml config/
COPY templates templates/
RUN mkdir /data && chown 10001:10001 /data
COPY --from=backend /matchtex /usr/local/bin/matchtex
COPY --from=web /src/frontend/dist web/
USER 10001:10001
ENV MATCHTEX_CONFIG=/opt/matchtex/config/server.toml HOME=/tmp
RUN test -r "$(kpsewhich gb7714-2025.bbx)" && test -r "$(kpsewhich gb7714-2025.cbx)"
EXPOSE 8090
ENTRYPOINT ["matchtex"]
