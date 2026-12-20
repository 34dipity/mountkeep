FROM rust:1.100.1-trixie@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2
ENV RUSTUP_TOOLCHAIN=1.100.1
RUN CARGO_BUILD_JOBS=2 cargo install --locked kani-verifier@0.68.0 cargo-mutants@27.1.0 cargo-fuzz@0.13.2 \
    && cargo kani setup \
    && rustup toolchain install nightly-2026-08-21 --profile minimal
WORKDIR /work
