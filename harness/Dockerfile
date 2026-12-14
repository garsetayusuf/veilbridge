# Disposable Linux environment for canary baselines. The agent runs as a non-root
# user inside the container and sees only fake canaries and a dummy API key.
#
#   docker build -f harness/Dockerfile -t vb-harness .
#   docker run --rm -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release -p vb-harness

FROM node:22-bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends git curl ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && npm install -g @anthropic-ai/claude-code opencode-ai @openai/codex @google/gemini-cli @github/copilot
COPY --from=build /src/target/release/vb-harness /usr/local/bin/vb-harness
COPY harness /opt/veilbridge/harness
RUN useradd -m vb && mkdir /out && chown vb /out \
    && mkdir -p /home/vb/.gemini \
    && echo '{"security":{"auth":{"selectedType":"gemini-api-key"}}}' > /home/vb/.gemini/settings.json \
    && chown -R vb /home/vb
USER vb
WORKDIR /opt/veilbridge
ENTRYPOINT ["vb-harness"]
