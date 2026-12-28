FROM ubuntu:26.04

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        curl \
        dbus-daemon \
        fonts-dejavu-core \
        git \
        libadwaita-1-dev \
        libgio-2.0-dev-bin \
        libgtk-4-bin \
        libgtk-4-dev \
        pkg-config \
        procps \
        python3 \
    && rm -rf /var/lib/apt/lists/*

RUN if ! id ubuntu >/dev/null 2>&1; then \
        useradd --create-home --shell /bin/bash ubuntu; \
    fi

USER ubuntu
ENV PATH="/home/ubuntu/.cargo/bin:${PATH}" \
    CARGO_TARGET_DIR=/home/ubuntu/target

RUN curl --fail --silent --show-error --location https://sh.rustup.rs --output /tmp/rustup-init.sh \
    && sh /tmp/rustup-init.sh -y --no-modify-path --profile minimal --default-toolchain 1.95.0 \
        --component clippy --component rustfmt --component rust-src \
    && rm /tmp/rustup-init.sh
