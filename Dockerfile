# The brain. Compiles on the build platform for amd64 and arm64, so neither needs emulation.
FROM --platform=$BUILDPLATFORM rust:1.100.1-slim-trixie AS tools
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc-x86-64-linux-gnu libc6-dev-amd64-cross gcc-aarch64-linux-gnu libc6-dev-arm64-cross
RUN rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
WORKDIR /src

FROM tools AS tools-amd64
ENV CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu

FROM tools AS tools-arm64
ENV CARGO_BUILD_TARGET=aarch64-unknown-linux-gnu

FROM tools-$TARGETARCH AS build
# First only the dependencies, so a change to the brain does not compile them again.
COPY Cargo.toml Cargo.lock ./
COPY brain/Cargo.toml brain/
RUN mkdir brain/src && touch brain/src/lib.rs && echo 'fn main() {}' > brain/src/main.rs \
    && cargo build --release --locked
COPY brain brain
RUN touch brain/src/lib.rs brain/src/main.rs && cargo build --release --locked \
    && mkdir -p /out/data && cp target/$CARGO_BUILD_TARGET/release/blip-brain /out/

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /out/blip-brain /blip-brain
# Blip's memory: mount a volume here. Owned by nonroot, so it's writable.
COPY --from=build --chown=65532:65532 /out/data /data
WORKDIR /data
EXPOSE 8787
ENTRYPOINT ["/blip-brain"]
CMD ["/config/brain.toml"]
