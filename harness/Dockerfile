# Disposable Linux environment for canary baselines. The agent runs as a non-root
# user inside the container and sees only fake canaries and a dummy API key.
#
#   docker build -f harness/Dockerfile -t vb-harness .
#   docker run --rm -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release -p vb-harness -p veilbridge

FROM node:22-bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends git curl ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && npm install -g @anthropic-ai/claude-code opencode-ai @openai/codex @google/gemini-cli @github/copilot
# OpenCode 2 ships as @opencode/cli and its binary is also called `opencode`, so it
# gets its own prefix and is exposed as `opencode2` beside the 1.x install.
RUN npm install -g --prefix /opt/opencode2 @opencode/cli \
    && ln -s /opt/opencode2/bin/opencode2 /usr/local/bin/opencode2
# oh-my-pi runs on Bun, so both live in their own prefix, with `omp` on the path.
RUN npm install -g --prefix /opt/omp bun@1.4.5 @oh-my-pi/pi-coding-agent@19.6.1 \
    && ln -s /opt/omp/bin/omp /usr/local/bin/omp && ln -s /opt/omp/bin/bun /usr/local/bin/bun
COPY --from=build /src/target/release/vb-harness /usr/local/bin/vb-harness
COPY --from=build /src/target/release/veilbridge /usr/local/bin/veilbridge
COPY harness /opt/veilbridge/harness
RUN useradd -m vb && mkdir /out && chown vb /out \
    && mkdir -p /home/vb/.gemini \
    && echo '{"security":{"auth":{"selectedType":"gemini-api-key"}}}' > /home/vb/.gemini/settings.json \
    && chown -R vb /home/vb
USER vb
COPY --chown=vb harness/installers/cursor-install.sh /tmp/cursor-install.sh
RUN bash /tmp/cursor-install.sh && rm /tmp/cursor-install.sh
ENV PATH="/home/vb/.local/bin:${PATH}"
WORKDIR /opt/veilbridge
ENTRYPOINT ["vb-harness"]
